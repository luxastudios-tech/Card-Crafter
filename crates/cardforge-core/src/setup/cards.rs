//! Card storage. Phase A provides the store, validation against card types
//! and a list query; the card editor and library screens build on it.

use super::model::*;
use super::refs::{self, State};
use super::validate;
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Deserialize;

fn row_to_card(r: &rusqlite::Row<'_>) -> rusqlite::Result<Card> {
    let data: String = r.get(4)?;
    Ok(Card {
        id: r.get(0)?,
        card_type_id: r.get(1)?,
        name: r.get(2)?,
        is_demo: r.get::<_, i64>(3)? != 0,
        values: serde_json::from_str(&data).unwrap_or_default(),
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

const COLUMNS: &str = "id, card_type_id, name, is_demo, data, created_at, updated_at";

pub(crate) fn load_all(conn: &Connection) -> CoreResult<Vec<Card>> {
    let mut stmt = conn.prepare(&format!("SELECT {COLUMNS} FROM cards ORDER BY name COLLATE NOCASE"))?;
    let rows = stmt.query_map([], row_to_card)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardQuery {
    /// Case-insensitive match on the card name.
    pub search: Option<String>,
    pub card_type_id: Option<String>,
}

pub fn list(db: &Database, q: &CardQuery) -> CoreResult<Vec<Card>> {
    let conn = db.conn();
    let search = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let pattern = search.map(|s| format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards
         WHERE (?1 IS NULL OR name LIKE ?1 ESCAPE '\\')
           AND (?2 IS NULL OR card_type_id = ?2)
         ORDER BY name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map(params![pattern, q.card_type_id], row_to_card)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get(db: &Database, id: &str) -> CoreResult<Card> {
    get_tx(&db.conn(), id)?.ok_or_else(|| CoreError::NotFound(format!("card {id}")))
}

fn get_tx(conn: &Connection, id: &str) -> CoreResult<Option<Card>> {
    Ok(conn.query_row(&format!("SELECT {COLUMNS} FROM cards WHERE id = ?1"), [id], row_to_card).optional()?)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInput {
    pub id: Option<String>,
    pub card_type_id: String,
    pub name: String,
    #[serde(default)]
    pub values: serde_json::Map<String, serde_json::Value>,
}

pub fn save(project: &Project, input: CardInput) -> CoreResult<Card> {
    project.db().with_transaction(|tx| save_tx(tx, input, false))
}

pub(crate) fn save_tx(tx: &Transaction<'_>, input: CardInput, demo: bool) -> CoreResult<Card> {
    let name = validate::item_name(&input.name, "card")?;
    let state = State::load(tx)?;
    let ty = state
        .card_type(&input.card_type_id)
        .ok_or_else(|| CoreError::Validation("choose a card type that exists".into()))?
        .clone();
    let existing = match &input.id {
        Some(id) => get_tx(tx, id)?,
        None => None,
    };
    if input.id.is_some() && existing.is_none() && !demo {
        return Err(CoreError::NotFound(format!("card {}", input.id.unwrap_or_default())));
    }

    let mut values = serde_json::Map::new();
    let mut problems = vec![];
    for key in input.values.keys() {
        if !ty.fields.iter().any(|f| &f.id == key) {
            problems.push(format!("\"{key}\" is not a field of this card type"));
        }
    }
    for f in &ty.fields {
        let mut v = input.values.get(&f.id).cloned().filter(|v| !v.is_null());
        if v.is_none() && existing.is_none() {
            v = f.default.clone();
        }
        match v {
            Some(v) => {
                if let Err(e) = validate::check_field_value(f, &v) {
                    problems.push(format!("{} {e}", f.label));
                }
                for t in refs::field_value_targets(f, &v) {
                    if !state.resolves(&t) {
                        problems.push(format!("{}: {}", f.label, state.describe_missing(&t)));
                    }
                }
                values.insert(f.id.clone(), v);
            }
            None if f.required => problems.push(format!("{} is required", f.label)),
            None => {}
        }
    }
    if !problems.is_empty() {
        return Err(CoreError::Validation(problems.join("; ")));
    }

    let now = now_iso();
    let data = serde_json::Value::Object(values).to_string();
    let id = match existing {
        Some(c) => {
            tx.execute(
                "UPDATE cards SET card_type_id = ?2, name = ?3, data = ?4, is_demo = ?5, updated_at = ?6 WHERE id = ?1",
                params![c.id, input.card_type_id, name, data, demo as i64, now],
            )?;
            c.id
        }
        None => {
            let id = match input.id {
                Some(id) => {
                    validate::uuid(&id)?;
                    id
                }
                None => uuid::Uuid::new_v4().to_string(),
            };
            tx.execute(
                "INSERT INTO cards(id, card_type_id, name, is_demo, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![id, input.card_type_id, name, demo as i64, data, now],
            )?;
            id
        }
    };
    Database::audit(tx, "card.save", &format!("cards:{id}"), &serde_json::json!({ "name": name }))?;
    get_tx(tx, &id)?.ok_or_else(|| CoreError::NotFound(id))
}

/// Delete a card. The removed card is kept in the audit log.
pub fn delete(project: &Project, id: &str, confirmed: bool) -> CoreResult<()> {
    if !confirmed {
        return Err(CoreError::Cancelled("deleting a card needs confirmation".into()));
    }
    project.db().with_transaction(|tx| {
        let card = get_tx(tx, id)?.ok_or_else(|| CoreError::NotFound(format!("card {id}")))?;
        tx.execute("DELETE FROM cards WHERE id = ?1", [id])?;
        Database::audit(tx, "card.delete", &format!("cards:{id}"), &serde_json::to_value(&card).unwrap_or_default())?;
        Ok(())
    })
}
