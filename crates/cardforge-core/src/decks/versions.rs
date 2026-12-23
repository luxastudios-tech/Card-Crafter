//! Deck versions: the earlier states of a deck, kept each time it is saved,
//! with an optional note, so a change can be compared and taken back.

use super::{get_tx, save_tx, Deck, DeckEntry, DeckInput};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use crate::setup::versions::Prints;
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

/// Most versions without a note kept for one deck; the oldest go first.
/// Versions with a note are never dropped.
pub const MAX_UNNAMED: usize = 100;
pub const MAX_NOTE: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionData {
    name: String,
    #[serde(default)]
    description: String,
    cards: Vec<DeckEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    leader_id: Option<String>,
    #[serde(default, skip_serializing_if = "Prints::is_empty")]
    prints: Prints,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    format_id: Option<String>,
}

impl VersionData {
    fn of(d: &Deck) -> Self {
        Self {
            name: d.name.clone(),
            description: d.description.clone(),
            cards: d.cards.clone(),
            leader_id: d.leader_id.clone(),
            prints: d.prints.clone(),
            format_id: d.format_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckVersion {
    pub id: i64,
    pub note: String,
    pub created_at: String,
    pub name: String,
    pub description: String,
    pub cards: Vec<DeckEntry>,
    pub leader_id: Option<String>,
}

fn insert(tx: &Transaction<'_>, deck_id: &str, data: &VersionData, at: &str) -> CoreResult<i64> {
    tx.execute(
        "INSERT INTO deck_versions(deck_id, data, created_at) VALUES (?1, ?2, ?3)",
        params![deck_id, serde_json::to_string(data).unwrap_or_default(), at],
    )?;
    Ok(tx.last_insert_rowid())
}

fn latest(tx: &Transaction<'_>, deck_id: &str) -> CoreResult<Option<VersionData>> {
    Ok(tx
        .query_row(
            "SELECT data FROM deck_versions WHERE deck_id = ?1 ORDER BY id DESC LIMIT 1",
            [deck_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|s| serde_json::from_str(&s).ok()))
}

/// Keep the deck as it is after a save, and as it was before when it has no
/// versions yet. Nothing is added when the save changed nothing.
pub(super) fn record(tx: &Transaction<'_>, before: Option<&Deck>, after: &Deck) -> CoreResult<()> {
    let mut last = latest(tx, &after.id)?;
    if let Some(b) = before {
        // The deck as it was, unless that is already the newest version (it
        // is missing for decks made before versions were kept).
        let data = VersionData::of(b);
        if last.as_ref() != Some(&data) {
            insert(tx, &b.id, &data, &b.updated_at)?;
            last = Some(data);
        }
    }
    let data = VersionData::of(after);
    if last.as_ref() != Some(&data) {
        insert(tx, &after.id, &data, &after.updated_at)?;
        tx.execute(
            "DELETE FROM deck_versions WHERE deck_id = ?1 AND note = '' AND id NOT IN
               (SELECT id FROM deck_versions WHERE deck_id = ?1 AND note = '' ORDER BY id DESC LIMIT ?2)",
            params![after.id, MAX_UNNAMED as i64],
        )?;
    }
    Ok(())
}

/// A deck's versions, newest first. The newest is the deck as it is now.
pub fn list(db: &Database, deck_id: &str) -> CoreResult<Vec<DeckVersion>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT id, note, created_at, data FROM deck_versions WHERE deck_id = ?1 ORDER BY id DESC",
    )?;
    let rows = stmt
        .query_map([deck_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, note, created_at, data)| {
            let d: VersionData = serde_json::from_str(&data).ok()?;
            Some(DeckVersion {
                id,
                note,
                created_at,
                name: d.name,
                description: d.description,
                cards: d.cards,
                leader_id: d.leader_id,
            })
        })
        .collect())
}

/// Write a note on a version (empty removes it). Without a version id the
/// note goes on the deck as it is now. A version with a note is always kept.
pub fn set_note(
    project: &Project,
    deck_id: &str,
    version: Option<i64>,
    note: &str,
) -> CoreResult<()> {
    let note = note.trim();
    if note.chars().count() > MAX_NOTE {
        return Err(CoreError::Validation(format!(
            "a version note can be at most {MAX_NOTE} characters"
        )));
    }
    project.db().with_transaction(|tx| {
        let deck =
            get_tx(tx, deck_id)?.ok_or_else(|| CoreError::NotFound(format!("deck {deck_id}")))?;
        let id = match version {
            Some(v) => v,
            None => {
                record(tx, None, &deck)?;
                tx.query_row(
                    "SELECT max(id) FROM deck_versions WHERE deck_id = ?1",
                    [deck_id],
                    |r| r.get(0),
                )?
            }
        };
        let n = tx.execute(
            "UPDATE deck_versions SET note = ?3 WHERE id = ?1 AND deck_id = ?2",
            params![id, deck_id, note],
        )?;
        if n == 0 {
            return Err(CoreError::NotFound("that version of the deck".into()));
        }
        Ok(())
    })
}

/// Put a version's cards, leader, format and description back into the deck. The
/// deck keeps its name and its paired deck, and the state it had stays in
/// the list, so a restore can be taken back too.
pub fn restore(project: &Project, deck_id: &str, version: i64) -> CoreResult<Deck> {
    project.db().with_transaction(|tx| {
        let deck =
            get_tx(tx, deck_id)?.ok_or_else(|| CoreError::NotFound(format!("deck {deck_id}")))?;
        let data: VersionData = tx
            .query_row(
                "SELECT data FROM deck_versions WHERE id = ?1 AND deck_id = ?2",
                params![version, deck_id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .and_then(|s| serde_json::from_str(&s).ok())
            .ok_or_else(|| CoreError::NotFound("that version of the deck".into()))?;
        let saved = save_tx(
            tx,
            &DeckInput {
                id: Some(deck.id),
                name: deck.name,
                description: data.description,
                cards: data.cards,
                leader_id: data.leader_id,
                kind: deck.kind,
                secondary_id: deck.secondary_id,
                prints: data.prints,
                format_id: data.format_id,
            },
            false,
        )?;
        Database::audit(
            tx,
            "deck.restore_version",
            &format!("decks:{deck_id}"),
            &serde_json::json!({ "version": version, "at": now_iso() }),
        )?;
        Ok(saved)
    })
}
