//! Undo and redo of changes to a project, for as long as it is open.
//!
//! Temporary triggers note every changed row of the watched tables as it was
//! and as it became, in a temporary table of the open connection: nothing is
//! written to the project file, and all of it is gone when the project closes.
//! [`Database::record`] groups the changes of one action into a step. Undoing
//! a step walks its rows backwards, redoing walks them forwards; a row that is
//! no longer what the step left behind stops the whole step, so it never
//! overwrites something newer.
//!
//! A change made outside a step (installing an addon, emptying the trash) can
//! not be undone, and takes the steps on the same rows off the list.

use super::{Database, OpenMode};
use crate::error::{CoreError, CoreResult};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Steps kept, and the changed rows they may hold together.
pub const MAX_STEPS: i64 = 100;
const MAX_ROWS: i64 = 60_000;

/// Tables whose changes can be undone. Left out on purpose: files, addons,
/// histories, checkpoints and the creator's own screen settings.
pub const WATCHED: &[&str] = &[
    "cards",
    "decks",
    "deck_versions",
    "card_types",
    "elements",
    "resources",
    "keywords",
    "requirements",
    "rarities",
    "game_rules",
    "templates",
    "template_versions",
    "visual_effects",
    "ai_opponents",
    "card_sets",
    "scenarios",
    "generator_recipes",
];

/// Tables of which only some rows are watched: a condition on the row `{row}`.
/// Which templates follow which belongs to the templates.
const WATCHED_ROWS: &[(&str, &str)] = &[("studio_documents", "{row}.key = 'template_families'")];

/// What can be undone and redone now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoState {
    pub undo: Option<String>,
    pub redo: Option<String>,
    pub undo_steps: i64,
    pub redo_steps: i64,
}

/// Something an undo or redo changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Touched {
    pub table: String,
    pub id: String,
    /// It is no longer there.
    pub gone: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoReport {
    pub label: String,
    pub touched: Vec<Touched>,
    pub state: UndoState,
}

struct Columns {
    all: Vec<String>,
    key: Vec<String>,
}

fn columns(conn: &Connection, table: &str) -> CoreResult<Columns> {
    let mut stmt = conn.prepare(&format!("PRAGMA main.table_info({table})"))?;
    let rows: Vec<(String, i64)> = stmt
        .query_map([], |r| Ok((r.get(1)?, r.get(5)?)))?
        .collect::<Result<_, _>>()?;
    let mut key: Vec<(i64, String)> = rows
        .iter()
        .filter(|(_, pk)| *pk > 0)
        .map(|(name, pk)| (*pk, name.clone()))
        .collect();
    key.sort();
    Ok(Columns {
        all: rows.into_iter().map(|(name, _)| name).collect(),
        key: key.into_iter().map(|(_, name)| name).collect(),
    })
}

/// The row `alias` as JSON, by column.
fn as_json(cols: &Columns, alias: &str) -> String {
    let parts: Vec<String> = cols
        .all
        .iter()
        .map(|c| format!("'{c}', {alias}.\"{c}\""))
        .collect();
    format!("json_object({})", parts.join(", "))
}

fn key_of(cols: &Columns, alias: &str) -> String {
    let parts: Vec<String> = cols
        .key
        .iter()
        .map(|c| format!("{alias}.\"{c}\""))
        .collect();
    parts.join(" || ' ' || ")
}

/// Set up the temporary tables and triggers of a freshly opened connection.
pub(super) fn install(conn: &Connection) -> CoreResult<()> {
    let mut sql = String::from(
        "CREATE TEMP TABLE undo_steps (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             label TEXT NOT NULL,
             undone INTEGER NOT NULL DEFAULT 0
         );
         -- `step` is NULL until the transaction that made the change ends.
         CREATE TEMP TABLE undo_log (
             seq INTEGER PRIMARY KEY AUTOINCREMENT,
             step INTEGER,
             tbl TEXT NOT NULL,
             key TEXT NOT NULL,
             before TEXT,
             after TEXT
         );
         CREATE INDEX temp.undo_log_step ON undo_log(step, seq);
         CREATE INDEX temp.undo_log_row ON undo_log(tbl, key);
         -- Off while there is nothing to note for.
         CREATE TEMP TABLE undo_flag (noting INTEGER NOT NULL);
         INSERT INTO undo_flag VALUES (0);",
    );
    const ON: &str = "(SELECT noting FROM undo_flag)";
    let tables = WATCHED
        .iter()
        .map(|t| (t, ""))
        .chain(WATCHED_ROWS.iter().map(|(t, w)| (t, *w)));
    for (table, rows) in tables {
        let only = |row: &str| match rows {
            "" => String::new(),
            w => format!(" AND {}", w.replace("{row}", row)),
        };
        let (new_row, old_row) = (only("NEW"), only("OLD"));
        let cols = columns(conn, table)?;
        // Only a database of an unusual schema lacks one of them.
        if cols.key.is_empty() {
            continue;
        }
        // A new time stamp alone changes nothing worth undoing.
        let differs: Vec<String> = cols
            .all
            .iter()
            .filter(|c| *c != "updated_at")
            .map(|c| format!("OLD.\"{c}\" IS NOT NEW.\"{c}\""))
            .collect();
        let (old, new) = (as_json(&cols, "OLD"), as_json(&cols, "NEW"));
        let (old_key, new_key) = (key_of(&cols, "OLD"), key_of(&cols, "NEW"));
        sql += &format!(
            "CREATE TEMP TRIGGER undo_{table}_insert AFTER INSERT ON main.{table} WHEN {ON}{new_row} BEGIN
                 INSERT INTO undo_log(tbl, key, after) VALUES ('{table}', {new_key}, {new});
             END;
             CREATE TEMP TRIGGER undo_{table}_update AFTER UPDATE ON main.{table}
             WHEN {ON}{new_row} AND ({}) BEGIN
                 INSERT INTO undo_log(tbl, key, before, after) VALUES ('{table}', {new_key}, {old}, {new});
             END;
             CREATE TEMP TRIGGER undo_{table}_delete AFTER DELETE ON main.{table} WHEN {ON}{old_row} BEGIN
                 INSERT INTO undo_log(tbl, key, before) VALUES ('{table}', {old_key}, {old});
             END;",
            differs.join(" OR ")
        );
    }
    // Deleted files do not come back, so what used them can not either.
    if !columns(conn, "assets")?.key.is_empty() {
        sql += &format!(
            "CREATE TEMP TRIGGER undo_assets_delete AFTER DELETE ON main.assets WHEN {ON} BEGIN
                 INSERT INTO undo_log(tbl, key, before) VALUES ('assets', OLD.id, '{{}}');
             END;"
        );
    }
    conn.execute_batch(&sql)?;
    Ok(())
}

fn set_noting(conn: &Connection, on: bool) -> CoreResult<()> {
    conn.execute("UPDATE undo_flag SET noting = ?1", [on as i64])?;
    Ok(())
}

fn has_steps(conn: &Connection) -> CoreResult<bool> {
    Ok(conn.query_row("SELECT EXISTS (SELECT 1 FROM undo_steps)", [], |r| r.get(0))?)
}

fn drop_step(conn: &Connection, id: i64) -> CoreResult<()> {
    conn.execute("DELETE FROM undo_log WHERE step = ?1", [id])?;
    conn.execute("DELETE FROM undo_steps WHERE id = ?1", [id])?;
    Ok(())
}

/// Changes outside a step: whatever was to be undone or redone on the same
/// rows, or would bring back a mention of something deleted for good, no
/// longer can be.
fn settle_unrecorded(conn: &Connection) -> CoreResult<()> {
    let any: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM undo_log WHERE step IS NULL)",
        [],
        |r| r.get(0),
    )?;
    if !any {
        return Ok(());
    }
    let mut lost: Vec<i64> = conn
        .prepare(
            "SELECT DISTINCT l.step FROM undo_log l
             WHERE l.step IS NOT NULL AND EXISTS
                 (SELECT 1 FROM undo_log n WHERE n.step IS NULL AND n.tbl = l.tbl AND n.key = l.key)",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let deleted: std::collections::HashSet<String> = conn
        .prepare("SELECT DISTINCT key FROM undo_log WHERE step IS NULL AND after IS NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if !deleted.is_empty() {
        let mut stmt = conn.prepare(
            "SELECT step, coalesce(before, '') || ' ' || coalesce(after, '') FROM undo_log WHERE step IS NOT NULL",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let step: i64 = r.get(0)?;
            if lost.contains(&step) {
                continue;
            }
            let text: String = r.get(1)?;
            // Ids are UUIDs: cut the text into words and look each one up.
            if text
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .any(|w| w.len() >= 32 && deleted.contains(w))
            {
                lost.push(step);
            }
        }
    }
    for id in lost {
        drop_step(conn, id)?;
    }
    conn.execute("DELETE FROM undo_log WHERE step IS NULL", [])?;
    Ok(())
}

/// Before a transaction: is it to be watched?
pub(super) fn begin(tx: &Transaction<'_>, step: Option<i64>) -> CoreResult<()> {
    settle_unrecorded(tx)?;
    set_noting(tx, step.is_some() || has_steps(tx)?)
}

/// After a transaction's work, before it is committed.
pub(super) fn end(tx: &Transaction<'_>, step: Option<i64>) -> CoreResult<()> {
    match step {
        Some(id) => {
            tx.execute("UPDATE undo_log SET step = ?1 WHERE step IS NULL", [id])?;
        }
        None => settle_unrecorded(tx)?,
    }
    Ok(())
}

fn state(conn: &Connection) -> CoreResult<UndoState> {
    let next = |undone: i64| -> CoreResult<Option<String>> {
        let order = if undone == 0 { "DESC" } else { "ASC" };
        Ok(conn
            .query_row(
                &format!(
                    "SELECT label FROM undo_steps WHERE undone = ?1 ORDER BY id {order} LIMIT 1"
                ),
                [undone],
                |r| r.get(0),
            )
            .optional()?)
    };
    let (undo_steps, redo_steps) = conn.query_row(
        "SELECT count(*) FILTER (WHERE undone = 0), count(*) FILTER (WHERE undone = 1) FROM undo_steps",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(UndoState {
        undo: next(0)?,
        redo: next(1)?,
        undo_steps,
        redo_steps,
    })
}

/// "Save card: Fire Imp", "Edit cards: 12 cards".
fn full_label(conn: &Connection, id: i64, label: &str, of: &str) -> CoreResult<String> {
    let names: Vec<Option<String>> = conn
        .prepare(
            "SELECT (SELECT json_extract(coalesce(l.after, l.before), '$.name') FROM undo_log l
                     WHERE l.step = ?1 AND l.tbl = ?2 AND l.key = k.key ORDER BY l.seq DESC LIMIT 1)
             FROM (SELECT DISTINCT key FROM undo_log WHERE step = ?1 AND tbl = ?2) k",
        )?
        .query_map(params![id, of], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(match names.as_slice() {
        [Some(name)] => format!("{label}: {name}"),
        many if many.len() > 1 && (of == "cards" || of == "decks") => {
            format!("{label}: {} {of}", many.len())
        }
        _ => label.to_string(),
    })
}

/// A finished step: named, and older ones dropped beyond what is kept.
fn finish(conn: &Connection, id: i64, label: &str, of: &str) -> CoreResult<()> {
    let rows: i64 = conn.query_row("SELECT count(*) FROM undo_log WHERE step = ?1", [id], |r| {
        r.get(0)
    })?;
    if rows == 0 {
        return drop_step(conn, id);
    }
    let label = full_label(conn, id, label, of)?;
    conn.execute(
        "UPDATE undo_steps SET label = ?2 WHERE id = ?1",
        params![id, label],
    )?;
    // A new change ends what could be redone.
    conn.execute_batch(
        "DELETE FROM undo_log WHERE step IN (SELECT id FROM undo_steps WHERE undone = 1);
         DELETE FROM undo_steps WHERE undone = 1;",
    )?;
    let sizes: Vec<(i64, i64)> = conn
        .prepare("SELECT s.id, (SELECT count(*) FROM undo_log l WHERE l.step = s.id) FROM undo_steps s ORDER BY s.id DESC")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut total = 0;
    let mut full = false;
    for (n, (step, rows)) in sizes.into_iter().enumerate() {
        total += rows;
        // The newest step always stays, however large.
        full |= n > 0 && (n as i64 >= MAX_STEPS || total > MAX_ROWS);
        if full {
            drop_step(conn, step)?;
        }
    }
    Ok(())
}

struct Change {
    table: String,
    key: String,
    /// What the row must be now, and what it becomes.
    from: Option<Map<String, Value>>,
    to: Option<Map<String, Value>>,
    to_text: Option<String>,
}

fn parsed(text: &Option<String>) -> CoreResult<Option<Map<String, Value>>> {
    text.as_deref()
        .map(|t| serde_json::from_str(t).map_err(|e| CoreError::Other(e.to_string())))
        .transpose()
}

fn same(a: &Option<Map<String, Value>>, b: &Option<Map<String, Value>>) -> bool {
    let bare = |m: &Option<Map<String, Value>>| {
        m.clone().map(|mut m| {
            m.remove("updated_at");
            m
        })
    };
    bare(a) == bare(b)
}

fn to_sql(v: &Value) -> rusqlite::types::Value {
    use rusqlite::types::Value as Sql;
    match v {
        Value::Null => Sql::Null,
        Value::Number(n) => match n.as_i64() {
            Some(i) => Sql::Integer(i),
            None => Sql::Real(n.as_f64().unwrap_or_default()),
        },
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

fn apply(tx: &Transaction<'_>, change: &Change, cols: &Columns) -> CoreResult<()> {
    let row = change.from.as_ref().or(change.to.as_ref());
    let key: Vec<rusqlite::types::Value> = cols
        .key
        .iter()
        .map(|c| to_sql(row.and_then(|r| r.get(c)).unwrap_or(&Value::Null)))
        .collect();
    let at: Vec<String> = cols
        .key
        .iter()
        .enumerate()
        .map(|(i, c)| format!("\"{c}\" = ?{}", i + 1))
        .collect();
    let at = at.join(" AND ");
    let table = &change.table;
    let now: Option<String> = tx
        .prepare_cached(&format!(
            "SELECT {} FROM main.{table} t WHERE {at}",
            as_json(cols, "t")
        ))?
        .query_row(rusqlite::params_from_iter(&key), |r| r.get(0))
        .optional()?;
    let now = parsed(&now)?;
    if same(&now, &change.to) {
        // Something the database did along with an earlier row.
        return Ok(());
    }
    if !same(&now, &change.from) {
        return Err(CoreError::Validation(
            "it was changed again since, in a way that can not be undone".into(),
        ));
    }
    let Some(text) = &change.to_text else {
        tx.prepare_cached(&format!("DELETE FROM main.{table} WHERE {at}"))?
            .execute(rusqlite::params_from_iter(&key))?;
        return Ok(());
    };
    let names: Vec<String> = cols.all.iter().map(|c| format!("\"{c}\"")).collect();
    let values: Vec<String> = cols
        .all
        .iter()
        .map(|c| format!("json_extract(?1, '$.{c}')"))
        .collect();
    if now.is_none() {
        tx.prepare_cached(&format!(
            "INSERT INTO main.{table}({}) VALUES ({})",
            names.join(", "),
            values.join(", ")
        ))?
        .execute([text])?;
    } else {
        let set: Vec<String> = names
            .iter()
            .zip(&values)
            .map(|(n, v)| format!("{n} = {v}"))
            .collect();
        let at: Vec<String> = cols
            .key
            .iter()
            .map(|c| format!("\"{c}\" = json_extract(?1, '$.{c}')"))
            .collect();
        tx.prepare_cached(&format!(
            "UPDATE main.{table} SET {} WHERE {}",
            set.join(", "),
            at.join(" AND ")
        ))?
        .execute([text])?;
    }
    Ok(())
}

/// Takes a step back (`redo` false) or does it again.
fn walk(tx: &Transaction<'_>, id: i64, redo: bool) -> CoreResult<Vec<Touched>> {
    // Rows come back in the order that was valid the first time, except where
    // the database deleted several at once.
    tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    let order = if redo { "ASC" } else { "DESC" };
    let mut stmt = tx.prepare(&format!(
        "SELECT tbl, key, before, after FROM undo_log WHERE step = ?1 ORDER BY seq {order}"
    ))?;
    let mut rows = stmt.query([id])?;
    let mut cols: BTreeMap<String, Columns> = BTreeMap::new();
    let mut touched: BTreeMap<(String, String), bool> = BTreeMap::new();
    while let Some(r) = rows.next()? {
        let (before, after): (Option<String>, Option<String>) = (r.get(2)?, r.get(3)?);
        let (from, to) = if redo {
            (before, after)
        } else {
            (after, before)
        };
        let change = Change {
            table: r.get(0)?,
            key: r.get(1)?,
            from: parsed(&from)?,
            to: parsed(&to)?,
            to_text: to,
        };
        if !cols.contains_key(&change.table) {
            cols.insert(change.table.clone(), columns(tx, &change.table)?);
        }
        apply(tx, &change, &cols[&change.table])?;
        touched.insert((change.table, change.key), change.to.is_none());
    }
    Ok(touched
        .into_iter()
        .map(|((table, id), gone)| Touched { table, id, gone })
        .collect())
}

/// Ends the open step even if its work panics.
struct Open<'a>(&'a Database);
impl<'a> Open<'a> {
    fn new(db: &'a Database, id: i64) -> Open<'a> {
        *db.step.lock().unwrap_or_else(|p| p.into_inner()) = Some(id);
        Open(db)
    }
}
impl Drop for Open<'_> {
    fn drop(&mut self) {
        *self.0.step.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

impl Database {
    /// Run what Homebrew does by itself after an action, such as writing a
    /// rules text again: it is undone and redone together with the newest
    /// step. After an undo there is no step it belongs to.
    pub fn follow<T>(&self, f: impl FnOnce() -> CoreResult<T>) -> CoreResult<T> {
        if self.mode == OpenMode::ReadOnly {
            return f();
        }
        let newest: Option<(i64, bool)> = self
            .conn()
            .query_row(
                "SELECT id, undone FROM undo_steps ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let _open = match newest {
            Some((id, false)) => Some(Open::new(self, id)),
            _ => None,
        };
        f()
    }

    /// Run an action whose changes can be undone together. `label` says what
    /// it does ("Save card"), `of` is the table whose rows complete the name.
    pub fn record<T>(
        &self,
        label: &str,
        of: &str,
        f: impl FnOnce() -> CoreResult<T>,
    ) -> CoreResult<T> {
        if self.mode == OpenMode::ReadOnly {
            return f();
        }
        let id = {
            let conn = self.conn();
            conn.execute("INSERT INTO undo_steps(label) VALUES (?1)", [label])?;
            conn.last_insert_rowid()
        };
        let result = {
            let _open = Open::new(self, id);
            f()
        };
        // Also after an error: an earlier part of the action may be saved.
        let done = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            finish(&tx, id, label, of).and_then(|()| Ok(tx.commit()?))
        };
        if let Err(e) = done {
            tracing::warn!(error = %e, "could not keep a step to undo");
        }
        result
    }

    pub fn undo_state(&self) -> CoreResult<UndoState> {
        if self.mode == OpenMode::ReadOnly {
            return Ok(UndoState::default());
        }
        state(&self.conn())
    }

    /// Take back the newest step, or do the last undone one again.
    pub fn undo(&self, redo: bool) -> CoreResult<UndoReport> {
        if self.mode == OpenMode::ReadOnly {
            return Err(CoreError::Validation("project is open read-only".into()));
        }
        let mut conn = self.conn();
        // Changes made since without a transaction of ours.
        settle_unrecorded(&conn)?;
        let order = if redo { "ASC" } else { "DESC" };
        let (id, label): (i64, String) = conn
            .query_row(
                &format!("SELECT id, label FROM undo_steps WHERE undone = ?1 ORDER BY id {order} LIMIT 1"),
                [redo as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                CoreError::NotFound(if redo { "nothing to redo" } else { "nothing to undo" }.into())
            })?;
        let tx = conn.transaction()?;
        let walked = (|| {
            set_noting(&tx, false)?;
            let touched = walk(&tx, id, redo)?;
            tx.execute(
                "UPDATE undo_steps SET undone = ?2 WHERE id = ?1",
                params![id, !redo as i64],
            )?;
            Database::audit(
                &tx,
                if redo { "redo" } else { "undo" },
                "",
                &serde_json::json!({ "step": label }),
            )?;
            Ok(touched)
        })();
        let walked = match walked {
            Ok(touched) => tx.commit().map(|()| touched).map_err(CoreError::from),
            Err(e) => {
                let _ = tx.rollback();
                Err(e)
            }
        };
        match walked {
            Ok(touched) => Ok(UndoReport {
                label,
                touched,
                state: state(&conn)?,
            }),
            Err(e) => {
                // A commit that failed leaves its transaction open.
                if !conn.is_autocommit() {
                    let _ = conn.execute_batch("ROLLBACK");
                }
                // It would fail again, and keep what is under it out of reach.
                drop_step(&conn, id)?;
                let why = match &e {
                    CoreError::Validation(m) => m.clone(),
                    CoreError::Database(rusqlite::Error::SqliteFailure(f, _))
                        if f.code == rusqlite::ErrorCode::ConstraintViolation =>
                    {
                        "something added since depends on it or has its name".into()
                    }
                    _ => return Err(e),
                };
                let verb = if redo { "redo" } else { "undo" };
                Err(CoreError::Validation(format!(
                    "could not {verb} \"{label}\": {why}. Nothing was changed, and it is off the list."
                )))
            }
        }
    }
}
