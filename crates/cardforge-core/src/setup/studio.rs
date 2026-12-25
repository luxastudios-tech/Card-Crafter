//! Tools for the creator that never reach players: private card notes,
//! small named documents (saved searches), where a card is used, and find
//! and replace over card text.

use super::back::{BackMode, CardBack, CARD_BACK_KEY};
use super::cards::{self, CardInput};
use super::model::*;
use super::refs::State;
use super::versions::{self, CARD_VERSIONS_KEY};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

// -------------------------------------------------------------- card notes

const MAX_NOTE: usize = 10_000;
const MAX_TODOS: usize = 200;
const MAX_TODO: usize = 300;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Todo {
    pub text: String,
    pub done: bool,
}

/// What the creator wrote about a card for themselves.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardNotes {
    pub text: String,
    pub todos: Vec<Todo>,
    /// The card's column on the status board; none: not on it yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Anything a newer version keeps here; carried along untouched.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl CardNotes {
    pub fn open_todos(&self) -> usize {
        self.todos.iter().filter(|t| !t.done).count()
    }
    /// Whether something is written down (a status alone is not a note).
    pub fn written(&self) -> bool {
        !self.text.is_empty() || !self.todos.is_empty()
    }
    fn is_empty(&self) -> bool {
        !self.written() && self.status.is_none()
    }
}

/// Every card's notes, by card id (cards without any are left out).
pub(crate) fn all_notes(conn: &Connection) -> CoreResult<HashMap<String, CardNotes>> {
    let mut stmt = conn.prepare("SELECT id, studio FROM cards WHERE studio IS NOT NULL")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, s)| {
            let n: CardNotes = serde_json::from_str(&s).ok()?;
            (!n.is_empty()).then_some((id, n))
        })
        .collect())
}

pub fn notes(db: &Database) -> CoreResult<HashMap<String, CardNotes>> {
    all_notes(&db.conn())
}

/// Replace a card's notes. Notes are not part of the card: saving them does
/// not change when the card was last edited, or make a demo card the
/// creator's own.
pub fn save_notes(project: &Project, card_id: &str, notes: CardNotes) -> CoreResult<CardNotes> {
    let mut n = notes;
    n.text = n.text.trim_end().to_string();
    n.todos
        .iter_mut()
        .for_each(|t| t.text = t.text.trim().into());
    n.todos.retain(|t| !t.text.is_empty());
    if n.text.chars().count() > MAX_NOTE {
        return Err(CoreError::Validation(format!(
            "a card's notes can be at most {MAX_NOTE} characters"
        )));
    }
    if n.todos.len() > MAX_TODOS || n.todos.iter().any(|t| t.text.chars().count() > MAX_TODO) {
        return Err(CoreError::Validation(format!(
            "a card can have at most {MAX_TODOS} to-dos of up to {MAX_TODO} characters"
        )));
    }
    project.db().with_transaction(|tx| {
        let old: Option<String> = tx
            .query_row("SELECT studio FROM cards WHERE id = ?1", [card_id], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("card {card_id}")))?;
        let old: CardNotes = old
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        n.other = old.other;
        // The board moves cards, not their notes.
        n.status = old.status;
        write_notes(tx, card_id, &n)
    })?;
    Ok(n)
}

fn write_notes(conn: &Connection, card_id: &str, n: &CardNotes) -> CoreResult<()> {
    let data = (!n.is_empty() || !n.other.is_empty())
        .then(|| serde_json::to_string(n).unwrap_or_default());
    conn.execute(
        "UPDATE cards SET studio = ?2 WHERE id = ?1",
        params![card_id, data],
    )?;
    Ok(())
}

// ------------------------------------------------------------ status board

const BOARD_KEY: &str = "card_board";
const MAX_COLUMNS: usize = 20;
const MAX_COLUMN_NAME: usize = 40;

/// A column of the status board: a step cards go through while they are made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardColumn {
    pub id: String,
    pub name: String,
}

/// The board's columns; the usual steps until the creator changes them.
pub fn board(db: &Database) -> CoreResult<Vec<BoardColumn>> {
    Ok(document(db, BOARD_KEY)?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_else(|| {
            [
                ("idea", "Idea"),
                ("needs_art", "Needs art"),
                ("testing", "Testing"),
                ("done", "Done"),
            ]
            .map(|(id, name)| BoardColumn {
                id: id.into(),
                name: name.into(),
            })
            .to_vec()
        }))
}

/// Replace the board's columns. Cards of a removed column have no status.
pub fn save_board(project: &Project, columns: &[BoardColumn]) -> CoreResult<Vec<BoardColumn>> {
    let bad = |m: String| Err(CoreError::Validation(m));
    let columns: Vec<BoardColumn> = columns
        .iter()
        .map(|c| BoardColumn {
            id: c.id.clone(),
            name: c.name.trim().to_string(),
        })
        .collect();
    if columns.is_empty() || columns.len() > MAX_COLUMNS {
        return bad(format!("a board has 1 to {MAX_COLUMNS} columns"));
    }
    let (mut ids, mut names) = (HashSet::new(), HashSet::new());
    for c in &columns {
        if c.id.is_empty() || !ids.insert(c.id.as_str()) {
            return bad("two columns can not be the same one".into());
        }
        if c.name.is_empty() || c.name.chars().count() > MAX_COLUMN_NAME {
            return bad(format!(
                "every column needs a name of at most {MAX_COLUMN_NAME} characters"
            ));
        }
        if !names.insert(c.name.to_lowercase()) {
            return bad(format!("two columns are called \"{}\"", c.name));
        }
    }
    project.db().with_transaction(|tx| {
        for (id, mut n) in all_notes(tx)? {
            if n.status.as_deref().is_some_and(|s| !ids.contains(s)) {
                n.status = None;
                write_notes(tx, &id, &n)?;
            }
        }
        write_document(tx, BOARD_KEY, &serde_json::json!(columns))
    })?;
    Ok(columns)
}

/// Move cards to a column of the board, or off it (`None`). Like notes, this
/// is not a change to the cards themselves.
pub fn set_status(project: &Project, ids: &[String], column: Option<&str>) -> CoreResult<()> {
    if let Some(c) = column {
        if !board(project.db())?.iter().any(|x| x.id == c) {
            return Err(CoreError::NotFound("that column of the board".into()));
        }
    }
    project.db().with_transaction(|tx| {
        let mut notes = all_notes(tx)?;
        for id in ids {
            let mut n = notes.remove(id).unwrap_or_default();
            if n.status.as_deref() != column {
                n.status = column.map(str::to_string);
                write_notes(tx, id, &n)?;
            }
        }
        Ok(())
    })
}

// --------------------------------------------------------------- documents

const MAX_DOCUMENT: usize = 1024 * 1024;

/// A document of the creator's own tools, or `None` when it was never saved.
pub fn document(db: &Database, key: &str) -> CoreResult<Option<Value>> {
    read_document(&db.conn(), key)
}

pub(crate) fn read_document(conn: &Connection, key: &str) -> CoreResult<Option<Value>> {
    Ok(conn
        .query_row(
            "SELECT data FROM studio_documents WHERE key = ?1",
            [key],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|s| serde_json::from_str(&s).ok()))
}

pub fn save_document(project: &Project, key: &str, data: &Value) -> CoreResult<()> {
    project
        .db()
        .with_transaction(|tx| write_document(tx, key, data))
}

pub(crate) fn write_document(conn: &Connection, key: &str, data: &Value) -> CoreResult<()> {
    if !super::is_slug(key) {
        return Err(CoreError::Validation(format!(
            "\"{key}\" is not a document name"
        )));
    }
    let text = data.to_string();
    if text.len() > MAX_DOCUMENT {
        return Err(CoreError::Validation("this is too large to save".into()));
    }
    conn.execute(
        "INSERT INTO studio_documents(key, data, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
        params![key, text, now_iso()],
    )?;
    Ok(())
}

// --------------------------------------------------------------- where used

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsePlace {
    /// "deck", "card", "setup", "pack" or "rules".
    pub kind: &'static str,
    /// Id of the deck, card, setup item or pack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    /// How it is used, for people ("3 copies", "leader", "keyword").
    pub detail: String,
}

/// Everywhere a card is used: decks, packs, and anything that names it (an
/// ability that creates it, a leader's starting cards, a keyword, the game's
/// menus). Card ids are UUIDs, so a stored value holding one names the card.
pub fn where_used(project: &Project, card_id: &str) -> CoreResult<Vec<UsePlace>> {
    let mut out = vec![];
    let decks = crate::decks::list(project.db())?;
    let conn = project.db().conn();
    let state = State::load(&conn)?;
    if !state.cards.iter().any(|c| c.id == card_id) {
        return Err(CoreError::NotFound(format!("card {card_id}")));
    }
    let rules = super::load_rules_row(&conn)?.unwrap_or_default();
    for d in &decks {
        let copies: u32 = d
            .cards
            .iter()
            .filter(|e| e.card_id == card_id)
            .map(|e| e.count)
            .sum();
        let leader = d.leader_id.as_deref() == Some(card_id);
        if copies == 0 && !leader {
            continue;
        }
        let mut detail = vec![];
        if leader {
            detail.push("leader".to_string());
        }
        if copies > 0 {
            detail.push(format!(
                "{copies} {}",
                if copies == 1 { "copy" } else { "copies" }
            ));
        }
        out.push(UsePlace {
            kind: "deck",
            id: Some(d.id.clone()),
            name: d.name.clone(),
            detail: detail.join(", "),
        });
    }
    for pack in &rules.packs.packs {
        if crate::packs::pool_ids(&state, pack)
            .iter()
            .any(|id| id == card_id)
        {
            out.push(UsePlace {
                kind: "pack",
                id: Some(pack.id.clone()),
                name: pack.name.clone(),
                detail: if pack.set_id.is_some() {
                    "in the pack's set".into()
                } else if pack.filter.is_some() {
                    "fits the pack's filter".into()
                } else {
                    "in the pack's cards".into()
                },
            });
        }
    }
    for c in state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none() && c.id != card_id)
    {
        if Value::Object(c.values.clone())
            .to_string()
            .contains(card_id)
        {
            out.push(UsePlace {
                kind: "card",
                id: Some(c.id.clone()),
                name: c.name.clone(),
                detail: "names this card".into(),
            });
        }
    }
    for kind in SetupKind::ALL {
        for item in super::list_items(&conn, kind)? {
            if item.data.to_string().contains(card_id) {
                out.push(UsePlace {
                    kind: "setup",
                    id: Some(item.id.clone()),
                    name: item.name.clone(),
                    detail: kind.label().into(),
                });
            }
        }
    }
    if rules.packs.locked_cards.iter().any(|c| c == card_id) {
        out.push(UsePlace {
            kind: "rules",
            id: None,
            name: "Card packs".into(),
            detail: "has to be pulled from a pack".into(),
        });
    }
    let mut rest = rules;
    rest.packs = PackRules::default();
    if serde_json::to_string(&rest.front_end)
        .unwrap_or_default()
        .contains(card_id)
    {
        out.push(UsePlace {
            kind: "rules",
            id: None,
            name: "Front end".into(),
            detail: "shown in the game's menus".into(),
        });
    }
    rest.front_end = Default::default();
    if serde_json::to_string(&rest)
        .unwrap_or_default()
        .contains(card_id)
    {
        out.push(UsePlace {
            kind: "rules",
            id: None,
            name: "Game rules".into(),
            detail: "named in the rules".into(),
        });
    }
    Ok(out)
}

// -------------------------------------------------------- find and replace

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindReplace {
    pub find: String,
    #[serde(default)]
    pub replace: String,
    #[serde(default)]
    pub match_case: bool,
    #[serde(default)]
    pub whole_words: bool,
    /// Look in card names too, not only in card text.
    #[serde(default)]
    pub names: bool,
    /// Only these cards; empty means every card.
    #[serde(default)]
    pub ids: Vec<String>,
}

/// One text that changes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextChange {
    pub card_id: String,
    pub card_name: String,
    /// Which text of the card: "name", "field:<key>", "back:name" or
    /// "back:field:<key>".
    pub place: String,
    pub label: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRef {
    pub card_id: String,
    pub place: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindReplaceReport {
    pub changes: Vec<TextChange>,
    /// Cards saved (or that would be saved, in a preview).
    pub cards: usize,
    /// "Card name: reason" for cards the change would make invalid.
    pub problems: Vec<String>,
}

fn same_letter(a: char, b: char, match_case: bool) -> bool {
    a == b || (!match_case && a.to_lowercase().eq(b.to_lowercase()))
}

/// `text` with every match replaced, or `None` when nothing matches.
pub fn replace_text(text: &str, q: &FindReplace) -> Option<String> {
    let find: Vec<char> = q.find.chars().collect();
    if find.is_empty() {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let mut out = String::with_capacity(text.len());
    let mut hit = false;
    let mut i = 0;
    while i < chars.len() {
        let end = i + find.len();
        let found = end <= chars.len()
            && chars[i..end]
                .iter()
                .zip(&find)
                .all(|(a, b)| same_letter(*a, *b, q.match_case))
            && (!q.whole_words
                || (!(word(find.first()) && i > 0 && word(chars.get(i - 1)))
                    && !(word(find.last()) && word(chars.get(end)))));
        if found {
            out.push_str(&q.replace);
            hit = true;
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    (hit && out != text).then_some(out)
}

fn text_fields(ty: &CardTypeData) -> impl Iterator<Item = &FieldDef> {
    ty.fields
        .iter()
        .filter(|f| matches!(f.kind, FieldKind::Text | FieldKind::LongText))
}

fn changes_of(state: &State, card: &Card, q: &FindReplace) -> Vec<TextChange> {
    let mut out = vec![];
    let mut add = |place: String, label: String, before: &str| {
        if let Some(after) = replace_text(before, q) {
            out.push(TextChange {
                card_id: card.id.clone(),
                card_name: card.name.clone(),
                place,
                label,
                before: before.to_string(),
                after,
            });
        }
    };
    if q.names {
        add("name".into(), "Name".into(), &card.name);
    }
    let Some(ty) = state.card_type(&card.card_type_id) else {
        return out;
    };
    for f in text_fields(ty) {
        if let Some(t) = card.values.get(&f.id).and_then(|v| v.as_str()) {
            add(format!("field:{}", f.id), f.label.clone(), t);
        }
    }
    let back = card
        .values
        .get(CARD_BACK_KEY)
        .and_then(|v| serde_json::from_value::<CardBack>(v.clone()).ok());
    if let Some(b) = back {
        if q.names {
            add("back:name".into(), "Name (back)".into(), &b.name);
        }
        let back_ty = match (b.mode, &b.card_type_id) {
            (BackMode::Face, Some(t)) => state.card_type(t).unwrap_or(ty),
            _ => ty,
        };
        for f in text_fields(back_ty) {
            if let Some(t) = b.values.get(&f.id).and_then(|v| v.as_str()) {
                add(
                    format!("back:field:{}", f.id),
                    format!("{} (back)", f.label),
                    t,
                );
            }
        }
    }
    for v in versions::of_values(&card.values) {
        for f in text_fields(ty).filter(|f| versions::may_differ(f)) {
            if let Some(t) = v.values.get(&f.id).and_then(|x| x.as_str()) {
                add(
                    format!("version:{}:{}", v.id, f.id),
                    format!("{} ({})", f.label, v.name),
                    t,
                );
            }
        }
    }
    out
}

fn put(card: &mut Card, change: &TextChange) {
    let text = Value::String(change.after.clone());
    match change.place.as_str() {
        "name" => card.name = change.after.clone(),
        "back:name" => {
            if let Some(b) = card.values.get_mut(CARD_BACK_KEY) {
                b["name"] = text;
            }
        }
        p => {
            if let Some(f) = p.strip_prefix("back:field:") {
                if let Some(b) = card.values.get_mut(CARD_BACK_KEY) {
                    b["values"][f] = text;
                }
            } else if let Some((id, f)) = p.strip_prefix("version:").and_then(|r| r.split_once(':'))
            {
                let all = card.values.get_mut(CARD_VERSIONS_KEY);
                for v in all.and_then(|v| v.as_array_mut()).into_iter().flatten() {
                    if v["id"] == id {
                        v["values"][f] = text.clone();
                    }
                }
            } else if let Some(f) = p.strip_prefix("field:") {
                card.values.insert(f.into(), text);
            }
        }
    }
}

/// Find text across the cards and replace it. A preview runs the same saves
/// and takes them back, so what it reports is what will happen. `only` keeps
/// to the listed changes. A card the change would make invalid (a name that
/// gets too long) is left alone and reported.
pub fn find_replace(
    project: &Project,
    q: &FindReplace,
    only: Option<&[ChangeRef]>,
    commit: bool,
) -> CoreResult<FindReplaceReport> {
    if q.find.is_empty() {
        return Err(CoreError::Validation("enter the text to find".into()));
    }
    let only: Option<HashSet<ChangeRef>> = only.map(|o| o.iter().cloned().collect());
    let ids: HashSet<&str> = q.ids.iter().map(String::as_str).collect();
    let mut report = FindReplaceReport::default();
    project.db().with_transaction(|tx| {
        let state = State::load(tx)?;
        tx.execute_batch("SAVEPOINT find_replace")?;
        for card in state
            .cards
            .iter()
            .filter(|c| c.deleted_at.is_none())
            .filter(|c| ids.is_empty() || ids.contains(c.id.as_str()))
        {
            let mut changes = changes_of(&state, card, q);
            if let Some(only) = &only {
                changes.retain(|c| {
                    only.contains(&ChangeRef {
                        card_id: c.card_id.clone(),
                        place: c.place.clone(),
                    })
                });
            }
            if changes.is_empty() {
                continue;
            }
            let mut next = card.clone();
            changes.iter().for_each(|c| put(&mut next, c));
            let input =
                CardInput::values_only(Some(next.id), next.card_type_id, next.name, next.values);
            tx.execute_batch("SAVEPOINT one_card")?;
            match cards::save_with_state(tx, &state, input, false) {
                Ok(_) => {
                    report.cards += 1;
                    report.changes.extend(changes);
                }
                Err(e) => {
                    tx.execute_batch("ROLLBACK TO one_card")?;
                    report.problems.push(format!(
                        "{}: {}",
                        card.name,
                        e.to_string().trim_start_matches("validation failed: ")
                    ));
                }
            }
            tx.execute_batch("RELEASE one_card")?;
        }
        if !commit {
            tx.execute_batch("ROLLBACK TO find_replace")?;
        }
        tx.execute_batch("RELEASE find_replace")?;
        if commit && report.cards > 0 {
            Database::audit(
                tx,
                "card.find_replace",
                "cards",
                &serde_json::json!({ "find": q.find, "replace": q.replace, "cards": report.cards }),
            )?;
        }
        Ok(())
    })?;
    Ok(report)
}
