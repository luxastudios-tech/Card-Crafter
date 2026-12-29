//! Saved decks: storage (create, rename, duplicate, delete), checking a deck
//! against the game's deck rules, and deck files for export and import.
//!
//! Decks belong to a project and name its cards by id. Every limit comes from
//! the project's own rules (`GameRules.deck`, card type copy limits and the
//! creator's custom deck rules); nothing here assumes one game.

pub mod finish;
pub mod versions;

use crate::db::Database;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{atomic_write, now_iso};
use crate::project::Project;
use crate::setup::cards::{kept_out, keyword_ids, refs_of_kind, text_keywords};
use crate::setup::model::*;
use crate::setup::refs::State;
use crate::setup::validate;
use crate::setup::versions::Prints;
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

pub const MAX_NAME: usize = 60;
pub const MAX_DESCRIPTION: usize = 2000;
/// Most different cards in one deck.
pub const MAX_ENTRIES: usize = 500;
/// Most copies of one card in one deck (whatever the rules allow).
pub const MAX_COUNT: u32 = 99;
/// Most decks in one project.
pub const MAX_DECKS: usize = 1000;
pub const DECK_FILE_FORMAT: &str = "cardforge-deck";
pub const DECK_FILE_VERSION: u32 = 1;

/// Which of a player's decks this is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeckKind {
    #[default]
    Primary,
    Secondary,
}

impl DeckKind {
    pub fn is_primary(&self) -> bool {
        *self == DeckKind::Primary
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckEntry {
    pub card_id: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deck {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_demo: bool,
    pub cards: Vec<DeckEntry>,
    /// The deck's leader card, when the game has a leader rule. Kept apart
    /// from `cards`.
    #[serde(default)]
    pub leader_id: Option<String>,
    /// Primary (the usual deck) or secondary (games with a secondary deck
    /// rule, such as an extra deck).
    #[serde(default)]
    pub kind: DeckKind,
    /// Primary decks: the secondary deck built together with this one (a
    /// side deck or spell book). Picking this deck for a match picks it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_id: Option<String>,
    /// Which copies are foils or other versions of their card: card id ->
    /// print -> copies (the leader's too). The rest are plain.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prints: Prints,
    /// The format of the game the deck is built for (`GameRules::formats`);
    /// none: the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Deck {
    /// Cards counting copies (not the leader).
    pub fn size(&self) -> u32 {
        self.cards.iter().map(|e| e.count).sum()
    }

    /// One card id per copy, in list order (what a match is started with).
    pub fn card_ids(&self) -> Vec<String> {
        self.cards
            .iter()
            .flat_map(|e| std::iter::repeat_n(e.card_id.clone(), e.count as usize))
            .collect()
    }
}

/// A deck with the cards of the secondary deck it is paired with, for
/// giving a player everything in it.
pub fn with_pair(deck: &Deck, all: &[Deck]) -> Deck {
    let mut out = deck.clone();
    let pair = (deck.secondary_id.as_ref()).and_then(|id| all.iter().find(|d| d.id == *id));
    let Some(pair) = pair else {
        return out;
    };
    for e in &pair.cards {
        match out.cards.iter_mut().find(|x| x.card_id == e.card_id) {
            Some(x) => x.count += e.count,
            None => out.cards.push(e.clone()),
        }
    }
    for (card, prints) in &pair.prints {
        let mine = out.prints.entry(card.clone()).or_default();
        for (print, n) in prints {
            *mine.entry(print.clone()).or_default() += n;
        }
    }
    out
}

/// What the editor sends to save a deck. Without an id a new deck is made.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub cards: Vec<DeckEntry>,
    #[serde(default)]
    pub leader_id: Option<String>,
    #[serde(default)]
    pub kind: DeckKind,
    /// Primary decks: the secondary deck paired with this one.
    #[serde(default)]
    pub secondary_id: Option<String>,
    /// Which copies are foils or other versions of their card.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prints: Prints,
    /// The format the deck is built for; none: the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_id: Option<String>,
}

#[derive(Deserialize, Serialize, Default)]
struct DeckData {
    #[serde(default)]
    cards: Vec<DeckEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    leader: Option<String>,
    #[serde(default, skip_serializing_if = "DeckKind::is_primary")]
    kind: DeckKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secondary: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    prints: Prints,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    format: Option<String>,
}

/// Copies of a card in a deck, the leader's included.
fn copies_of(cards: &[DeckEntry], leader: Option<&str>, card_id: &str) -> u32 {
    let n: u32 = cards
        .iter()
        .filter(|e| e.card_id == card_id)
        .map(|e| e.count)
        .sum();
    n + u32::from(leader == Some(card_id))
}

/// Keep `prints` to cards in the deck and to as many copies as it has.
/// Prints a card no longer has are kept: they are shown as plain until the
/// version comes back.
pub fn clean_prints(prints: &Prints, cards: &[DeckEntry], leader: Option<&str>) -> Prints {
    prints
        .iter()
        .map(|(id, p)| {
            (
                id.clone(),
                crate::setup::versions::cap(p, copies_of(cards, leader, id)),
            )
        })
        .filter(|(_, p)| !p.is_empty())
        .collect()
}

const COLUMNS: &str = "id, name, description, is_demo, data, created_at, updated_at";

fn row_to_deck(r: &rusqlite::Row<'_>) -> rusqlite::Result<Deck> {
    let data: String = r.get(4)?;
    let d: DeckData = serde_json::from_str(&data).unwrap_or_default();
    Ok(Deck {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        is_demo: r.get::<_, i64>(3)? != 0,
        cards: d.cards,
        leader_id: d.leader,
        kind: d.kind,
        secondary_id: d.secondary,
        prints: d.prints,
        format_id: d.format,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

// ------------------------------------------------------------------ storage

/// Every deck of the project, by name.
pub fn list(db: &Database) -> CoreResult<Vec<Deck>> {
    list_on(&db.conn())
}

pub(crate) fn list_on(conn: &rusqlite::Connection) -> CoreResult<Vec<Deck>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM decks ORDER BY name COLLATE NOCASE"
    ))?;
    let rows = stmt
        .query_map([], row_to_deck)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get(db: &Database, id: &str) -> CoreResult<Deck> {
    let conn = db.conn();
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM decks WHERE id = ?1"),
        [id],
        row_to_deck,
    )
    .optional()?
    .ok_or_else(|| CoreError::NotFound(format!("deck {id}")))
}

fn get_tx(tx: &Transaction<'_>, id: &str) -> CoreResult<Option<Deck>> {
    Ok(tx
        .query_row(
            &format!("SELECT {COLUMNS} FROM decks WHERE id = ?1"),
            [id],
            row_to_deck,
        )
        .optional()?)
}

fn name_taken(tx: &Transaction<'_>, name: &str, except: Option<&str>) -> CoreResult<bool> {
    let n: i64 = tx.query_row(
        "SELECT count(*) FROM decks WHERE name = ?1 COLLATE NOCASE AND id IS NOT ?2",
        params![name, except],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// Check the parts of a deck that do not depend on the game's rules, and
/// merge repeated entries for the same card.
type Cleaned = (String, String, Vec<DeckEntry>, Option<String>);

fn clean(input: &DeckInput) -> CoreResult<Cleaned> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(CoreError::Validation(format!(
            "a deck needs a name of 1 to {MAX_NAME} characters"
        )));
    }
    if input.description.chars().count() > MAX_DESCRIPTION {
        return Err(CoreError::Validation(format!(
            "a deck description can be at most {MAX_DESCRIPTION} characters"
        )));
    }
    let mut cards: Vec<DeckEntry> = vec![];
    for e in &input.cards {
        validate::uuid(&e.card_id)?;
        if e.count == 0 {
            continue;
        }
        match cards.iter_mut().find(|x| x.card_id == e.card_id) {
            Some(x) => x.count += e.count,
            None => cards.push(e.clone()),
        }
    }
    if cards.len() > MAX_ENTRIES {
        return Err(CoreError::Validation(format!(
            "a deck can have at most {MAX_ENTRIES} different cards"
        )));
    }
    if let Some(e) = cards.iter().find(|e| e.count > MAX_COUNT) {
        return Err(CoreError::Validation(format!(
            "a deck can have at most {MAX_COUNT} copies of one card (card {})",
            e.card_id
        )));
    }
    let leader = match input.leader_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(id) => {
            validate::uuid(id)?;
            Some(id.to_string())
        }
    };
    Ok((name, input.description.trim().to_string(), cards, leader))
}

pub(crate) fn save_tx(tx: &Transaction<'_>, input: &DeckInput, demo: bool) -> CoreResult<Deck> {
    let (name, description, cards, leader) = clean(input)?;
    let existing = match &input.id {
        Some(id) => get_tx(tx, id)?,
        None => None,
    };
    if name_taken(tx, &name, existing.as_ref().map(|d| d.id.as_str()))? {
        return Err(CoreError::AlreadyExists(format!(
            "a deck called \"{name}\""
        )));
    }
    let secondary = match input.secondary_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(sid) => {
            if input.kind != DeckKind::Primary {
                return Err(CoreError::Validation(
                    "only a primary deck can be paired with a secondary deck".into(),
                ));
            }
            match get_tx(tx, sid)? {
                Some(d) if d.kind == DeckKind::Secondary => Some(sid.to_string()),
                _ => {
                    return Err(CoreError::Validation(
                        "the paired deck is not a secondary deck of this project".into(),
                    ))
                }
            }
        }
    };
    // A secondary deck's leader is the one it is built for (its stats can
    // set the secondary deck's rules); it never starts the match.
    let data = serde_json::to_string(&DeckData {
        prints: clean_prints(&input.prints, &cards, leader.as_deref()),
        cards,
        leader,
        kind: input.kind,
        secondary,
        format: input
            .format_id
            .as_deref()
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(|f| f.chars().take(MAX_NAME).collect()),
    })
    .unwrap_or_default();
    let before = existing.clone();
    let now = now_iso();
    let id = match existing {
        // Editing a demo deck makes it the user's own.
        Some(d) => {
            tx.execute(
                "UPDATE decks SET name = ?2, description = ?3, data = ?4, is_demo = ?5, updated_at = ?6 WHERE id = ?1",
                params![d.id, name, description, data, demo as i64, now],
            )?;
            d.id
        }
        None => {
            let count: i64 = tx.query_row("SELECT count(*) FROM decks", [], |r| r.get(0))?;
            if count as usize >= MAX_DECKS {
                return Err(CoreError::Validation(format!(
                    "a project can have at most {MAX_DECKS} decks"
                )));
            }
            let id = match &input.id {
                Some(id) => {
                    validate::uuid(id)?;
                    id.clone()
                }
                None => uuid::Uuid::new_v4().to_string(),
            };
            tx.execute(
                &format!("INSERT INTO decks({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)"),
                params![id, name, description, demo as i64, data, now],
            )?;
            id
        }
    };
    Database::audit(
        tx,
        "deck.save",
        &format!("decks:{id}"),
        &serde_json::json!({ "name": name }),
    )?;
    let saved = get_tx(tx, &id)?.ok_or_else(|| CoreError::NotFound(id))?;
    versions::record(tx, before.as_ref(), &saved)?;
    Ok(saved)
}

/// Create or update a deck. Decks may be saved while they break the game's
/// deck rules (they are works in progress); [`check`] reports the problems.
pub fn save(project: &Project, input: DeckInput) -> CoreResult<Deck> {
    project
        .db()
        .with_transaction(|tx| save_tx(tx, &input, false))
}

pub fn rename(project: &Project, id: &str, name: &str) -> CoreResult<Deck> {
    project.db().with_transaction(|tx| {
        let d = get_tx(tx, id)?.ok_or_else(|| CoreError::NotFound(format!("deck {id}")))?;
        save_tx(
            tx,
            &DeckInput {
                id: Some(d.id),
                name: name.into(),
                description: d.description,
                cards: d.cards,
                leader_id: d.leader_id,
                kind: d.kind,
                secondary_id: d.secondary_id,
                prints: d.prints,
                format_id: d.format_id,
            },
            false,
        )
    })
}

/// Save a primary deck and the secondary deck built together with it, in
/// one step. The secondary deck is built for the primary deck's leader, and
/// the primary deck is paired with it.
pub fn save_pair(
    project: &Project,
    primary: DeckInput,
    secondary: DeckInput,
) -> CoreResult<(Deck, Deck)> {
    project.db().with_transaction(|tx| {
        let second = save_tx(
            tx,
            &DeckInput {
                kind: DeckKind::Secondary,
                leader_id: primary.leader_id.clone(),
                format_id: primary.format_id.clone(),
                secondary_id: None,
                ..secondary.clone()
            },
            false,
        )?;
        let first = save_tx(
            tx,
            &DeckInput {
                kind: DeckKind::Primary,
                secondary_id: Some(second.id.clone()),
                ..primary.clone()
            },
            false,
        )?;
        Ok((first, second))
    })
}

fn copy_name(tx: &Transaction<'_>, name: &str) -> CoreResult<String> {
    let base = match name.rfind(" (copy") {
        Some(i)
            if name.ends_with(')')
                && name[i + 6..name.len() - 1]
                    .trim()
                    .chars()
                    .all(|c| c.is_ascii_digit()) =>
        {
            &name[..i]
        }
        _ => name,
    };
    let base: String = base.chars().take(MAX_NAME - 10).collect();
    let mut candidate = format!("{base} (copy)");
    let mut n = 2;
    while name_taken(tx, &candidate, None)? {
        candidate = format!("{base} (copy {n})");
        n += 1;
    }
    Ok(candidate)
}

/// Copy a deck under a new name. Copies are never demo decks.
pub fn duplicate(project: &Project, id: &str) -> CoreResult<Deck> {
    project.db().with_transaction(|tx| {
        let d = get_tx(tx, id)?.ok_or_else(|| CoreError::NotFound(format!("deck {id}")))?;
        let name = copy_name(tx, &d.name)?;
        // A paired secondary deck is copied too, so the copies are built
        // together without changing the original's.
        let secondary_id = match d.secondary_id.as_deref().map(|s| get_tx(tx, s)) {
            Some(Ok(Some(sd))) => {
                let name = copy_name(tx, &sd.name)?;
                Some(
                    save_tx(
                        tx,
                        &DeckInput {
                            id: None,
                            name,
                            description: sd.description,
                            cards: sd.cards,
                            leader_id: sd.leader_id,
                            kind: sd.kind,
                            secondary_id: None,
                            prints: sd.prints,
                            format_id: sd.format_id,
                        },
                        false,
                    )?
                    .id,
                )
            }
            Some(Err(e)) => return Err(e),
            _ => None,
        };
        save_tx(
            tx,
            &DeckInput {
                id: None,
                name,
                description: d.description,
                cards: d.cards,
                leader_id: d.leader_id,
                kind: d.kind,
                secondary_id,
                prints: d.prints,
                format_id: d.format_id,
            },
            false,
        )
    })
}

/// Delete a deck. Needs `confirmed`; the deck is written to the audit log.
pub fn delete(project: &Project, id: &str, confirmed: bool) -> CoreResult<()> {
    if !confirmed {
        return Err(CoreError::Validation(
            "deleting a deck needs confirmation".into(),
        ));
    }
    project.db().with_transaction(|tx| {
        let d = get_tx(tx, id)?.ok_or_else(|| CoreError::NotFound(format!("deck {id}")))?;
        tx.execute("DELETE FROM decks WHERE id = ?1", [id])?;
        // Primary decks paired with it are no longer paired.
        let paired: Vec<(String, String)> = {
            let mut stmt = tx.prepare("SELECT id, data FROM decks")?;
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        for (other, data) in paired {
            let Ok(mut dd) = serde_json::from_str::<DeckData>(&data) else {
                continue;
            };
            if dd.secondary.as_deref() == Some(id) {
                dd.secondary = None;
                tx.execute(
                    "UPDATE decks SET data = ?2 WHERE id = ?1",
                    params![other, serde_json::to_string(&dd).unwrap_or_default()],
                )?;
            }
        }
        Database::audit(
            tx,
            "deck.delete",
            &format!("decks:{id}"),
            &serde_json::to_value(&d).unwrap_or_default(),
        )?;
        Ok(())
    })
}

/// Take cards out of every deck, as entries and as the leader (used when
/// the cards go to the trash). Returns how many decks changed. A demo deck
/// stays a demo deck: only missing cards are taken out.
pub fn remove_cards(project: &Project, ids: &[String]) -> CoreResult<usize> {
    project.db().with_transaction(|tx| {
        let all: Vec<Deck> = {
            let mut stmt = tx.prepare(&format!("SELECT {COLUMNS} FROM decks"))?;
            let rows = stmt
                .query_map([], row_to_deck)?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let mut changed = 0;
        for d in all {
            let cards: Vec<DeckEntry> = d
                .cards
                .iter()
                .filter(|e| !ids.contains(&e.card_id))
                .cloned()
                .collect();
            let leader_id = d.leader_id.clone().filter(|l| !ids.contains(l));
            if cards.len() == d.cards.len() && leader_id == d.leader_id {
                continue;
            }
            save_tx(
                tx,
                &DeckInput {
                    id: Some(d.id.clone()),
                    name: d.name.clone(),
                    description: d.description.clone(),
                    cards,
                    leader_id,
                    kind: d.kind,
                    secondary_id: d.secondary_id.clone(),
                    prints: d.prints.clone(),
                    format_id: d.format_id.clone(),
                },
                d.is_demo,
            )?;
            Database::audit(
                tx,
                "deck.remove_cards",
                &format!("decks:{}", d.id),
                &serde_json::json!({ "cards": ids }),
            )?;
            changed += 1;
        }
        Ok(changed)
    })
}

// ------------------------------------------------------------------ demo decks

/// Add the demo decks (flagged as demo) that the project does not have yet.
/// A demo card is found by its demo id, or else by its name (a game
/// installed from an addon has the demo's cards under new ids). Entries for
/// demo cards the project does not have are left out.
pub fn add_demo(project: &Project) -> CoreResult<usize> {
    let demo_names: HashMap<String, String> = crate::setup::demo::card_names();
    project.db().with_transaction(|tx| {
        let find = |id: &str| -> CoreResult<Option<String>> {
            let present: i64 = tx.query_row(
                "SELECT count(*) FROM cards WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| r.get(0),
            )?;
            if present > 0 {
                return Ok(Some(id.to_string()));
            }
            let Some(name) = demo_names.get(id) else {
                return Ok(None);
            };
            Ok(tx
                .query_row(
                    "SELECT id FROM cards WHERE name = ?1 COLLATE NOCASE AND deleted_at IS NULL ORDER BY is_demo DESC LIMIT 1",
                    [name],
                    |r| r.get(0),
                )
                .optional()?)
        };
        let mut added = 0;
        for d in crate::setup::demo::decks() {
            if get_tx(tx, &d.id)?.is_some() || name_taken(tx, &d.name, None)? {
                continue;
            }
            let mut cards: Vec<DeckEntry> = vec![];
            for e in d.cards {
                if let Some(card_id) = find(&e.card_id)? {
                    match cards.iter_mut().find(|x| x.card_id == card_id) {
                        Some(x) => x.count += e.count,
                        None => cards.push(DeckEntry {
                            card_id,
                            count: e.count,
                        }),
                    }
                }
            }
            if cards.is_empty() {
                continue;
            }
            let leader_id = match d.leader_id {
                Some(l) => find(&l)?,
                None => None,
            };
            save_tx(
                tx,
                &DeckInput {
                    format_id: None,
                    id: Some(d.id),
                    name: d.name,
                    description: d.description,
                    cards,
                    leader_id,
                    kind: d.kind,
                    secondary_id: None,
                    prints: Prints::new(),
                },
                true,
            )?;
            added += 1;
        }
        Ok(added)
    })
}

/// Remove demo decks the user has not changed.
pub fn remove_demo(project: &Project) -> CoreResult<usize> {
    project
        .db()
        .with_transaction(|tx| Ok(tx.execute("DELETE FROM decks WHERE is_demo = 1", [])?))
}

// ------------------------------------------------------------------ checking

/// One broken rule. `cardIds` names the cards involved, when there are some.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckProblem {
    pub kind: ProblemKind,
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProblemKind {
    TooFew,
    TooMany,
    Copies,
    MissingCard,
    Element,
    ElementCount,
    Rule,
    /// No leader chosen, a leader that is gone, or one that may not lead.
    Leader,
    /// A card does not match the leader's elements.
    LeaderElement,
    /// Games with card packs: a card the player has not unlocked, or more
    /// copies than the player owns.
    Locked,
    /// A card in the wrong one of a player's decks (primary or secondary).
    Section,
    /// Sealed and draft: a card the player did not open or pick, or more
    /// copies than they have.
    Pool,
    /// The deck is built for a format the game no longer has.
    Format,
}

/// The deck's leader, for games with a leader rule.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderReport {
    /// What the game calls a leader.
    pub label: String,
    pub card_id: Option<String>,
    /// The leader's elements (element fields and element cost).
    pub elements: Vec<String>,
    /// With "match the leader's elements" on: the elements cards may use
    /// (the leader's and the always-allowed ones). Empty when off.
    pub allowed_elements: Vec<String>,
    pub counts_toward_size: bool,
}

/// A count a deck rule is about, for the editor's live totals.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleCount {
    pub name: String,
    pub count: u32,
    pub min: Option<u32>,
    pub max: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckReport {
    pub valid: bool,
    pub size: u32,
    pub min_size: u32,
    pub max_size: Option<u32>,
    /// Element ids used by the deck's cards.
    pub elements: Vec<String>,
    pub rules: Vec<RuleCount>,
    pub problems: Vec<DeckProblem>,
    /// Present when the game has a leader rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<LeaderReport>,
}

/// What a card is, for deck checks.
struct CardFacts<'a> {
    card: &'a Card,
    ty: Option<&'a CardTypeData>,
    elements: Vec<String>,
    rarities: Vec<String>,
    keywords: Vec<String>,
    tags: Vec<String>,
    /// Elements named in the card's element cost (not "any").
    cost_elements: Vec<String>,
}

impl CardFacts<'_> {
    /// The card's elements and the elements of its cost, for leader checks.
    fn identity(&self) -> BTreeSet<String> {
        self.elements
            .iter()
            .chain(&self.cost_elements)
            .cloned()
            .collect()
    }
}

/// Rarity ids a card has (from its rarity fields).
pub(crate) fn card_rarities(state: &State, card: &Card) -> Vec<String> {
    facts(state, card).rarities
}

fn facts<'a>(state: &'a State, card: &'a Card) -> CardFacts<'a> {
    let ty = state.card_type(&card.card_type_id);
    let (elements, rarities, keywords, tags) = match ty {
        Some(t) => {
            let mut kws = keyword_ids(card, t);
            for k in text_keywords(state, card, t) {
                if !kws.contains(&k) {
                    kws.push(k);
                }
            }
            (
                refs_of_kind(card, t, FieldKind::Element)
                    .into_iter()
                    .map(String::from)
                    .collect(),
                refs_of_kind(card, t, FieldKind::Rarity)
                    .into_iter()
                    .map(String::from)
                    .collect(),
                kws,
                refs_of_kind(card, t, FieldKind::Tags)
                    .into_iter()
                    .chain(refs_of_kind(card, t, FieldKind::Choice))
                    .map(|x| x.trim().to_string())
                    .collect(),
            )
        }
        None => (vec![], vec![], vec![], vec![]),
    };
    let mut cost_elements: Vec<String> = vec![];
    if let Some(t) = ty {
        for f in t.fields.iter().filter(|f| f.kind == FieldKind::ElementCost) {
            if let Some(obj) = card.values.get(&f.id).and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    if k != ANY_ELEMENT
                        && (is_x(v) || v.as_f64().is_some_and(|n| n > 0.0))
                        && !cost_elements.contains(k)
                    {
                        cost_elements.push(k.clone());
                    }
                }
            }
        }
    }
    CardFacts {
        card,
        ty,
        elements,
        rarities,
        keywords,
        tags,
        cost_elements,
    }
}

fn matches(f: &CardFacts<'_>, filter: &DeckCardFilter) -> bool {
    filter
        .card_type_id
        .as_ref()
        .is_none_or(|t| f.card.card_type_id == *t)
        && filter
            .element_id
            .as_ref()
            .is_none_or(|e| f.elements.contains(e))
        && filter
            .keyword_id
            .as_ref()
            .is_none_or(|k| f.keywords.contains(k))
        && filter
            .rarity_id
            .as_ref()
            .is_none_or(|r| f.rarities.contains(r))
        && filter
            .tag
            .as_ref()
            .is_none_or(|t| f.tags.iter().any(|x| x.eq_ignore_ascii_case(t.trim())))
}

fn copies(n: u32) -> String {
    if n == 1 {
        "1 copy".into()
    } else {
        format!("{n} copies")
    }
}

fn cards_word(n: u32) -> String {
    if n == 1 {
        "1 card".into()
    } else {
        format!("{n} cards")
    }
}

fn names(state: &State, ids: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    ids.into_iter()
        .map(|b| {
            state
                .name_of(SetupKind::Element, b.as_ref())
                .unwrap_or("an unknown element")
                .to_string()
        })
        .collect()
}

/// Why a card may not lead a deck under `rule`, if it may not.
fn not_eligible(state: &State, f: &CardFacts<'_>, rule: &LeaderRule) -> Option<String> {
    let e = &rule.eligible;
    let mut needs = vec![];
    if !e.card_type_ids.is_empty() && !e.card_type_ids.contains(&f.card.card_type_id) {
        let n: Vec<&str> = e
            .card_type_ids
            .iter()
            .filter_map(|t| state.name_of(SetupKind::CardType, t))
            .collect();
        needs.push(format!("be a {}", n.join(" or ")));
    }
    if !e.rarity_ids.is_empty() && !f.rarities.iter().any(|r| e.rarity_ids.contains(r)) {
        let n: Vec<&str> = e
            .rarity_ids
            .iter()
            .filter_map(|r| state.name_of(SetupKind::Rarity, r))
            .collect();
        needs.push(format!("be {}", n.join(" or ")));
    }
    // Tags come from tag fields, and from the words of one-line text fields
    // (so a Supertype of "Legendary" counts as the tag Legendary).
    let mut labels: Vec<&str> = f.tags.iter().map(String::as_str).collect();
    if let Some(t) = f.ty {
        for field in t.fields.iter().filter(|x| x.kind == FieldKind::Text) {
            if let Some(v) = f.card.values.get(&field.id).and_then(|v| v.as_str()) {
                labels.extend(
                    v.split(|c: char| c.is_whitespace() || c == ',')
                        .filter(|w| !w.is_empty()),
                );
                labels.push(v.trim());
            }
        }
    }
    let missing: Vec<&str> = e
        .tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !labels.iter().any(|x| x.eq_ignore_ascii_case(t)))
        .collect();
    if !missing.is_empty() {
        needs.push(format!(
            "have the tag{} {}",
            if missing.len() == 1 { "" } else { "s" },
            missing.join(", ")
        ));
    }
    if needs.is_empty() {
        None
    } else {
        Some(format!(
            "{} cannot be the {}: it must {}",
            f.card.name,
            rule.label,
            needs.join(" and ")
        ))
    }
}

/// Most copies of a card a deck of this game may hold; `None`: no limit.
pub fn copy_limit(state: &State, card: &Card) -> Option<u32> {
    limit_of(state, &state.rules.deck, &facts(state, card))
}

fn limit_of(state: &State, rules: &DeckRules, f: &CardFacts<'_>) -> Option<u32> {
    let by_rarity = f
        .rarities
        .iter()
        .filter_map(|r| rules.max_copies_by_rarity.get(r).copied())
        .min();
    match keyword_copy_limit(state, f.card, f.ty) {
        // A keyword ("any number of Rats") replaces every other limit.
        Some(k) => k,
        None => {
            f.ty.and_then(|t| t.restrictions.max_copies_per_deck)
                .or(by_rarity)
                .or(rules.max_copies)
        }
    }
}

/// The copy limit a card's keywords give it, if one of them sets one:
/// `Some(None)` is no limit. With several, the most generous wins.
pub fn keyword_copy_limit(
    state: &State,
    card: &Card,
    ty: Option<&CardTypeData>,
) -> Option<Option<u32>> {
    let ty = ty?;
    if !state.keywords.iter().any(|(_, k)| k.deck_copies.is_some()) {
        return None;
    }
    // Keyword id -> its values on this card (fields, then text, then innate).
    let mut entries: Vec<(String, serde_json::Map<String, serde_json::Value>)> = vec![];
    for f in ty.fields.iter().filter(|f| f.kind == FieldKind::Keywords) {
        if let Some(v) = card.values.get(&f.id) {
            entries.extend(keyword_entries(v));
        }
    }
    for f in ty
        .fields
        .iter()
        .filter(|f| matches!(f.kind, FieldKind::Text | FieldKind::LongText))
    {
        let Some(text) = card.values.get(&f.id).and_then(|v| v.as_str()) else {
            continue;
        };
        for token in crate::setup::cards::braced_tokens(text) {
            let Some((i, rest)) = crate::engine::match_keyword_token(
                token,
                state.keywords.iter().map(|(k, _)| k.name.as_str()),
            ) else {
                continue;
            };
            let (item, kw) = &state.keywords[i];
            let mut values = serde_json::Map::new();
            for (p, word) in kw.parameters.iter().zip(rest.split_whitespace()) {
                if let Ok(n) = word.parse::<i64>() {
                    values.insert(p.key.clone(), n.into());
                }
            }
            entries.push((item.id.clone(), values));
        }
    }
    for v in &ty.keywords {
        entries.extend(keyword_entries(v));
    }
    let mut best: Option<Option<u32>> = None;
    for (id, values) in entries {
        let Some((_, kw)) = state.keywords.iter().find(|(k, _)| k.id == id) else {
            continue;
        };
        let Some(dc) = &kw.deck_copies else {
            continue;
        };
        let from_param = dc.param.as_ref().and_then(|key| {
            values
                .get(key)
                .or_else(|| {
                    kw.parameters
                        .iter()
                        .find(|p| p.key == *key)
                        .and_then(|p| p.default.as_ref())
                })
                .and_then(|v| v.as_i64())
                .map(|n| n.clamp(0, MAX_COUNT as i64) as u32)
        });
        let limit = from_param.or(dc.copies);
        best = Some(match (best, limit) {
            (None, l) => l,
            (Some(None), _) | (_, None) => None,
            (Some(Some(a)), Some(b)) => Some(a.max(b)),
        });
    }
    best
}

/// Check a deck's cards (and its leader, for games with a leader rule)
/// against the project's deck rules.
pub fn check(state: &State, deck_cards: &[DeckEntry], leader_id: Option<&str>) -> DeckReport {
    let mut rules = state.rules.deck.clone();
    if let Some(ls) = leader_stats_for(state, leader_id) {
        if let Some(n) = ls.deck_min_size {
            rules.min_size = n;
        }
        if ls.deck_max_size.is_some() {
            rules.max_size = ls.deck_max_size;
        }
    }
    check_with(state, &rules, deck_cards, leader_id)
}

/// The stats of a deck's leader, when the game lets leaders set stats and
/// the card is still in the project.
fn leader_stats_for(
    state: &State,
    leader_id: Option<&str>,
) -> Option<crate::setup::leader::LeaderStats> {
    state
        .rules
        .deck
        .leader
        .as_ref()
        .filter(|r| r.leader_stats)?;
    let id = leader_id?;
    let card = state
        .cards
        .iter()
        .find(|c| c.id == id && c.deleted_at.is_none())?;
    crate::setup::leader::of_values(&card.values)
}

/// Check a deck against the given deck-building rules.
pub(crate) fn check_with(
    state: &State,
    rules: &DeckRules,
    deck_cards: &[DeckEntry],
    leader_id: Option<&str>,
) -> DeckReport {
    let leader_rule = rules.leader.as_ref();
    let leader_id = leader_id.filter(|_| leader_rule.is_some());
    let mut problems = vec![];
    let live_card = |id: &str| {
        state
            .cards
            .iter()
            .find(|c| c.id == id && c.deleted_at.is_none())
    };
    // The leader counts as one copy of its card for copy limits, elements
    // and custom rules; for size only when the rule says so.
    let mut owned: Vec<DeckEntry> = deck_cards.to_vec();
    if let Some(l) = leader_id {
        match owned.iter_mut().find(|e| e.card_id == l) {
            Some(e) => e.count += 1,
            None => owned.push(DeckEntry {
                card_id: l.to_string(),
                count: 1,
            }),
        }
    }
    let cards = &owned[..];
    let mut size: u32 = deck_cards.iter().map(|e| e.count).sum();
    let mut leader_report = None;
    if let Some(rule) = leader_rule {
        let mut report = LeaderReport {
            label: rule.label.clone(),
            card_id: leader_id.map(String::from),
            elements: vec![],
            allowed_elements: vec![],
            counts_toward_size: rule.counts_toward_size,
        };
        match leader_id {
            None => problems.push(DeckProblem {
                kind: ProblemKind::Leader,
                message: format!("choose a {} for the deck", rule.label),
                card_ids: vec![],
            }),
            Some(l) => {
                if rule.counts_toward_size {
                    size += 1;
                }
                match live_card(l) {
                    None => problems.push(DeckProblem {
                        kind: ProblemKind::Leader,
                        message: format!(
                            "the deck's {} is no longer in the project (deleted or in the trash)",
                            rule.label
                        ),
                        card_ids: vec![l.to_string()],
                    }),
                    Some(c) => {
                        let f = facts(state, c);
                        if let Some(why) = not_eligible(state, &f, rule) {
                            problems.push(DeckProblem {
                                kind: ProblemKind::Leader,
                                message: why,
                                card_ids: vec![l.to_string()],
                            });
                        }
                        let mut own = f.identity();
                        // A double-sided leader has the elements of both
                        // sides (a Water leader whose back is Fire is both).
                        if let Some(back) =
                            crate::setup::back::back_card(c, |id| state.card_type(id).cloned())
                        {
                            own.extend(facts(state, &back).identity());
                        }
                        if rule.match_elements {
                            let mut allowed = own.clone();
                            allowed.extend(rule.always_allowed_elements.iter().cloned());
                            report.allowed_elements = allowed.into_iter().collect();
                        }
                        report.elements = own.into_iter().collect();
                    }
                }
            }
        }
        if rule.match_elements && leader_id.is_some_and(|l| live_card(l).is_some()) {
            for e in deck_cards {
                let Some(c) = live_card(&e.card_id) else {
                    continue;
                };
                let f = facts(state, c);
                if rule.only_element_costs && f.cost_elements.is_empty() {
                    continue;
                }
                let bad: Vec<String> = f
                    .identity()
                    .into_iter()
                    .filter(|x| !report.allowed_elements.contains(x))
                    .collect();
                if !bad.is_empty() {
                    problems.push(DeckProblem {
                        kind: ProblemKind::LeaderElement,
                        message: format!(
                            "{} is {}, which the {} does not have",
                            c.name,
                            names(state, &bad).join(" and "),
                            rule.label
                        ),
                        card_ids: vec![e.card_id.clone()],
                    });
                }
            }
        }
        leader_report = Some(report);
    }
    let live: Vec<(&DeckEntry, CardFacts<'_>)> = cards
        .iter()
        .filter_map(|e| {
            state
                .cards
                .iter()
                .find(|c| c.id == e.card_id && c.deleted_at.is_none())
                .map(|c| (e, facts(state, c)))
        })
        .collect();

    let missing: Vec<String> = deck_cards
        .iter()
        .filter(|e| !live.iter().any(|(x, _)| x.card_id == e.card_id))
        .map(|e| e.card_id.clone())
        .collect();
    if !missing.is_empty() {
        let n = missing.len() as u32;
        problems.push(DeckProblem {
            kind: ProblemKind::MissingCard,
            message: format!(
                "{} no longer in the project (deleted or in the trash)",
                if n == 1 {
                    "1 card is".to_string()
                } else {
                    format!("{n} cards are")
                }
            ),
            card_ids: missing,
        });
    }

    if size < rules.min_size {
        problems.push(DeckProblem {
            kind: ProblemKind::TooFew,
            message: format!(
                "the deck has {}; it needs at least {}",
                cards_word(size),
                rules.min_size
            ),
            card_ids: vec![],
        });
    }
    if let Some(max) = rules.max_size {
        if size > max {
            problems.push(DeckProblem {
                kind: ProblemKind::TooMany,
                message: format!(
                    "the deck has {}; it can have at most {max}",
                    cards_word(size)
                ),
                card_ids: vec![],
            });
        }
    }

    // Copy limits: the card type's limit, else the lowest rarity limit, else the game's.
    for (e, f) in &live {
        if let Some(limit) = limit_of(state, rules, f) {
            if e.count > limit {
                problems.push(DeckProblem {
                    kind: ProblemKind::Copies,
                    message: format!(
                        "{}: {} in the deck; at most {} allowed",
                        f.card.name,
                        copies(e.count),
                        copies(limit)
                    ),
                    card_ids: vec![e.card_id.clone()],
                });
            }
        }
    }

    let mut used: BTreeSet<String> = BTreeSet::new();
    for (_, f) in &live {
        used.extend(f.elements.iter().cloned());
    }
    let (ids, named): (Vec<String>, Vec<&str>) = live
        .iter()
        .filter(|(_, f)| kept_out(state, f.card))
        .map(|(e, f)| (e.card_id.clone(), f.card.name.as_str()))
        .unzip();
    if !ids.is_empty() {
        problems.push(DeckProblem {
            kind: ProblemKind::Rule,
            message: format!("not for decks, only during a match: {}", named.join(", ")),
            card_ids: ids,
        });
    }
    if !rules.allowed_elements.is_empty() {
        for (e, f) in &live {
            let bad: Vec<&String> = f
                .elements
                .iter()
                .filter(|x| !rules.allowed_elements.contains(x))
                .collect();
            if !bad.is_empty() {
                let names: Vec<&str> = bad
                    .iter()
                    .map(|b| {
                        state
                            .name_of(SetupKind::Element, b)
                            .unwrap_or("an unknown element")
                    })
                    .collect();
                problems.push(DeckProblem {
                    kind: ProblemKind::Element,
                    message: format!(
                        "{} is {}, which decks may not use",
                        f.card.name,
                        names.join(" and ")
                    ),
                    card_ids: vec![e.card_id.clone()],
                });
            }
        }
    }
    if let Some(max) = rules.max_elements {
        if used.len() as u32 > max {
            let names: Vec<&str> = used
                .iter()
                .map(|b| state.name_of(SetupKind::Element, b).unwrap_or("?"))
                .collect();
            problems.push(DeckProblem {
                kind: ProblemKind::ElementCount,
                message: format!(
                    "the deck mixes {} elements ({}); at most {max} allowed",
                    used.len(),
                    names.join(", ")
                ),
                card_ids: vec![],
            });
        }
    }

    // A leader that sets player stats may add deck limits of its own.
    let leader_rules: Vec<DeckRule> = leader_rule
        .filter(|r| r.leader_stats)
        .and(leader_id)
        .and_then(live_card)
        .and_then(|c| crate::setup::leader::of_values(&c.values))
        .map(|ls| ls.deck_rules)
        .unwrap_or_default();
    let mut counts = vec![];
    for r in rules.custom.iter().chain(&leader_rules) {
        let hits: Vec<&(&DeckEntry, CardFacts<'_>)> = live
            .iter()
            .filter(|(_, f)| r.filters().any(|x| matches(f, x)))
            .collect();
        let n: u32 = hits.iter().map(|(e, _)| e.count).sum();
        if r.every_card {
            let misses: Vec<&(&DeckEntry, CardFacts<'_>)> = live
                .iter()
                .filter(|(_, f)| !r.filters().any(|x| matches(f, x)))
                .collect();
            if !misses.is_empty() {
                let names: Vec<&str> = misses.iter().map(|(_, f)| f.card.name.as_str()).collect();
                problems.push(DeckProblem {
                    kind: ProblemKind::Rule,
                    message: format!(
                        "{}: every card must be one of these; not {}",
                        r.name,
                        names.join(", ")
                    ),
                    card_ids: misses.iter().map(|(e, _)| e.card_id.clone()).collect(),
                });
            }
        }
        // "Every card" shows as needing all of the deck's cards.
        let all: u32 = live.iter().map(|(e, _)| e.count).sum();
        counts.push(RuleCount {
            name: r.name.clone(),
            count: n,
            min: if r.every_card {
                Some(r.min.unwrap_or(0).max(all))
            } else {
                r.min
            },
            max: r.max,
        });
        if let Some(min) = r.min {
            if n < min {
                problems.push(DeckProblem {
                    kind: ProblemKind::Rule,
                    message: format!("{}: the deck has {n}; it needs at least {min}", r.name),
                    card_ids: vec![],
                });
            }
        }
        if let Some(max) = r.max {
            if n > max {
                problems.push(DeckProblem {
                    kind: ProblemKind::Rule,
                    message: format!("{}: the deck has {n}; it can have at most {max}", r.name),
                    card_ids: hits.iter().map(|(e, _)| e.card_id.clone()).collect(),
                });
            }
        }
    }

    DeckReport {
        valid: problems.is_empty(),
        size,
        min_size: rules.min_size,
        max_size: rules.max_size,
        elements: used.into_iter().collect(),
        rules: counts,
        problems,
        leader: leader_report,
    }
}

/// Check a deck of either kind. A secondary deck is checked against the
/// secondary deck rule (its size, copies, card types and own rules, with
/// the game's element and rarity limits); a primary deck also may not hold
/// cards that belong only in the secondary deck.
pub fn check_kind(
    state: &State,
    deck_cards: &[DeckEntry],
    leader_id: Option<&str>,
    kind: DeckKind,
) -> DeckReport {
    let Some(mut sd) = state.rules.deck.secondary.clone() else {
        return check(state, deck_cards, leader_id);
    };
    // The leader may set the secondary deck's size, card types and rules.
    if let Some(ls) = leader_stats_for(state, leader_id) {
        if let Some(n) = ls.secondary_min_size {
            sd.min_size = n;
        }
        if ls.secondary_max_size.is_some() {
            sd.max_size = ls.secondary_max_size;
        }
        if !ls.secondary_card_type_ids.is_empty() {
            sd.card_type_ids = ls.secondary_card_type_ids.clone();
        }
        sd.custom.extend(ls.secondary_deck_rules);
    }
    let type_of = |id: &str| {
        state
            .cards
            .iter()
            .find(|c| c.id == id && c.deleted_at.is_none())
            .map(|c| (c.name.clone(), c.card_type_id.clone()))
    };
    let types: Vec<&str> = sd
        .card_type_ids
        .iter()
        .filter_map(|t| state.name_of(SetupKind::CardType, t))
        .collect();
    match kind {
        DeckKind::Primary => {
            let mut report = check(state, deck_cards, leader_id);
            if sd.only_there && !sd.card_type_ids.is_empty() {
                let wrong: Vec<(String, String)> = deck_cards
                    .iter()
                    .filter_map(|e| {
                        type_of(&e.card_id)
                            .filter(|(_, t)| sd.card_type_ids.contains(t))
                            .map(|(n, _)| (e.card_id.clone(), n))
                    })
                    .collect();
                if !wrong.is_empty() {
                    let names: Vec<&str> = wrong.iter().map(|(_, n)| n.as_str()).collect();
                    report.problems.push(DeckProblem {
                        kind: ProblemKind::Section,
                        message: format!(
                            "{} cards go in the {} deck, not the {} deck: {}",
                            types.join(" and "),
                            sd.label.trim(),
                            sd.primary_label.trim(),
                            names.join(", ")
                        ),
                        card_ids: wrong.into_iter().map(|(id, _)| id).collect(),
                    });
                    report.valid = false;
                }
            }
            report
        }
        DeckKind::Secondary => {
            let mut d = state.rules.deck.clone();
            d.min_size = sd.min_size;
            d.max_size = sd.max_size;
            if sd.max_copies.is_some() {
                d.max_copies = sd.max_copies;
            }
            d.custom = sd.custom.clone();
            d.leader = None;
            let mut report = check_with(state, &d, deck_cards, None);
            if let (Some(l), Some(rule)) = (leader_id, &state.rules.deck.leader) {
                if !state
                    .cards
                    .iter()
                    .any(|c| c.id == l && c.deleted_at.is_none())
                {
                    report.problems.push(DeckProblem {
                        kind: ProblemKind::Leader,
                        message: format!(
                            "the {} this deck is built for is no longer in the project",
                            rule.label
                        ),
                        card_ids: vec![l.to_string()],
                    });
                    report.valid = false;
                }
            }
            if !sd.card_type_ids.is_empty() {
                let wrong: Vec<(String, String)> = deck_cards
                    .iter()
                    .filter_map(|e| {
                        type_of(&e.card_id)
                            .filter(|(_, t)| !sd.card_type_ids.contains(t))
                            .map(|(n, _)| (e.card_id.clone(), n))
                    })
                    .collect();
                if !wrong.is_empty() {
                    let names: Vec<&str> = wrong.iter().map(|(_, n)| n.as_str()).collect();
                    report.problems.push(DeckProblem {
                        kind: ProblemKind::Section,
                        message: format!(
                            "only {} cards can be in the {} deck: {}",
                            types.join(" and "),
                            sd.label.trim(),
                            names.join(", ")
                        ),
                        card_ids: wrong.into_iter().map(|(id, _)| id).collect(),
                    });
                    report.valid = false;
                }
            }
            report
        }
    }
}

/// Load the project and check one of its decks.
pub fn check_deck(project: &Project, id: &str) -> CoreResult<DeckReport> {
    let deck = get(project.db(), id)?;
    let state = State::load(&project.db().conn())?;
    Ok(check_in_format(
        state,
        &deck.cards,
        deck.leader_id.as_deref(),
        deck.kind,
        deck.format_id.as_deref(),
    ))
}

/// Check a deck against the rules of the format it is built for. When the
/// game no longer has that format, the main rules are used and the report
/// says so.
pub fn check_in_format(
    mut state: State,
    deck_cards: &[DeckEntry],
    leader_id: Option<&str>,
    kind: DeckKind,
    format_id: Option<&str>,
) -> DeckReport {
    let known = state.rules.use_format(format_id).is_ok();
    let mut report = check_kind(&state, deck_cards, leader_id, kind);
    if !known {
        report.problems.insert(
            0,
            DeckProblem {
                kind: ProblemKind::Format,
                message: "this deck is built for a format the game no longer has; pick another"
                    .into(),
                card_ids: vec![],
            },
        );
        report.valid = false;
    }
    report
}

// ------------------------------------------------------------------ files

/// A deck as a file to share. Card names, and the cards' keys in the
/// published game, travel with the ids, so a deck can be imported into a
/// project or installed game whose cards have other ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckFile {
    pub format: String,
    pub format_version: u32,
    #[serde(default)]
    pub exported_with: String,
    /// The published game the deck was made for (projects that were
    /// published, and the Player). Cards then carry their `key` in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<DeckFileSource>,
    /// The project the deck was exported from (CardForge only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<DeckFileSource>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub cards: Vec<DeckFileEntry>,
    /// The deck's leader (older files have none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<DeckFileEntry>,
    /// Primary or secondary (older files are primary).
    #[serde(default, skip_serializing_if = "DeckKind::is_primary")]
    pub kind: DeckKind,
    /// The game's format the deck is built for, by its key and name; none:
    /// the main one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_format: Option<DeckFileSource>,
}

impl DeckFile {
    /// The format of these rules the file's deck is for: the one with its
    /// key, else the one with its name.
    pub fn format_in(&self, rules: &GameRules) -> Option<String> {
        let f = self.play_format.as_ref()?;
        rules
            .formats
            .iter()
            .find(|x| x.id == f.id)
            .or_else(|| {
                rules
                    .formats
                    .iter()
                    .find(|x| x.name.trim().eq_ignore_ascii_case(f.name.trim()))
            })
            .map(|x| x.id.clone())
    }
}

/// Where a deck file came from: an id and a name to show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckFileSource {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckFileEntry {
    #[serde(default)]
    pub card_id: Option<String>,
    /// The card's stable key in the published game (`game`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default)]
    pub name: String,
    pub count: u32,
    /// How many of the copies are which foil or version.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prints: BTreeMap<String, u32>,
}

/// Build a deck file. `name_of` and `key_of` look a card id up.
pub fn deck_file(
    deck: &Deck,
    game: Option<DeckFileSource>,
    project: Option<DeckFileSource>,
    name_of: impl Fn(&str) -> String,
    key_of: impl Fn(&str) -> Option<String>,
    rules: &GameRules,
) -> DeckFile {
    let entry = |id: &str, count: u32| DeckFileEntry {
        card_id: Some(id.to_string()),
        key: key_of(id),
        name: name_of(id),
        count,
        prints: deck.prints.get(id).cloned().unwrap_or_default(),
    };
    DeckFile {
        format: DECK_FILE_FORMAT.into(),
        format_version: DECK_FILE_VERSION,
        exported_with: format!("Homebrew {}", env!("CARGO_PKG_VERSION")),
        game,
        project,
        name: deck.name.clone(),
        description: deck.description.clone(),
        cards: deck
            .cards
            .iter()
            .map(|e| entry(&e.card_id, e.count))
            .collect(),
        leader: deck.leader_id.as_deref().map(|id| entry(id, 1)),
        kind: deck.kind,
        play_format: deck.format_id.as_deref().and_then(|id| {
            Some(DeckFileSource {
                id: id.to_string(),
                name: rules.format_name(Some(id))?.to_string(),
            })
        }),
    }
}

/// Card keys in a published game, by card id: what the project recorded
/// when it published the game, or what an installed game recorded.
pub(crate) fn card_keys(project: &Project, game_id: &str) -> CoreResult<BTreeMap<String, String>> {
    let conn = project.db().conn();
    let mut out = BTreeMap::new();
    for sql in [
        "SELECT item_id, item_key FROM addon_export_keys WHERE addon_id = ?1 AND kind = 'card'",
        "SELECT item_id, item_key FROM addon_items WHERE addon_id = ?1 AND kind = 'card'",
    ] {
        let mut st = conn.prepare(sql)?;
        let rows = st.query_map([game_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for r in rows {
            let (id, key) = r?;
            out.entry(id).or_insert(key);
        }
    }
    Ok(out)
}

pub fn export(project: &Project, id: &str) -> CoreResult<DeckFile> {
    let deck = get(project.db(), id)?;
    let state = State::load(&project.db().conn())?;
    let name_of = |cid: &str| {
        state
            .cards
            .iter()
            .find(|c| c.id == cid)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    };
    // A published project names its game, so the Player can match its cards.
    let (game, keys) = match crate::publish::published_game(project) {
        Some((gid, gname)) => {
            let keys = card_keys(project, &gid)?;
            (
                Some(DeckFileSource {
                    id: gid,
                    name: gname,
                }),
                keys,
            )
        }
        None => (None, BTreeMap::new()),
    };
    let m = project.manifest();
    let source = DeckFileSource {
        id: m.id.clone(),
        name: m.name.clone(),
    };
    Ok(deck_file(
        &deck,
        game,
        Some(source),
        name_of,
        |cid| keys.get(cid).cloned(),
        &state.rules,
    ))
}

/// What an import did. Unmatched entries are left out of the deck.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckImport {
    pub deck: Deck,
    /// Entries matched by name because neither the id nor the key was found.
    pub matched_by_name: Vec<String>,
    /// Entries with no card in the project, by name (or id).
    pub unmatched: Vec<String>,
    /// The file was made for another game or project (its name), so cards
    /// were matched by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_source: Option<String>,
}

/// Refuse files that are not deck files this version can read.
pub fn check_file(file: &DeckFile) -> CoreResult<()> {
    if file.format != DECK_FILE_FORMAT {
        return Err(CoreError::Validation(format!(
            "this is not a Homebrew deck file (format \"{}\")",
            file.format
        )));
    }
    if file.format_version > DECK_FILE_VERSION {
        return Err(CoreError::Validation(format!(
            "this deck file was made by a newer Homebrew (deck format {}; this version reads {DECK_FILE_VERSION})",
            file.format_version
        )));
    }
    if file.cards.len() > MAX_ENTRIES * 2 {
        return Err(CoreError::Validation(
            "this deck file lists too many cards".into(),
        ));
    }
    Ok(())
}

/// A deck file's cards matched to card ids.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MatchedDeck {
    pub cards: Vec<DeckEntry>,
    pub leader_id: Option<String>,
    pub prints: Prints,
    pub matched_by_name: Vec<String>,
    pub unmatched: Vec<String>,
}

/// Match a deck file's entries to `live` cards: by id, then by key (with
/// `id_of_key`), then by name (ignoring case). Counts are merged and capped
/// at `max_count`.
pub fn match_entries(
    file: &DeckFile,
    live: &[&Card],
    id_of_key: impl Fn(&str) -> Option<String>,
    max_count: u32,
) -> MatchedDeck {
    let mut out = MatchedDeck::default();
    let mut find = |e: &DeckFileEntry| -> Option<String> {
        if let Some(c) = e
            .card_id
            .as_ref()
            .and_then(|id| live.iter().find(|c| c.id == *id))
        {
            return Some(c.id.clone());
        }
        if let Some(id) = e.key.as_deref().and_then(&id_of_key) {
            if live.iter().any(|c| c.id == id) {
                return Some(id);
            }
        }
        let name = e.name.trim();
        if let Some(c) = live
            .iter()
            .find(|c| !name.is_empty() && c.name.eq_ignore_ascii_case(name))
        {
            out.matched_by_name.push(e.name.clone());
            return Some(c.id.clone());
        }
        out.unmatched.push(if e.name.is_empty() {
            e.key
                .clone()
                .or_else(|| e.card_id.clone())
                .unwrap_or_default()
        } else {
            e.name.clone()
        });
        None
    };
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    let mut order: Vec<String> = vec![];
    let mut found = vec![];
    let mut prints = Prints::new();
    for e in &file.cards {
        if let Some(id) = find(e) {
            prints
                .entry(id.clone())
                .or_default()
                .extend(e.prints.clone());
            found.push((id, e.count));
        }
    }
    let leader_id = file.leader.as_ref().and_then(&mut find);
    if let (Some(id), Some(l)) = (&leader_id, &file.leader) {
        prints
            .entry(id.clone())
            .or_default()
            .extend(l.prints.clone());
    }
    for (id, count) in found {
        if count == 0 {
            continue;
        }
        if !counts.contains_key(&id) {
            order.push(id.clone());
        }
        let n = counts.entry(id).or_insert(0);
        *n = n.saturating_add(count).min(max_count);
    }
    out.cards = order
        .into_iter()
        .map(|id| DeckEntry {
            count: counts[&id],
            card_id: id,
        })
        .collect();
    out.prints = clean_prints(&prints, &out.cards, leader_id.as_deref());
    out.leader_id = leader_id;
    out
}

/// Import a deck file as a new deck. Cards are found by id, then by their
/// key in the published game, then by name (case-insensitive, cards in the
/// trash ignored). A taken name gets "(copy)".
pub fn import(project: &Project, file: &DeckFile) -> CoreResult<DeckImport> {
    check_file(file)?;
    let state = State::load(&project.db().conn())?;
    let live: Vec<&Card> = state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .collect();
    // Keys of the file's game, as this project knows them (it published the
    // game, or has it installed).
    let by_key: BTreeMap<String, String> = match &file.game {
        Some(g) => card_keys(project, &g.id)?
            .into_iter()
            .map(|(id, key)| (key, id))
            .collect(),
        None => BTreeMap::new(),
    };
    let m = match_entries(file, &live, |k| by_key.get(k).cloned(), MAX_COUNT);
    let same_project = file
        .project
        .as_ref()
        .is_some_and(|p| p.id == project.manifest().id);
    let same_game = file.game.is_some() && !by_key.is_empty();
    let other_source = if same_project || same_game {
        None
    } else {
        file.game.as_ref().or(file.project.as_ref()).map(|s| {
            if s.name.is_empty() {
                s.id.clone()
            } else {
                s.name.clone()
            }
        })
    };
    let deck = project.db().with_transaction(|tx| {
        let wanted: String = file.name.trim().chars().take(MAX_NAME).collect();
        let wanted = if wanted.is_empty() {
            "Imported deck".to_string()
        } else {
            wanted
        };
        let name = if name_taken(tx, &wanted, None)? {
            copy_name(tx, &wanted)?
        } else {
            wanted
        };
        let description: String = file.description.chars().take(MAX_DESCRIPTION).collect();
        save_tx(
            tx,
            &DeckInput {
                id: None,
                name,
                description,
                cards: m.cards,
                leader_id: m.leader_id,
                kind: file.kind,
                secondary_id: None,
                prints: m.prints,
                format_id: file.format_in(&state.rules),
            },
            false,
        )
    })?;
    Ok(DeckImport {
        deck,
        matched_by_name: m.matched_by_name,
        unmatched: m.unmatched,
        other_source,
    })
}

/// Largest deck file read.
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Export a deck to a file (`.cfdeck`, JSON).
pub fn export_to(project: &Project, id: &str, dest: &Path) -> CoreResult<()> {
    write_file(&export(project, id)?, dest)
}

/// Write a deck file (`.cfdeck`, JSON).
pub fn write_file(file: &DeckFile, dest: &Path) -> CoreResult<()> {
    let bytes = serde_json::to_vec_pretty(file).map_err(|e| CoreError::Other(e.to_string()))?;
    atomic_write(dest, &bytes)
}

/// Read a deck file without importing it.
pub fn read_file(path: &Path) -> CoreResult<DeckFile> {
    let meta = std::fs::metadata(path).at(path)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(CoreError::Validation(
            "deck file is larger than 2 MB".into(),
        ));
    }
    let bytes = std::fs::read(path).at(path)?;
    serde_json::from_slice(&bytes)
        .map_err(|_| CoreError::Validation("this is not a Homebrew deck file".into()))
}
