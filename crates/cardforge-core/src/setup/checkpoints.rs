//! Named checkpoints of the card library: name a moment, see which cards
//! changed, went or came since, and put chosen ones back.

use super::cards::{self, CardQuery};
use super::health::Trouble;
use super::history;
use super::model::Card;
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub const MAX_NAME: usize = 120;
pub const MAX_CHECKPOINTS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub id: i64,
    pub name: String,
    pub created_at: String,
    pub cards: usize,
}

/// What a checkpoint keeps of a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CardCopy {
    card_type_id: String,
    name: String,
    values: Map<String, Value>,
    parked: Map<String, Value>,
    template_id: Option<String>,
    template_version: Option<u32>,
    layout: Map<String, Value>,
}

impl CardCopy {
    fn of(c: &Card) -> Self {
        CardCopy {
            card_type_id: c.card_type_id.clone(),
            name: c.name.clone(),
            values: c.values.clone(),
            parked: c.parked.clone(),
            template_id: c.template_id.clone(),
            template_version: c.template_version,
            layout: c.layout.clone(),
        }
    }

    fn into_card(self, id: String, created_at: String, at: String) -> Card {
        Card {
            id,
            card_type_id: self.card_type_id,
            name: self.name,
            is_demo: false,
            values: self.values,
            parked: self.parked,
            deleted_at: None,
            template_id: self.template_id,
            template_version: self.template_version,
            layout: self.layout,
            created_at,
            updated_at: at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    pub before: Card,
    pub now: Card,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gone {
    pub before: Card,
    /// Still in the trash; otherwise it was deleted for good.
    pub in_trash: bool,
}

/// What happened to the cards since a checkpoint.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub changed: Vec<Changed>,
    pub gone: Vec<Gone>,
    pub added: Vec<Card>,
    pub unchanged: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    /// Ids of the cards that are as they were again.
    pub restored: Vec<String>,
    /// Cards left as they are, and why.
    pub failed: Vec<Trouble>,
}

fn clean_name(name: &str) -> CoreResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::Validation("give the checkpoint a name".into()));
    }
    if name.chars().count() > MAX_NAME {
        return Err(CoreError::Validation(format!(
            "a checkpoint's name can be at most {MAX_NAME} characters"
        )));
    }
    Ok(name.to_string())
}

fn missing() -> CoreError {
    CoreError::NotFound("that checkpoint".into())
}

/// Newest first.
pub fn list(db: &Database) -> CoreResult<Vec<Checkpoint>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT id, name, created_at,
                (SELECT count(*) FROM checkpoint_cards c WHERE c.checkpoint_id = checkpoints.id)
         FROM checkpoints ORDER BY id DESC",
    )?;
    let out = stmt
        .query_map([], |r| {
            Ok(Checkpoint {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get(2)?,
                cards: r.get::<_, i64>(3)? as usize,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(out)
}

/// Keep every card of the library (not those in the trash) as it is now.
pub fn create(project: &Project, name: &str) -> CoreResult<Checkpoint> {
    let name = clean_name(name)?;
    let library = cards::list(project.db(), &CardQuery::default())?;
    project.db().with_transaction(|tx| {
        let n: i64 = tx.query_row("SELECT count(*) FROM checkpoints", [], |r| r.get(0))?;
        if n as usize >= MAX_CHECKPOINTS {
            return Err(CoreError::Validation(format!(
                "a project can have at most {MAX_CHECKPOINTS} checkpoints; delete one you no longer need"
            )));
        }
        let now = now_iso();
        tx.execute(
            "INSERT INTO checkpoints(name, created_at) VALUES (?1, ?2)",
            params![name, now],
        )?;
        let id = tx.last_insert_rowid();
        let mut state = tx
            .prepare("INSERT OR IGNORE INTO checkpoint_states(id, data) VALUES (?1, ?2)")?;
        let mut member = tx.prepare(
            "INSERT INTO checkpoint_cards(checkpoint_id, card_id, state_id, card_created_at) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for c in &library {
            let data = serde_json::to_string(&CardCopy::of(c)).unwrap_or_default();
            let hash = hex::encode(Sha256::digest(data.as_bytes()));
            state.execute(params![hash, data])?;
            member.execute(params![id, c.id, hash, c.created_at])?;
        }
        Ok(Checkpoint {
            id,
            name: name.clone(),
            created_at: now,
            cards: library.len(),
        })
    })
}

pub fn rename(project: &Project, id: i64, name: &str) -> CoreResult<()> {
    let name = clean_name(name)?;
    project.db().with_transaction(|tx| {
        match tx.execute(
            "UPDATE checkpoints SET name = ?2 WHERE id = ?1",
            params![id, name],
        )? {
            0 => Err(missing()),
            _ => Ok(()),
        }
    })
}

/// Forget a checkpoint. The cards themselves stay as they are.
pub fn delete(project: &Project, id: i64, confirmed: bool) -> CoreResult<()> {
    if !confirmed {
        return Err(CoreError::Cancelled(
            "deleting a checkpoint needs confirmation".into(),
        ));
    }
    project.db().with_transaction(|tx| {
        tx.execute(
            "DELETE FROM checkpoint_cards WHERE checkpoint_id = ?1",
            [id],
        )?;
        if tx.execute("DELETE FROM checkpoints WHERE id = ?1", [id])? == 0 {
            return Err(missing());
        }
        tx.execute(
            "DELETE FROM checkpoint_states WHERE id NOT IN (SELECT state_id FROM checkpoint_cards)",
            [],
        )?;
        Ok(())
    })
}

/// The cards a checkpoint holds, by name.
fn held(conn: &Connection, id: i64) -> CoreResult<Vec<Card>> {
    let at: String = conn
        .query_row(
            "SELECT created_at FROM checkpoints WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(missing)?;
    let mut stmt = conn.prepare(
        "SELECT c.card_id, c.card_created_at, s.data FROM checkpoint_cards c
         JOIN checkpoint_states s ON s.id = c.state_id WHERE c.checkpoint_id = ?1",
    )?;
    let rows = stmt
        .query_map([id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = rows
        .into_iter()
        .map(|(card, created, data)| {
            let copy: CardCopy = serde_json::from_str(&data)
                .map_err(|e| CoreError::Validation(format!("this checkpoint is damaged: {e}")))?;
            Ok(copy.into_card(card, created, at.clone()))
        })
        .collect::<CoreResult<Vec<Card>>>()?;
    out.sort_by_cached_key(|c| (c.name.to_lowercase(), c.id.clone()));
    Ok(out)
}

/// What changed since the checkpoint.
pub fn compare(project: &Project, id: i64) -> CoreResult<Comparison> {
    let held = held(&project.db().conn(), id)?;
    let library = cards::list(project.db(), &CardQuery::default())?;
    let trash: HashSet<String> = cards::list(
        project.db(),
        &CardQuery {
            trashed: true,
            ..Default::default()
        },
    )?
    .into_iter()
    .map(|c| c.id)
    .collect();
    let mut now: HashMap<String, Card> =
        library.iter().map(|c| (c.id.clone(), c.clone())).collect();
    let mut out = Comparison::default();
    for before in held {
        match now.remove(&before.id) {
            Some(c) if CardCopy::of(&c) == CardCopy::of(&before) => out.unchanged += 1,
            Some(c) => out.changed.push(Changed { before, now: c }),
            None => out.gone.push(Gone {
                in_trash: trash.contains(&before.id),
                before,
            }),
        }
    }
    out.added = library
        .into_iter()
        .filter(|c| now.contains_key(&c.id))
        .collect();
    Ok(out)
}

/// Put chosen cards back as they were. A card that can not go back, because
/// the project no longer has something it needs, is left alone and reported;
/// the others still go. Every card's present state joins its history first.
pub fn restore(project: &Project, id: i64, card_ids: &[String]) -> CoreResult<Restored> {
    let wanted: HashSet<&str> = card_ids.iter().map(String::as_str).collect();
    project.db().with_transaction(|tx| {
        let mut out = Restored::default();
        for c in held(tx, id)? {
            if !wanted.contains(c.id.as_str()) {
                continue;
            }
            let (card_id, name, created) = (c.id.clone(), c.name.clone(), c.created_at.clone());
            let is_new = cards::get_tx(tx, &card_id)?.is_none();
            tx.execute_batch("SAVEPOINT one_card")?;
            tx.execute(
                "UPDATE cards SET deleted_at = NULL WHERE id = ?1",
                [&card_id],
            )?;
            match history::put(tx, &card_id, c) {
                Ok(_) => {
                    if is_new {
                        tx.execute(
                            "UPDATE cards SET created_at = ?2 WHERE id = ?1",
                            [&card_id, &created],
                        )?;
                    }
                    out.restored.push(card_id);
                }
                Err(CoreError::Validation(e)) => {
                    tx.execute_batch("ROLLBACK TO one_card")?;
                    out.failed.push(Trouble {
                        id: card_id,
                        name,
                        problems: vec![e],
                    });
                }
                Err(e) => return Err(e),
            }
            tx.execute_batch("RELEASE one_card")?;
        }
        Database::audit(
            tx,
            "checkpoint.restore",
            &id.to_string(),
            &serde_json::json!({ "restored": out.restored, "failed": out.failed.len() }),
        )?;
        Ok(out)
    })
}
