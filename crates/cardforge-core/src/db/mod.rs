//! Per-project SQLite database: connection management, migrations,
//! transactions and integrity checks.
//!
//! Each project owns exactly one `database/game.db`. The schema version is
//! tracked in SQLite's `user_version` pragma. Migrations are embedded in the
//! binary and applied in order, each inside its own transaction. Before an
//! existing database is migrated, a consistent copy is written to the
//! project's `backups/` folder with `VACUUM INTO`.

pub mod undo;

use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::now_stamp;
use rusqlite::{Connection, OpenFlags, Transaction};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// One schema migration.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// The migrations shipped with this build, in order. Never edit a released
/// migration; add a new one.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "init",
        sql: include_str!("../../migrations/0001_init.sql"),
    },
    Migration {
        version: 2,
        name: "game_setup",
        sql: include_str!("../../migrations/0002_game_setup.sql"),
    },
    Migration {
        version: 3,
        name: "card_management",
        sql: include_str!("../../migrations/0003_card_management.sql"),
    },
    Migration {
        version: 4,
        name: "templates",
        sql: include_str!("../../migrations/0004_templates.sql"),
    },
    Migration {
        version: 5,
        name: "decks",
        sql: include_str!("../../migrations/0005_decks.sql"),
    },
    Migration {
        version: 6,
        name: "addons",
        sql: include_str!("../../migrations/0006_addons.sql"),
    },
    Migration {
        version: 7,
        name: "addon_exports",
        sql: include_str!("../../migrations/0007_addon_exports.sql"),
    },
    Migration {
        version: 8,
        name: "visual_effects",
        sql: include_str!("../../migrations/0008_visual_effects.sql"),
    },
    Migration {
        version: 9,
        name: "ai_opponents",
        sql: include_str!("../../migrations/0009_ai_opponents.sql"),
    },
    Migration {
        version: 10,
        name: "card_sets",
        sql: include_str!("../../migrations/0010_card_sets.sql"),
    },
    Migration {
        version: 11,
        name: "sound_assets",
        sql: include_str!("../../migrations/0011_sound_assets.sql"),
    },
    Migration {
        version: 12,
        name: "card_generator",
        sql: include_str!("../../migrations/0012_card_generator.sql"),
    },
    Migration {
        version: 13,
        name: "asset_credits",
        sql: include_str!("../../migrations/0013_asset_credits.sql"),
    },
    Migration {
        version: 14,
        name: "studio_notes",
        sql: include_str!("../../migrations/0014_studio_notes.sql"),
    },
    Migration {
        version: 15,
        name: "card_history",
        sql: include_str!("../../migrations/0015_card_history.sql"),
    },
    Migration {
        version: 16,
        name: "checkpoints",
        sql: include_str!("../../migrations/0016_checkpoints.sql"),
    },
    Migration {
        version: 17,
        name: "scenarios",
        sql: include_str!("../../migrations/0017_scenarios.sql"),
    },
];

/// Latest schema version this build understands.
pub fn latest_version() -> u32 {
    MIGRATIONS.last().map(|m| m.version).unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    ReadWrite,
    ReadOnly,
}

/// Result of opening a database.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenReport {
    pub from_version: u32,
    pub to_version: u32,
    pub applied: Vec<String>,
    pub pre_migration_backup: Option<PathBuf>,
}

pub struct Database {
    conn: Mutex<Connection>,
    path: PathBuf,
    mode: OpenMode,
    /// The step changes belong to now, see [`undo`].
    step: Mutex<Option<i64>>,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database")
            .field("path", &self.path)
            .field("mode", &self.mode)
            .finish()
    }
}

impl Database {
    /// Open (creating if needed) and migrate to the latest schema.
    /// `backup_dir` receives a copy of the database before any migration of an
    /// existing (non-empty) database.
    pub fn open(path: &Path, backup_dir: &Path) -> CoreResult<(Self, OpenReport)> {
        Self::open_with(path, backup_dir, MIGRATIONS)
    }

    /// Same as [`Database::open`] with an explicit migration list (used by tests).
    pub fn open_with(
        path: &Path,
        backup_dir: &Path,
        migrations: &[Migration],
    ) -> CoreResult<(Self, OpenReport)> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).at(dir)?;
        }
        let mut conn = Connection::open(path)?;
        configure(&conn, OpenMode::ReadWrite)?;
        let report = migrate(&mut conn, path, backup_dir, migrations)?;
        undo::install(&conn)?;
        Ok((
            Self {
                conn: Mutex::new(conn),
                path: path.into(),
                mode: OpenMode::ReadWrite,
                step: Mutex::new(None),
            },
            report,
        ))
    }

    /// Open without migrating or writing. Used for projects saved by a newer
    /// CardForge and for validation.
    pub fn open_read_only(path: &Path) -> CoreResult<Self> {
        if !path.exists() {
            return Err(CoreError::NotFound(path.display().to_string()));
        }
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&conn, OpenMode::ReadOnly)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path: path.into(),
            mode: OpenMode::ReadOnly,
            step: Mutex::new(None),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn mode(&self) -> OpenMode {
        self.mode
    }

    /// Lock the connection for direct read access.
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Run `f` in a transaction. Commits if `f` returns `Ok`, rolls back otherwise.
    pub fn with_transaction<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> CoreResult<T>,
    ) -> CoreResult<T> {
        if self.mode == OpenMode::ReadOnly {
            return Err(CoreError::Validation("project is open read-only".into()));
        }
        let step = *self.step.lock().unwrap_or_else(|p| p.into_inner());
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        undo::begin(&tx, step)?;
        match f(&tx) {
            Ok(v) => {
                undo::end(&tx, step)?;
                tx.commit()?;
                Ok(v)
            }
            Err(e) => {
                // Dropping `tx` rolls back; do it explicitly for clarity.
                let _ = tx.rollback();
                Err(e)
            }
        }
    }

    pub fn schema_version(&self) -> CoreResult<u32> {
        user_version(&self.conn())
    }

    /// `PRAGMA quick_check`; returns the list of problems (empty = healthy).
    pub fn integrity_problems(&self) -> CoreResult<Vec<String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("PRAGMA quick_check")?;
        let rows: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(rows.into_iter().filter(|r| r != "ok").collect())
    }

    /// Write a consistent copy of the database to `dest` (must not exist).
    pub fn backup_to(&self, dest: &Path) -> CoreResult<()> {
        vacuum_into(&self.conn(), dest)
    }

    pub fn get_meta(&self, key: &str) -> CoreResult<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .conn()
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> CoreResult<()> {
        self.with_transaction(|tx| {
            tx.execute(
                "INSERT INTO meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )?;
            Ok(())
        })
    }

    /// Append an entry to the audit log inside an existing transaction.
    pub fn audit(
        tx: &Transaction<'_>,
        action: &str,
        subject: &str,
        details: &serde_json::Value,
    ) -> CoreResult<()> {
        tx.execute(
            "INSERT INTO audit_log(at, action, subject, details) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                crate::fsutil::now_iso(),
                action,
                subject,
                details.to_string()
            ],
        )?;
        Ok(())
    }
}

fn configure(conn: &Connection, mode: OpenMode) -> CoreResult<()> {
    conn.busy_timeout(std::time::Duration::from_millis(5000))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    if mode == OpenMode::ReadWrite {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
    }
    Ok(())
}

pub fn user_version(conn: &Connection) -> CoreResult<u32> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as u32)
}

fn vacuum_into(conn: &Connection, dest: &Path) -> CoreResult<()> {
    if dest.exists() {
        return Err(CoreError::AlreadyExists(dest.display().to_string()));
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).at(dir)?;
    }
    let dest_str = dest.to_string_lossy().to_string();
    conn.execute("VACUUM INTO ?1", [dest_str])?;
    Ok(())
}

fn has_user_tables(conn: &Connection) -> CoreResult<bool> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        [],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

fn migrate(
    conn: &mut Connection,
    path: &Path,
    backup_dir: &Path,
    migrations: &[Migration],
) -> CoreResult<OpenReport> {
    let latest = migrations.last().map(|m| m.version).unwrap_or(0);
    let current = user_version(conn)?;
    let mut report = OpenReport {
        from_version: current,
        to_version: current,
        ..Default::default()
    };

    if current > latest {
        return Err(CoreError::TooNew {
            required: format!("database schema {current}"),
            current: format!("database schema {latest}"),
        });
    }
    let pending: Vec<&Migration> = migrations.iter().filter(|m| m.version > current).collect();
    if pending.is_empty() {
        return Ok(report);
    }

    if current > 0 || has_user_tables(conn)? {
        let name = format!(
            "pre-migration-v{current}-{}-{}.db",
            now_stamp(),
            path.file_stem().unwrap_or_default().to_string_lossy()
        );
        let dest = backup_dir.join(name);
        vacuum_into(conn, &dest)?;
        tracing::info!(?dest, "pre-migration backup written");
        report.pre_migration_backup = Some(dest);
    }

    for m in pending {
        let tx = conn.transaction()?;
        tx.execute_batch(m.sql).map_err(|e| {
            CoreError::Validation(format!("migration {} ({}) failed: {e}", m.version, m.name))
        })?;
        tx.pragma_update(None, "user_version", m.version as i64)?;
        tx.commit()?;
        report.applied.push(format!("{:04}_{}", m.version, m.name));
        report.to_version = m.version;
    }
    Ok(report)
}
