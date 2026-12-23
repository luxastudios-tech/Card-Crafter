//! Database initialization, migrations and transactions.

use cardforge_core::db::{self, Database, Migration};
use cardforge_core::CoreError;

const V1: Migration = Migration {
    version: 1,
    name: "one",
    sql: "CREATE TABLE a(id TEXT PRIMARY KEY, n INTEGER NOT NULL);",
};
const V2: Migration = Migration {
    version: 2,
    name: "two",
    sql: "ALTER TABLE a ADD COLUMN label TEXT NOT NULL DEFAULT '';",
};
const V3_BROKEN: Migration = Migration {
    version: 3,
    name: "broken",
    sql: "CREATE TABLE b(x INTEGER); INSERT INTO a(id, n) VALUES ('from-v3', 1); THIS IS NOT SQL;",
};

#[test]
fn new_database_gets_latest_schema() {
    let d = tempfile::tempdir().unwrap();
    let (db, report) =
        Database::open(&d.path().join("game.db"), &d.path().join("backups")).unwrap();
    assert_eq!(db.schema_version().unwrap(), db::latest_version());
    assert_eq!(report.from_version, 0);
    assert_eq!(
        report.applied,
        vec![
            "0001_init".to_string(),
            "0002_game_setup".to_string(),
            "0003_card_management".to_string(),
            "0004_templates".to_string(),
            "0005_decks".to_string(),
            "0006_addons".to_string(),
            "0007_addon_exports".to_string(),
            "0008_visual_effects".to_string(),
            "0009_ai_opponents".to_string(),
            "0010_card_sets".to_string(),
            "0011_sound_assets".to_string(),
            "0012_card_generator".to_string(),
            "0013_asset_credits".to_string(),
            "0014_studio_notes".to_string(),
            "0015_card_history".to_string(),
            "0016_checkpoints".to_string(),
            "0017_scenarios".to_string(),
        ]
    );
    assert!(
        report.pre_migration_backup.is_none(),
        "nothing to back up for a brand new database"
    );
    let tables: Vec<String> = db
        .conn()
        .prepare("SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for t in [
        "assets",
        "audit_log",
        "extension_refs",
        "meta",
        "card_types",
        "cards",
        "game_rules",
        "decks",
        "addons",
        "addon_items",
    ] {
        assert!(
            tables.contains(&t.to_string()),
            "{t} missing from {tables:?}"
        );
    }
    let fk: i64 = db
        .conn()
        .pragma_query_value(None, "foreign_keys", |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);
    let mode: String = db
        .conn()
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
}

#[test]
fn reopening_does_not_reapply_migrations() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("game.db");
    drop(Database::open(&p, d.path()).unwrap());
    let (_, report) = Database::open(&p, d.path()).unwrap();
    assert!(report.applied.is_empty());
}

#[test]
fn upgrade_backs_up_then_migrates_and_keeps_data() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("game.db");
    let backups = d.path().join("backups");
    {
        let (db, _) = Database::open_with(&p, &backups, &[V1]).unwrap();
        db.with_transaction(|tx| {
            tx.execute("INSERT INTO a(id, n) VALUES ('x', 5)", [])?;
            Ok(())
        })
        .unwrap();
    }
    let (db, report) = Database::open_with(&p, &backups, &[V1, V2]).unwrap();
    assert_eq!(report.from_version, 1);
    assert_eq!(report.to_version, 2);
    let backup = report
        .pre_migration_backup
        .expect("backup before migrating existing data");
    assert!(backup.exists());
    let n: i64 = db
        .conn()
        .query_row("SELECT n FROM a WHERE id='x'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 5);
    // The backup is a usable v1 database with the same data.
    let old = Database::open_read_only(&backup).unwrap();
    assert_eq!(old.schema_version().unwrap(), 1);
    let n: i64 = old
        .conn()
        .query_row("SELECT n FROM a WHERE id='x'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 5);
}

#[test]
fn failed_migration_rolls_back_completely() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("game.db");
    drop(Database::open_with(&p, d.path(), &[V1, V2]).unwrap());
    let err = Database::open_with(&p, d.path(), &[V1, V2, V3_BROKEN]).unwrap_err();
    assert!(err.to_string().contains("migration 3"), "{err}");
    let db = Database::open_read_only(&p).unwrap();
    assert_eq!(db.schema_version().unwrap(), 2, "version unchanged");
    let b_exists: i64 = db
        .conn()
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name='b'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(b_exists, 0, "partial schema changes rolled back");
    let rows: i64 = db
        .conn()
        .query_row("SELECT count(*) FROM a", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "partial data changes rolled back");
}

#[test]
fn newer_schema_is_refused_for_writing() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("game.db");
    drop(Database::open_with(&p, d.path(), &[V1, V2]).unwrap());
    let err = Database::open_with(&p, d.path(), &[V1]).unwrap_err();
    assert!(matches!(err, CoreError::TooNew { .. }), "{err:?}");
    // ...but it can still be read.
    assert_eq!(
        Database::open_read_only(&p)
            .unwrap()
            .schema_version()
            .unwrap(),
        2
    );
}

#[test]
fn failed_transaction_leaves_no_trace() {
    let d = tempfile::tempdir().unwrap();
    let (db, _) = Database::open(&d.path().join("game.db"), d.path()).unwrap();
    db.set_meta("k", "original").unwrap();
    let res: Result<(), CoreError> = db.with_transaction(|tx| {
        tx.execute("UPDATE meta SET value='changed' WHERE key='k'", [])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('new', 'row')", [])?;
        Err(CoreError::Other("simulated failure halfway".into()))
    });
    assert!(res.is_err());
    assert_eq!(db.get_meta("k").unwrap().as_deref(), Some("original"));
    assert_eq!(db.get_meta("new").unwrap(), None);
}

#[test]
fn constraint_violation_rolls_back_whole_transaction() {
    let d = tempfile::tempdir().unwrap();
    let (db, _) = Database::open(&d.path().join("game.db"), d.path()).unwrap();
    let res = db.with_transaction(|tx| {
        tx.execute("INSERT INTO meta(key, value) VALUES ('a', '1')", [])?;
        tx.execute("INSERT INTO meta(key, value) VALUES ('a', '2')", [])?; // duplicate primary key
        Ok(())
    });
    assert!(matches!(res, Err(CoreError::Database(_))));
    assert_eq!(db.get_meta("a").unwrap(), None);
}

#[test]
fn read_only_database_rejects_writes() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("game.db");
    drop(Database::open(&p, d.path()).unwrap());
    let db = Database::open_read_only(&p).unwrap();
    assert!(db.set_meta("x", "y").is_err());
}

#[test]
fn integrity_check_passes_on_healthy_database() {
    let d = tempfile::tempdir().unwrap();
    let (db, _) = Database::open(&d.path().join("game.db"), d.path()).unwrap();
    assert!(db.integrity_problems().unwrap().is_empty());
}

#[test]
fn garbage_file_is_not_a_database() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("game.db");
    std::fs::write(&p, vec![0x42u8; 8192]).unwrap();
    assert!(Database::open(&p, d.path()).is_err());
}

#[test]
fn sound_assets_migration_keeps_existing_assets() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("game.db");
    let backups = d.path().join("backups");
    {
        let (db, _) = Database::open_with(&path, &backups, &db::MIGRATIONS[..10]).unwrap();
        db.conn()
            .execute(
                "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
                 VALUES ('a1', 'artwork', 'assets/artwork/a.png', 'a.png', 'h', 5, 'image/png', 't', 't')",
                [],
            )
            .unwrap();
        assert!(db
            .conn()
            .execute(
                "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
                 VALUES ('s0', 'sounds', 'assets/sounds/x.ogg', 'x.ogg', 'h', 5, 'audio/ogg', 't', 't')",
                [],
            )
            .is_err());
    }
    let (db, report) = Database::open(&path, &backups).unwrap();
    assert_eq!(
        report.applied,
        vec![
            "0011_sound_assets".to_string(),
            "0012_card_generator".to_string(),
            "0013_asset_credits".to_string(),
            "0014_studio_notes".to_string(),
            "0015_card_history".to_string(),
            "0016_checkpoints".to_string(),
            "0017_scenarios".to_string(),
        ]
    );
    let conn = db.conn();
    let path_of: String = conn
        .query_row(
            "SELECT relative_path FROM assets WHERE id = 'a1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(path_of, "assets/artwork/a.png");
    conn.execute(
        "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
         VALUES ('s1', 'sounds', 'assets/sounds/x.ogg', 'x.ogg', 'h', 5, 'audio/ogg', 't', 't')",
        [],
    )
    .unwrap();
    // The unique path and the indexes came back with the table.
    assert!(conn
        .execute(
            "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
             VALUES ('s2', 'sounds', 'assets/sounds/x.ogg', 'x.ogg', 'h', 5, 'audio/ogg', 't', 't')",
            [],
        )
        .is_err());
    let indexes: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = 'assets' AND name IN ('assets_sha256', 'assets_kind')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(indexes, 2);
}
