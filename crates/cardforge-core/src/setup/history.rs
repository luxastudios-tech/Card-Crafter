//! Earlier states of a card. The database keeps them by itself (triggers of
//! migration 15), whatever changed the card; this module lists them, lets
//! the creator name one, and puts one back.

use super::cards::{self, CardInput};
use super::model::Card;
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::project::Project;
use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde::Serialize;

const MAX_NOTE: usize = 200;
const COLUMNS: &str = "h.id, h.note, h.saved_at, h.card_type_id, h.name, h.data, h.parked, h.template_id, h.template_version, h.layout, c.id, c.created_at";

/// A card as it was after an earlier save.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardState {
    pub id: i64,
    pub note: String,
    /// When the card was saved like this.
    pub saved_at: String,
    pub card: Card,
}

fn read(r: &Row<'_>) -> rusqlite::Result<CardState> {
    let json = |i: usize| -> rusqlite::Result<serde_json::Map<String, serde_json::Value>> {
        Ok(serde_json::from_str(&r.get::<_, String>(i)?).unwrap_or_default())
    };
    let saved_at: String = r.get(2)?;
    Ok(CardState {
        id: r.get(0)?,
        note: r.get(1)?,
        saved_at: saved_at.clone(),
        card: Card {
            id: r.get(10)?,
            card_type_id: r.get(3)?,
            name: r.get(4)?,
            is_demo: false,
            values: json(5)?,
            parked: json(6)?,
            deleted_at: None,
            template_id: r.get(7)?,
            template_version: r.get::<_, Option<i64>>(8)?.map(|v| v.max(1) as u32),
            layout: json(9)?,
            created_at: r.get(11)?,
            updated_at: saved_at,
        },
    })
}

/// A card's earlier states, newest first. The card as it is now is not one
/// of them.
pub fn list(db: &Database, card_id: &str) -> CoreResult<Vec<CardState>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM card_history h JOIN cards c ON c.id = h.card_id
         WHERE h.card_id = ?1 ORDER BY h.id DESC"
    ))?;
    let out = stmt
        .query_map([card_id], read)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(out)
}

/// Write a note on an earlier state (empty removes it). A state with a note
/// is always kept.
pub fn set_note(project: &Project, card_id: &str, state: i64, note: &str) -> CoreResult<()> {
    let note = note.trim();
    if note.chars().count() > MAX_NOTE {
        return Err(CoreError::Validation(format!(
            "a note can be at most {MAX_NOTE} characters"
        )));
    }
    project.db().with_transaction(|tx| {
        let n = tx.execute(
            "UPDATE card_history SET note = ?3 WHERE id = ?1 AND card_id = ?2",
            params![state, card_id, note],
        )?;
        if n == 0 {
            return Err(CoreError::NotFound("that state of the card".into()));
        }
        Ok(())
    })
}

/// Make the card what it was. The state it had joins the history, so this
/// can be taken back too. Refused, with the reasons, when the project no
/// longer has something the old state needs.
pub fn restore(project: &Project, card_id: &str, state: i64) -> CoreResult<Card> {
    project.db().with_transaction(|tx| {
        let old = tx
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM card_history h JOIN cards c ON c.id = h.card_id
                     WHERE h.id = ?1 AND h.card_id = ?2"
                ),
                params![state, card_id],
                read,
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound("that state of the card".into()))?;
        put(tx, card_id, old.card)
    })
}

/// Make a card what `c` is, all of it. The card is made if it is gone.
pub(super) fn put(tx: &Transaction<'_>, card_id: &str, c: Card) -> CoreResult<Card> {
    let parked = serde_json::to_string(&c.parked).unwrap_or_else(|_| "{}".into());
    let input = CardInput {
        id: Some(card_id.to_string()),
        card_type_id: c.card_type_id,
        name: c.name,
        values: c.values,
        parked: None,
        template_id: Some(c.template_id),
        layout: Some(c.layout),
    };
    if cards::get_tx(tx, card_id)?.is_some() {
        cards::save_tx(tx, input, false)?;
    } else {
        cards::insert_with_id_tx(tx, input)?;
    }
    // Exactly the values kept aside then, and the template version it was
    // drawn with while that still exists.
    tx.execute(
        "UPDATE cards SET parked = ?2 WHERE id = ?1",
        params![card_id, parked],
    )?;
    tx.execute(
        "UPDATE cards SET template_version = ?2 WHERE id = ?1 AND EXISTS
           (SELECT 1 FROM template_versions v JOIN card_types t ON t.id = cards.card_type_id
            WHERE v.version = ?2
              AND v.template_id = coalesce(cards.template_id, json_extract(t.data, '$.templateId')))",
        params![card_id, c.template_version.map(|v| v as i64)],
    )?;
    cards::get_tx(tx, card_id)?.ok_or_else(|| CoreError::NotFound(card_id.to_string()))
}
