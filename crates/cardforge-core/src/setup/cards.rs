//! Card storage and card management: create, edit (including safe type
//! changes), duplicate, bulk edit, trash and restore, and the library query
//! (full-text search, filters, sorting, paging).

use super::auto_text::CARD_AUTO_TEXT_KEY;
use super::back::{BackMode, CARD_BACK_KEY};
use super::leader::CARD_LEADER_KEY;
use super::living::CARD_LIVING_KEY;
use super::model::*;
use super::refs::{self, State};
use super::validate;
use super::versions::CARD_VERSIONS_KEY;
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

const COLUMNS: &str = "id, card_type_id, name, is_demo, data, parked, deleted_at, created_at, updated_at, template_id, template_version, layout";
const MAX_LAYOUT_OVERRIDES: usize = 300;
const MAX_PARKED: usize = 200;

fn row_to_card(r: &rusqlite::Row<'_>) -> rusqlite::Result<Card> {
    let data: String = r.get(4)?;
    let parked: String = r.get(5)?;
    Ok(Card {
        id: r.get(0)?,
        card_type_id: r.get(1)?,
        name: r.get(2)?,
        is_demo: r.get::<_, i64>(3)? != 0,
        values: serde_json::from_str(&data).unwrap_or_default(),
        parked: serde_json::from_str(&parked).unwrap_or_default(),
        deleted_at: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        template_id: r.get(9)?,
        template_version: r.get::<_, Option<i64>>(10)?.map(|v| v.max(1) as u32),
        layout: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
    })
}

/// Every card, including the trash.
pub(crate) fn load_all(conn: &Connection) -> CoreResult<Vec<Card>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards ORDER BY name COLLATE NOCASE"
    ))?;
    let rows = stmt
        .query_map([], row_to_card)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get(db: &Database, id: &str) -> CoreResult<Card> {
    get_tx(&db.conn(), id)?.ok_or_else(|| CoreError::NotFound(format!("card {id}")))
}

pub(crate) fn get_tx(conn: &Connection, id: &str) -> CoreResult<Option<Card>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM cards WHERE id = ?1"),
            [id],
            row_to_card,
        )
        .optional()?)
}

// --------------------------------------------------------------------- query

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FilterOp {
    #[default]
    Equals,
    Contains,
    AtLeast,
    AtMost,
    IsEmpty,
    NotEmpty,
}

/// A condition on one field key, across every card type that has it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldFilter {
    pub field: String,
    #[serde(default)]
    pub op: FilterOp,
    #[serde(default)]
    pub value: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SortSpec {
    /// "name" (default), "type", "created", "updated" or "field:<key>".
    pub by: String,
    pub descending: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardQuery {
    /// Words matched (as prefixes) against names and text fields.
    pub search: Option<String>,
    /// Kept for older callers; same as a one-entry `card_type_ids`.
    pub card_type_id: Option<String>,
    pub card_type_ids: Vec<String>,
    /// Cards with any of these elements / rarities / keywords.
    pub element_ids: Vec<String>,
    pub rarity_ids: Vec<String>,
    /// Cards in any of these sets.
    pub set_ids: Vec<String>,
    pub keyword_ids: Vec<String>,
    pub field_filters: Vec<FieldFilter>,
    /// Restrict to these ids (e.g. the current selection).
    pub ids: Vec<String>,
    pub sort: SortSpec,
    /// List the trash instead of the library.
    pub trashed: bool,
    /// Only cards the generator tagged for a hand-made ability that have
    /// not had one added yet.
    pub needs_ability: bool,
    /// Only cards of this generated batch.
    pub generated_batch: Option<String>,
    /// Only cards with a private note or a to-do.
    pub has_notes: bool,
    /// Only cards with a to-do that is not done.
    pub open_todos: bool,
    /// Only cards in this column of the status board; empty: cards in none.
    pub status: Option<String>,
    pub offset: usize,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardPage {
    pub cards: Vec<Card>,
    /// Matching cards before paging.
    pub total: usize,
}

/// FTS5 expression from user input: each word becomes a quoted prefix term.
fn fts_expression(search: &str) -> Option<String> {
    let terms: Vec<String> = search
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(16)
        .map(|t| format!("\"{t}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

fn strings(v: &Value) -> Vec<&str> {
    match v {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect(),
        _ => vec![],
    }
}

fn is_empty_value(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => o.is_empty(),
        _ => false,
    }
}

/// Text used to compare and sort a field value (references by name).
fn display(field: &FieldDef, v: &Value, s: &State) -> String {
    let name = |k: SetupKind, id: &str| s.name_of(k, id).unwrap_or("").to_string();
    match field.kind {
        FieldKind::Element => strings(v)
            .iter()
            .map(|id| name(SetupKind::Element, id))
            .collect::<Vec<_>>()
            .join(", "),
        FieldKind::Keywords => keyword_entries(v)
            .iter()
            .map(|(id, vals)| {
                let mut t = name(SetupKind::Keyword, id);
                for x in vals.values() {
                    t.push(' ');
                    t.push_str(
                        &x.as_str()
                            .map(String::from)
                            .unwrap_or_else(|| x.to_string()),
                    );
                }
                t
            })
            .collect::<Vec<_>>()
            .join(", "),
        FieldKind::Requirements => strings(v)
            .iter()
            .map(|id| name(SetupKind::Requirement, id))
            .collect::<Vec<_>>()
            .join(", "),
        FieldKind::Rarity => strings(v)
            .iter()
            .map(|id| name(SetupKind::Rarity, id))
            .collect::<Vec<_>>()
            .join(", "),
        FieldKind::CardSet => strings(v)
            .iter()
            .map(|id| name(SetupKind::CardSet, id))
            .collect::<Vec<_>>()
            .join(", "),
        FieldKind::Cost => v
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, n)| {
                        format!(
                            "{} {}",
                            super::card_io::amount_text(n),
                            name(SetupKind::Resource, k)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        FieldKind::ElementCost => v
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, n)| {
                        format!(
                            "{} {}",
                            super::card_io::amount_text(n),
                            element_cost_name(s, k)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default(),
        _ => match v {
            Value::String(x) => x.clone(),
            Value::Array(a) => a
                .iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            Value::Bool(b) => {
                if *b {
                    "yes".into()
                } else {
                    "no".into()
                }
            }
            other => other.to_string(),
        },
    }
}

/// Numeric view of a value for comparisons: numbers, or a cost's total.
fn numeric(field: &FieldDef, v: &Value) -> Option<f64> {
    match field.kind {
        FieldKind::Number => v.as_f64(),
        FieldKind::Cost | FieldKind::ElementCost => v
            .as_object()
            .map(|o| o.values().filter_map(|n| n.as_f64()).sum()),
        _ => None,
    }
}

fn matches_filter(card: &Card, ty: &CardTypeData, f: &FieldFilter, s: &State) -> bool {
    let Some(field) = ty.fields.iter().find(|d| d.id == f.field) else {
        return false; // the card's type has no such field
    };
    let v = card.values.get(&f.field);
    match f.op {
        FilterOp::IsEmpty => is_empty_value(v),
        FilterOp::NotEmpty => !is_empty_value(v),
        _ if is_empty_value(v) => false,
        op => {
            let v = v.unwrap();
            let want = f.value.clone().unwrap_or(Value::Null);
            match op {
                FilterOp::AtLeast | FilterOp::AtMost => match (numeric(field, v), want.as_f64()) {
                    (Some(a), Some(b)) => {
                        if op == FilterOp::AtLeast {
                            a >= b
                        } else {
                            a <= b
                        }
                    }
                    _ => false,
                },
                FilterOp::Contains => {
                    let needle = want
                        .as_str()
                        .map(str::to_lowercase)
                        .unwrap_or_else(|| want.to_string().to_lowercase());
                    strings(v).contains(&needle.as_str())
                        || display(field, v, s).to_lowercase().contains(&needle)
                }
                _ => {
                    // Equals: same JSON value, same referenced id, or same display text.
                    v == &want
                        || want.as_str().is_some_and(|w| {
                            let shown = display(field, v, s);
                            strings(v).contains(&w)
                                || shown.eq_ignore_ascii_case(w)
                                || shown.split(", ").any(|p| p.eq_ignore_ascii_case(w))
                        })
                        || (numeric(field, v).is_some() && numeric(field, v) == want.as_f64())
                }
            }
        }
    }
}

/// Name of an element-cost key ("any" is the generic amount).
pub(crate) fn element_cost_name(s: &State, key: &str) -> String {
    if key == ANY_ELEMENT {
        "Any".into()
    } else {
        s.name_of(SetupKind::Element, key).unwrap_or("").to_string()
    }
}

/// Keywords written as `{Name}` in a card's text fields (case-insensitive),
/// in order of first appearance. They count as the card's keywords.
pub fn text_keywords(state: &State, card: &Card, ty: &CardTypeData) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in ty
        .fields
        .iter()
        .filter(|f| matches!(f.kind, FieldKind::Text | FieldKind::LongText))
    {
        let Some(text) = card.values.get(&f.id).and_then(|v| v.as_str()) else {
            continue;
        };
        for token in braced_tokens(text) {
            // `{Name}` or `{Name values}`, such as `{Cheaper 2}`.
            if let Some((i, _)) = crate::engine::match_keyword_token(
                token,
                state.keywords.iter().map(|(k, _)| k.name.as_str()),
            ) {
                let id = &state.keywords[i].0.id;
                if !out.contains(id) {
                    out.push(id.clone());
                }
            }
        }
    }
    out
}

/// Keyword ids listed in a card's keyword fields (entries may carry values).
pub fn keyword_ids(card: &Card, ty: &CardTypeData) -> Vec<String> {
    ty.fields
        .iter()
        .filter(|f| f.kind == FieldKind::Keywords)
        .filter_map(|f| card.values.get(&f.id))
        .flat_map(|v| keyword_entries(v).into_iter().map(|(id, _)| id))
        .collect()
}

/// Every `{...}` token in a text (without braces). Tokens are at most 60
/// characters and do not span lines or nest.
pub fn braced_tokens(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find(['}', '{', '\n']) {
            Some(end) if after[end..].starts_with('}') => {
                let token = &after[..end];
                if !token.trim().is_empty() && token.chars().count() <= 60 {
                    out.push(token);
                }
                rest = &after[end + 1..];
            }
            Some(end) => rest = &after[end..],
            None => break,
        }
    }
    out
}

/// Ids referenced by fields of `kind` on a card.
pub(crate) fn refs_of_kind<'a>(card: &'a Card, ty: &CardTypeData, kind: FieldKind) -> Vec<&'a str> {
    ty.fields
        .iter()
        .filter(|f| f.kind == kind)
        .flat_map(|f| card.values.get(&f.id).map(strings).unwrap_or_default())
        .collect()
}

pub fn query(db: &Database, q: &CardQuery) -> CoreResult<CardPage> {
    let conn = db.conn();
    let state = State::load_setup(&conn)?;
    let fts = q.search.as_deref().and_then(fts_expression);
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards
         WHERE (deleted_at IS NOT NULL) = ?1
           AND (?2 IS NULL OR id IN (SELECT card_id FROM cards_fts WHERE cards_fts MATCH ?2))"
    ))?;
    let all = stmt
        .query_map(params![q.trashed, fts], row_to_card)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut types: Vec<&String> = q.card_type_ids.iter().collect();
    if let Some(t) = &q.card_type_id {
        types.push(t);
    }
    let ids: HashSet<&str> = q.ids.iter().map(String::as_str).collect();
    let empty = CardTypeData::default();
    let type_of = |c: &Card| state.card_type(&c.card_type_id).unwrap_or(&empty);
    let any_of = |have: Vec<&str>, want: &Vec<String>| {
        want.is_empty() || have.iter().any(|h| want.iter().any(|w| w == h))
    };

    let mut cards: Vec<Card> = all
        .into_iter()
        .filter(|c| ids.is_empty() || ids.contains(c.id.as_str()))
        .filter(|c| types.is_empty() || types.iter().any(|t| **t == c.card_type_id))
        .filter(|c| {
            any_of(
                refs_of_kind(c, type_of(c), FieldKind::Element),
                &q.element_ids,
            )
        })
        .filter(|c| {
            any_of(
                refs_of_kind(c, type_of(c), FieldKind::Rarity),
                &q.rarity_ids,
            )
        })
        .filter(|c| any_of(refs_of_kind(c, type_of(c), FieldKind::CardSet), &q.set_ids))
        .filter(|c| {
            q.keyword_ids.is_empty() || {
                let mut have: Vec<String> = keyword_ids(c, type_of(c));
                have.extend(text_keywords(&state, c, type_of(c)));
                have.iter().any(|h| q.keyword_ids.contains(h))
            }
        })
        .filter(|c| {
            q.field_filters
                .iter()
                .all(|f| matches_filter(c, type_of(c), f, &state))
        })
        .collect();
    if q.needs_ability || q.generated_batch.is_some() {
        let notes = super::generator::all_notes(&conn)?;
        cards.retain(|c| {
            let Some(n) = notes.get(&c.id) else {
                return false;
            };
            (!q.needs_ability
                || super::generator::still_needs_ability(c, state.card_type(&c.card_type_id), n))
                && q.generated_batch.as_ref().is_none_or(|b| &n.batch_id == b)
        });
    }
    if q.has_notes || q.open_todos || q.status.is_some() {
        let notes = super::studio::all_notes(&conn)?;
        cards.retain(|c| {
            let n = notes.get(&c.id);
            (!q.has_notes || n.is_some_and(|n| n.written()))
                && (!q.open_todos || n.is_some_and(|n| n.open_todos() > 0))
                && q.status
                    .as_ref()
                    .is_none_or(|s| s.as_str() == n.and_then(|n| n.status.as_deref()).unwrap_or(""))
        });
    }

    sort_cards(&mut cards, &q.sort, &state);
    let total = cards.len();
    let page: Vec<Card> = cards
        .into_iter()
        .skip(q.offset)
        .take(q.limit.unwrap_or(usize::MAX))
        .collect();
    Ok(CardPage { cards: page, total })
}

fn sort_cards(cards: &mut [Card], sort: &SortSpec, s: &State) {
    let by_name = |a: &Card, b: &Card| a.name.to_lowercase().cmp(&b.name.to_lowercase());
    let empty = CardTypeData::default();
    match sort.by.as_str() {
        "type" => cards.sort_by(|a, b| {
            let (ta, tb) = (
                s.name_of(SetupKind::CardType, &a.card_type_id),
                s.name_of(SetupKind::CardType, &b.card_type_id),
            );
            ta.cmp(&tb).then_with(|| by_name(a, b))
        }),
        "created" => {
            cards.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| by_name(a, b)))
        }
        "updated" => {
            cards.sort_by(|a, b| a.updated_at.cmp(&b.updated_at).then_with(|| by_name(a, b)))
        }
        key if key.starts_with("field:") => {
            let key = &key[6..];
            // Precompute keys: (has value, number, text).
            let keyed: HashMap<String, (bool, Option<f64>, String)> = cards
                .iter()
                .map(|c| {
                    let ty = s.card_type(&c.card_type_id).unwrap_or(&empty);
                    let k = match (ty.fields.iter().find(|f| f.id == key), c.values.get(key)) {
                        (Some(f), Some(v)) if !is_empty_value(Some(v)) => {
                            (true, numeric(f, v), display(f, v, s).to_lowercase())
                        }
                        _ => (false, None, String::new()),
                    };
                    (c.id.clone(), k)
                })
                .collect();
            cards.sort_by(|a, b| {
                let (ka, kb) = (&keyed[&a.id], &keyed[&b.id]);
                // Cards without the value always go last, whatever the direction.
                match (ka.0, kb.0) {
                    (true, false) => {
                        return if sort.descending {
                            Ordering::Greater
                        } else {
                            Ordering::Less
                        }
                    }
                    (false, true) => {
                        return if sort.descending {
                            Ordering::Less
                        } else {
                            Ordering::Greater
                        }
                    }
                    _ => {}
                }
                let primary = match (ka.1, kb.1) {
                    (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                    _ => ka.2.cmp(&kb.2),
                };
                primary.then_with(|| by_name(a, b))
            });
        }
        _ => cards.sort_by(by_name),
    }
    if sort.descending {
        cards.reverse();
    }
}

/// Every matching card (no paging), for export.
pub fn list(db: &Database, q: &CardQuery) -> CoreResult<Vec<Card>> {
    let mut q = q.clone();
    q.offset = 0;
    q.limit = None;
    Ok(query(db, &q)?.cards)
}

// ---------------------------------------------------------------------- save

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInput {
    pub id: Option<String>,
    pub card_type_id: String,
    pub name: String,
    #[serde(default)]
    pub values: Map<String, Value>,
    /// The card's parked values after the user's choices. Only entries can be
    /// removed (discarded or restored into a field); `None` keeps them as they are.
    #[serde(default)]
    pub parked: Option<Map<String, Value>>,
    /// Template choice: absent keeps the current one, `null` uses the card
    /// type's default, an id picks that template.
    #[serde(default, deserialize_with = "some_value")]
    pub template_id: Option<Option<String>>,
    /// Per-card layout adjustments; `None` keeps them as they are.
    #[serde(default)]
    pub layout: Option<Map<String, Value>>,
}

impl CardInput {
    /// Input that changes only name, type and values.
    pub fn values_only(
        id: Option<String>,
        card_type_id: String,
        name: String,
        values: Map<String, Value>,
    ) -> Self {
        Self {
            id,
            card_type_id,
            name,
            values,
            parked: None,
            template_id: None,
            layout: None,
        }
    }
}

fn some_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

pub fn save(project: &Project, input: CardInput) -> CoreResult<Card> {
    project
        .db()
        .with_transaction(|tx| save_tx(tx, input, false))
}

/// Check `values` against a card type. Returns the cleaned values (defaults
/// applied when `apply_defaults`) or the list of problems.
pub fn check_values(
    state: &State,
    ty: &CardTypeData,
    input: &Map<String, Value>,
    apply_defaults: bool,
) -> Result<Map<String, Value>, Vec<String>> {
    check_values_opts(state, ty, input, apply_defaults, true)
}

/// Reserved value key: `true` keeps this card out of decks and the
/// collection, for cards that only come up during a match.
pub const CARD_KEPT_OUT_KEY: &str = "$keptOut";

/// Whether players may neither put a card in a deck nor collect it: its
/// card type says so, or the card itself.
pub fn kept_out(state: &State, card: &Card) -> bool {
    card.values.get(CARD_KEPT_OUT_KEY) == Some(&Value::Bool(true))
        || state
            .card_type(&card.card_type_id)
            .is_some_and(|t| t.restrictions.kept_out)
}

/// [`check_values`], optionally without requiring required fields (the
/// back side of a "more information" back shows the front's values).
fn check_values_opts(
    state: &State,
    ty: &CardTypeData,
    input: &Map<String, Value>,
    apply_defaults: bool,
    require: bool,
) -> Result<Map<String, Value>, Vec<String>> {
    let mut values = Map::new();
    let mut problems = vec![];
    for key in input.keys() {
        if key != CARD_VISUALS_KEY
            && key != CARD_LEADER_KEY
            && key != CARD_BACK_KEY
            && key != CARD_VERSIONS_KEY
            && key != CARD_AUTO_TEXT_KEY
            && key != CARD_LIVING_KEY
            && key != CARD_KEPT_OUT_KEY
            && !ty.fields.iter().any(|f| &f.id == key)
        {
            problems.push(format!("\"{key}\" is not a field of this card type"));
        }
    }
    if let Some(v) = input.get(CARD_VISUALS_KEY).filter(|v| !v.is_null()) {
        match super::visuals::parse_card_visuals(v) {
            Ok(cv) => {
                for (what, slot) in cv.slots() {
                    if let Some(e) = &slot.effect {
                        let t = refs::Target::Item(SetupKind::VisualEffect, e.clone());
                        if !state.resolves(&t) {
                            problems.push(format!(
                                "visual effect {what}: {}",
                                state.describe_missing(&t)
                            ));
                        }
                    }
                }
                if cv != CardVisuals::default() {
                    values.insert(
                        CARD_VISUALS_KEY.into(),
                        serde_json::to_value(cv).unwrap_or_default(),
                    );
                }
            }
            Err(e) => problems.push(e),
        }
    }
    match input.get(CARD_KEPT_OUT_KEY) {
        None | Some(Value::Null | Value::Bool(false)) => {}
        Some(Value::Bool(true)) => {
            values.insert(CARD_KEPT_OUT_KEY.into(), Value::Bool(true));
        }
        Some(_) => problems.push("\"kept out of decks\" must be true or false".into()),
    }
    if let Some(v) = input.get(CARD_AUTO_TEXT_KEY).filter(|v| !v.is_null()) {
        match super::auto_text::check(ty, v) {
            Ok(Some(a)) => {
                values.insert(CARD_AUTO_TEXT_KEY.into(), a);
            }
            Ok(None) => {}
            Err(e) => problems.push(e),
        }
    }
    if let Some(v) = input.get(CARD_LIVING_KEY).filter(|v| !v.is_null()) {
        match super::living::check(ty, v) {
            Ok(Some(l)) => {
                for layer in l.values().flat_map(|a| &a.layers) {
                    let t = refs::Target::Asset(layer.asset_id.clone());
                    if !state.resolves(&t) {
                        problems.push(format!("living artwork: {}", state.describe_missing(&t)));
                    }
                }
                values.insert(
                    CARD_LIVING_KEY.into(),
                    serde_json::to_value(l).unwrap_or_default(),
                );
            }
            Ok(None) => {}
            Err(e) => problems.push(e),
        }
    }
    if let Some(v) = input.get(CARD_LEADER_KEY).filter(|v| !v.is_null()) {
        match super::leader::parse(v) {
            Ok(Some(ls)) => {
                for (kind, id, what) in ls.setup_refs() {
                    let t = refs::Target::Item(kind, id);
                    if !state.resolves(&t) {
                        problems.push(format!("{what}: {}", state.describe_missing(&t)));
                    }
                }
                values.insert(
                    CARD_LEADER_KEY.into(),
                    serde_json::to_value(ls).unwrap_or_default(),
                );
            }
            Ok(None) => {}
            Err(e) => problems.push(e),
        }
    }
    if let Some(v) = input.get(CARD_BACK_KEY).filter(|v| !v.is_null()) {
        match check_back(state, ty, v) {
            Ok(b) => {
                values.insert(CARD_BACK_KEY.into(), b);
            }
            Err(mut p) => problems.append(&mut p),
        }
    }
    if let Some(v) = input.get(CARD_VERSIONS_KEY).filter(|v| !v.is_null()) {
        match check_versions(state, ty, v) {
            Ok(Some(v)) => {
                values.insert(CARD_VERSIONS_KEY.into(), v);
            }
            Ok(None) => {}
            Err(mut p) => problems.append(&mut p),
        }
    }
    for f in &ty.fields {
        let mut v = input.get(&f.id).cloned().filter(|v| !v.is_null());
        if v.is_none() && apply_defaults {
            v = f.default.clone();
        }
        v = v
            .map(|mut v| {
                if f.kind == FieldKind::Abilities {
                    super::linked::refresh(&state.rules, &mut v);
                }
                normalize_multiple(f, v)
            })
            .filter(|v| !matches!(v, Value::Array(a) if a.is_empty() && f.multiple));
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
            None if f.required && require => problems.push(format!("{} is required", f.label)),
            None => {}
        }
    }
    if problems.is_empty() {
        Ok(values)
    } else {
        Err(problems)
    }
}

/// Pin the back side to the latest published version of its template when
/// the template changes (or the back is new), like the front.
fn pin_back_template(
    tx: &Transaction<'_>,
    state: &State,
    card_type_id: &str,
    existing: Option<&Card>,
    values: &mut Map<String, Value>,
) -> CoreResult<()> {
    let Some(mut b) = values
        .get(CARD_BACK_KEY)
        .and_then(|v| serde_json::from_value::<super::back::CardBack>(v.clone()).ok())
    else {
        return Ok(());
    };
    let lookup = |id: &str| state.card_type(id).cloned();
    let effective = super::back::effective_template(&b, card_type_id, lookup);
    let before = existing.and_then(|c| {
        let ob = c
            .values
            .get(CARD_BACK_KEY)
            .and_then(|v| serde_json::from_value::<super::back::CardBack>(v.clone()).ok())?;
        super::back::effective_template(&ob, &c.card_type_id, lookup)
            .map(|t| (t, ob.template_version))
    });
    b.template_version = match (&effective, before) {
        (None, _) => None,
        (Some(t), Some((bt, _))) if &bt == t && b.template_version.is_some() => b.template_version,
        (Some(t), Some((bt, Some(v)))) if &bt == t => Some(v),
        (Some(t), _) => super::templates::latest_version(tx, t)?,
    };
    values.insert(
        CARD_BACK_KEY.into(),
        serde_json::to_value(b).unwrap_or_default(),
    );
    Ok(())
}

/// Check a back side against the front's card type `front` (and its own
/// card type for an other side). Returns the cleaned back side.
fn check_back(state: &State, front: &CardTypeData, v: &Value) -> Result<Value, Vec<String>> {
    let mut b = super::back::parse(v).map_err(|e| vec![e])?;
    let mut problems = vec![];
    let back_ty = match (b.mode, &b.card_type_id) {
        (BackMode::Face, Some(t)) => match state.card_type(t) {
            Some(ty) => ty,
            None => return Err(vec!["back side: choose a card type that exists".into()]),
        },
        _ => front,
    };
    if let Some(t) = &b.template_id {
        if !state.exists(SetupKind::Template, t) {
            problems.push("back side: choose a template that exists".into());
        }
    }
    match check_layout(&b.layout) {
        Ok(l) => b.layout = l,
        Err(CoreError::Validation(e)) => problems.push(format!("back side: {e}")),
        Err(e) => problems.push(format!("back side: {e}")),
    }
    // Values for fields the back's type does not have (after the front's
    // type changed) are dropped rather than blocking the save.
    b.values.retain(|k, _| {
        k == CARD_AUTO_TEXT_KEY || k == CARD_LIVING_KEY || back_ty.fields.iter().any(|f| &f.id == k)
    });
    let require = b.mode == BackMode::Face;
    match check_values_opts(state, back_ty, &b.values, false, require) {
        Ok(vals) => b.values = vals,
        Err(p) => problems.extend(p.into_iter().map(|e| format!("Back side: {e}"))),
    }
    if problems.is_empty() {
        Ok(serde_json::to_value(b).unwrap_or_default())
    } else {
        Err(problems)
    }
}

/// Check a card's versions against its type. Returns the cleaned list, or
/// `None` when it is empty.
fn check_versions(
    state: &State,
    ty: &CardTypeData,
    v: &Value,
) -> Result<Option<Value>, Vec<String>> {
    let mut list = super::versions::parse(v).map_err(|e| vec![e])?;
    let mut problems = vec![];
    // Only the fields that may differ; values for others (after the type
    // changed) are dropped rather than blocking the save.
    let mut own = ty.clone();
    own.fields.retain(super::versions::may_differ);
    for x in &mut list {
        x.name = x.name.trim().to_string();
        let mut bad = |e: String| problems.push(format!("Version \"{}\": {e}", x.name));
        match &x.template_id {
            Some(t) if !state.exists(SetupKind::Template, t) => {
                bad("choose a template that exists".into())
            }
            Some(_) => {}
            None => {
                x.template_version = None;
            }
        }
        match check_layout(&x.layout) {
            Ok(l) => x.layout = l,
            Err(CoreError::Validation(e)) => bad(e),
            Err(e) => bad(e.to_string()),
        }
        x.values.retain(|k, v| {
            !v.is_null() && (k == CARD_LIVING_KEY || own.fields.iter().any(|f| &f.id == k))
        });
        match check_values_opts(state, &own, &x.values, false, false) {
            Ok(vals) => x.values = vals,
            Err(p) => p.into_iter().for_each(bad),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok((!list.is_empty()).then(|| serde_json::to_value(list).unwrap_or_default()))
}

/// Pin versions with a template of their own to its latest published
/// version when that template is new to them, like the front.
fn pin_version_templates(
    tx: &Transaction<'_>,
    existing: Option<&Card>,
    values: &mut Map<String, Value>,
) -> CoreResult<()> {
    let mut list = super::versions::of_values(values);
    if list.is_empty() {
        return Ok(());
    }
    let before = existing.map(|c| super::versions::of_values(&c.values));
    for x in &mut list {
        let Some(t) = &x.template_id else { continue };
        let old = before
            .iter()
            .flatten()
            .find(|o| o.id == x.id && o.template_id.as_ref() == Some(t));
        x.template_version = match old {
            Some(o) if x.template_version.is_none() && o.template_version.is_some() => {
                o.template_version
            }
            Some(_) if x.template_version.is_some() => x.template_version,
            _ => super::templates::latest_version(tx, t)?,
        };
    }
    values.insert(
        CARD_VERSIONS_KEY.into(),
        serde_json::to_value(list).unwrap_or_default(),
    );
    Ok(())
}

/// Choice and element fields switch between one value and a list when the
/// card type's "several values" setting changes: a single value becomes a
/// one-entry list, and a one-entry list becomes a single value.
pub(crate) fn normalize_multiple(f: &FieldDef, v: Value) -> Value {
    if !matches!(f.kind, FieldKind::Choice | FieldKind::Element) {
        return v;
    }
    match v {
        Value::String(_) if f.multiple => Value::Array(vec![v]),
        Value::Array(mut a) if !f.multiple && a.len() == 1 => a.remove(0),
        other => other,
    }
}

/// After a card type is saved: convert stored card values when a field's
/// "several values" setting changed. Turning it off is refused while a card
/// still holds more than one value in that field.
pub(crate) fn sync_type_cards(
    tx: &Transaction<'_>,
    type_id: &str,
    ty: &CardTypeData,
) -> CoreResult<()> {
    let fields: Vec<&FieldDef> = ty
        .fields
        .iter()
        .filter(|f| matches!(f.kind, FieldKind::Choice | FieldKind::Element))
        .collect();
    if fields.is_empty() {
        return Ok(());
    }
    let mut stmt = tx.prepare(&format!(
        "SELECT {COLUMNS} FROM cards WHERE card_type_id = ?1"
    ))?;
    let list = stmt
        .query_map([type_id], row_to_card)?
        .collect::<Result<Vec<_>, _>>()?;
    let mut conflicts = vec![];
    for mut c in list {
        let mut changed = false;
        for f in &fields {
            if let Some(v) = c.values.get(&f.id).cloned() {
                if !f.multiple && matches!(&v, Value::Array(a) if a.len() > 1) {
                    conflicts.push(format!("\"{}\" ({})", c.name, f.label));
                    continue;
                }
                let n = normalize_multiple(f, v.clone());
                if n != v {
                    c.values.insert(f.id.clone(), n);
                    changed = true;
                }
            }
        }
        if changed {
            tx.execute(
                "UPDATE cards SET data = ?2 WHERE id = ?1",
                params![c.id, Value::Object(c.values).to_string()],
            )?;
        }
    }
    if !conflicts.is_empty() {
        let more = if conflicts.len() > 10 {
            format!(" and {} more", conflicts.len() - 10)
        } else {
            String::new()
        };
        conflicts.truncate(10);
        return Err(CoreError::Validation(format!(
            "these cards have several values in a field that would allow only one: {}{more}. Remove the extra values first.",
            conflicts.join(", ")
        )));
    }
    Ok(())
}

/// The template a card is drawn with: its own choice, else its type's default.
pub fn effective_template(state: &State, card_type_id: &str, own: Option<&str>) -> Option<String> {
    own.map(String::from).or_else(|| {
        state
            .card_type(card_type_id)
            .and_then(|t| t.template_id.clone())
    })
}

fn check_layout(layout: &Map<String, Value>) -> CoreResult<Map<String, Value>> {
    if layout.len() > MAX_LAYOUT_OVERRIDES {
        return Err(CoreError::Validation(format!(
            "a card can adjust at most {MAX_LAYOUT_OVERRIDES} template components"
        )));
    }
    let mut out = Map::new();
    for (k, v) in layout {
        if k.is_empty() || k.len() > 40 {
            return Err(CoreError::Validation(
                "a layout adjustment names an invalid component".into(),
            ));
        }
        let o: LayoutOverride = serde_json::from_value(v.clone()).map_err(|e| {
            CoreError::Validation(format!("layout adjustment for \"{k}\" is not valid: {e}"))
        })?;
        validate::layout_override(&o)?;
        if o != LayoutOverride::default() {
            out.insert(k.clone(), serde_json::to_value(o).unwrap_or_default());
        }
    }
    Ok(out)
}

pub(crate) fn save_tx(tx: &Transaction<'_>, input: CardInput, demo: bool) -> CoreResult<Card> {
    let state = State::load_setup(tx)?;
    save_with_state(tx, &state, input, demo)
}

pub(crate) fn save_with_state(
    tx: &Transaction<'_>,
    state: &State,
    input: CardInput,
    demo: bool,
) -> CoreResult<Card> {
    save_inner(tx, state, input, demo, demo)
}

/// Insert a new, non-demo card under an id chosen in advance (addon installs
/// give every card its id first, so cards and abilities can name each other).
pub(crate) fn insert_with_id_tx(tx: &Transaction<'_>, input: CardInput) -> CoreResult<Card> {
    let state = State::load_setup(tx)?;
    save_inner(tx, &state, input, false, true)
}

fn save_inner(
    tx: &Transaction<'_>,
    state: &State,
    input: CardInput,
    demo: bool,
    new_id_allowed: bool,
) -> CoreResult<Card> {
    let name = validate::item_name(&input.name, "card")?;
    let ty = state
        .card_type(&input.card_type_id)
        .ok_or_else(|| CoreError::Validation("choose a card type that exists".into()))?;
    let existing = match &input.id {
        Some(id) => get_tx(tx, id)?,
        None => None,
    };
    if input.id.is_some() && existing.is_none() && !new_id_allowed {
        return Err(CoreError::NotFound(format!(
            "card {}",
            input.id.clone().unwrap_or_default()
        )));
    }
    if existing.as_ref().is_some_and(|c| c.deleted_at.is_some()) {
        return Err(CoreError::Validation(format!(
            "\"{name}\" is in the trash; restore it before editing"
        )));
    }

    let values = check_values(state, ty, &input.values, existing.is_none())
        .map_err(|p| CoreError::Validation(p.join("; ")))?;

    // Parked values: the user may only remove entries...
    let mut parked = existing
        .as_ref()
        .map(|c| c.parked.clone())
        .unwrap_or_default();
    if let Some(wanted) = &input.parked {
        if let Some(extra) = wanted.keys().find(|k| !parked.contains_key(*k)) {
            return Err(CoreError::Validation(format!(
                "parked value \"{extra}\" does not exist"
            )));
        }
        parked.retain(|k, _| wanted.contains_key(k));
    }
    // ...and when the type changes, every old value without a home is parked.
    if let Some(old) = existing
        .as_ref()
        .filter(|c| c.card_type_id != input.card_type_id)
    {
        let old_ty = state.card_type(&old.card_type_id);
        let old_ty_name = state
            .name_of(SetupKind::CardType, &old.card_type_id)
            .unwrap_or("deleted type")
            .to_string();
        for (k, v) in &old.values {
            let carried = values.get(k).is_some_and(|nv| nv == v);
            // Visual effect settings belong to the card, not to a field.
            if carried
                || k == CARD_VISUALS_KEY
                || k == CARD_LEADER_KEY
                || k == CARD_BACK_KEY
                || k == CARD_VERSIONS_KEY
                || k == CARD_AUTO_TEXT_KEY
                || k == CARD_LIVING_KEY
                || k == CARD_KEPT_OUT_KEY
                || is_empty_value(Some(v))
            {
                continue;
            }
            let label = old_ty
                .and_then(|t| t.fields.iter().find(|f| &f.id == k))
                .map(|f| f.label.clone())
                .unwrap_or_else(|| k.clone());
            let mut key = k.clone();
            let mut n = 2;
            while parked.contains_key(&key) {
                key = format!("{k}_{n}");
                n += 1;
            }
            let p = ParkedValue {
                label,
                value: v.clone(),
                from_type_id: old.card_type_id.clone(),
                from_type_name: old_ty_name.clone(),
                parked_at: now_iso(),
            };
            parked.insert(key, serde_json::to_value(p).unwrap_or_default());
        }
    }
    if parked.len() > MAX_PARKED {
        return Err(CoreError::Validation(format!(
            "a card can keep at most {MAX_PARKED} parked values; discard some first"
        )));
    }

    // Template: the card's own choice, or its type's default. A card is
    // pinned to the latest published version when its template changes (or
    // when it is new); later versions reach it only when applied.
    let own_template = match &input.template_id {
        Some(choice) => choice.clone(),
        None => existing.as_ref().and_then(|c| c.template_id.clone()),
    };
    if let Some(t) = &own_template {
        if !state.exists(SetupKind::Template, t) {
            return Err(CoreError::Validation(
                "choose a template that exists".into(),
            ));
        }
    }
    let effective = effective_template(state, &input.card_type_id, own_template.as_deref());
    let before = existing
        .as_ref()
        .and_then(|c| effective_template(state, &c.card_type_id, c.template_id.as_deref()));
    let template_version = match (&effective, existing.as_ref()) {
        (None, _) => None,
        (Some(t), Some(c))
            if before.as_deref() == Some(t.as_str()) && c.template_version.is_some() =>
        {
            c.template_version
        }
        (Some(t), _) => super::templates::latest_version(tx, t)?,
    };
    let mut values = values;
    pin_back_template(
        tx,
        state,
        &input.card_type_id,
        existing.as_ref(),
        &mut values,
    )?;
    pin_version_templates(tx, existing.as_ref(), &mut values)?;
    let layout = match &input.layout {
        Some(l) => check_layout(l)?,
        None => existing
            .as_ref()
            .map(|c| c.layout.clone())
            .unwrap_or_default(),
    };

    let now = now_iso();
    let data = Value::Object(values).to_string();
    let parked_json = Value::Object(parked).to_string();
    let layout_json = Value::Object(layout).to_string();
    let version = template_version.map(|v| v as i64);
    let id = match existing {
        Some(c) => {
            tx.execute(
                "UPDATE cards SET card_type_id = ?2, name = ?3, data = ?4, parked = ?5, is_demo = ?6, updated_at = ?7,
                     template_id = ?8, template_version = ?9, layout = ?10 WHERE id = ?1",
                params![c.id, input.card_type_id, name, data, parked_json, demo as i64, now, own_template, version, layout_json],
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
                "INSERT INTO cards(id, card_type_id, name, is_demo, data, parked, created_at, updated_at, template_id, template_version, layout)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9, ?10)",
                params![id, input.card_type_id, name, demo as i64, data, parked_json, now, own_template, version, layout_json],
            )?;
            id
        }
    };
    Database::audit(
        tx,
        "card.save",
        &format!("cards:{id}"),
        &serde_json::json!({ "name": name }),
    )?;
    get_tx(tx, &id)?.ok_or_else(|| CoreError::NotFound(id))
}

// ----------------------------------------------------------- bulk operations

fn copy_name(tx: &Transaction<'_>, name: &str) -> CoreResult<String> {
    // "Fireball (copy 2)" -> "Fireball"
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
    let taken = |n: &str| -> CoreResult<bool> {
        Ok(tx.query_row(
            "SELECT count(*) FROM cards WHERE name = ?1 COLLATE NOCASE",
            [n],
            |r| r.get::<_, i64>(0),
        )? > 0)
    };
    let mut candidate = format!("{base} (copy)");
    let mut n = 2;
    while taken(&candidate)? {
        candidate = format!("{base} (copy {n})");
        n += 1;
    }
    Ok(candidate.chars().take(60).collect())
}

/// Copy cards. Copies are never demo cards and are not in the trash.
pub fn duplicate(project: &Project, ids: &[String]) -> CoreResult<Vec<Card>> {
    project.db().with_transaction(|tx| {
        let mut out = vec![];
        for id in ids {
            let c = get_tx(tx, id)?.ok_or_else(|| CoreError::NotFound(format!("card {id}")))?;
            let new_id = uuid::Uuid::new_v4().to_string();
            let name = copy_name(tx, &c.name)?;
            let now = now_iso();
            tx.execute(
                "INSERT INTO cards(id, card_type_id, name, is_demo, data, parked, created_at, updated_at, template_id, template_version, layout)
                 VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?6, ?7, ?8, ?9)",
                params![
                    new_id,
                    c.card_type_id,
                    name,
                    Value::Object(c.values).to_string(),
                    Value::Object(c.parked).to_string(),
                    now,
                    c.template_id,
                    c.template_version.map(|v| v as i64),
                    Value::Object(c.layout).to_string()
                ],
            )?;
            Database::audit(tx, "card.duplicate", &format!("cards:{new_id}"), &serde_json::json!({ "from": id }))?;
            out.push(get_tx(tx, &new_id)?.ok_or_else(|| CoreError::NotFound(new_id))?);
        }
        Ok(out)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BulkOp {
    /// Replace the value.
    Set,
    /// Remove the value (refused for required fields).
    Clear,
    /// Add entries to a list field (tags, keywords, requirements, multi-choice, multi-element).
    Add,
    /// Remove entries from a list field.
    Remove,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkEdit {
    pub field: String,
    pub op: BulkOp,
    #[serde(default)]
    pub value: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkReport {
    pub updated: usize,
    /// "Card name: reason" for every card that was left unchanged.
    pub skipped: Vec<String>,
}

fn as_list(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => vec![],
        Some(other) => vec![other.clone()],
    }
}

/// Apply one change to many cards. Cards whose type lacks the field, or for
/// which the result would be invalid, are skipped and reported; the rest are saved.
pub fn bulk_edit(project: &Project, ids: &[String], edit: &BulkEdit) -> CoreResult<BulkReport> {
    project.db().with_transaction(|tx| {
        let state = State::load_setup(tx)?;
        let mut report = BulkReport::default();
        for id in ids {
            let card = get_tx(tx, id)?.ok_or_else(|| CoreError::NotFound(format!("card {id}")))?;
            if card.deleted_at.is_some() {
                report.skipped.push(format!("{}: in the trash", card.name));
                continue;
            }
            let Some(field) = state
                .card_type(&card.card_type_id)
                .and_then(|t| t.fields.iter().find(|f| f.id == edit.field))
            else {
                report.skipped.push(format!(
                    "{}: its card type has no field \"{}\"",
                    card.name, edit.field
                ));
                continue;
            };
            let is_list = matches!(
                field.kind,
                FieldKind::Tags | FieldKind::Keywords | FieldKind::Requirements
            ) || field.multiple;
            let mut values = card.values.clone();
            match edit.op {
                BulkOp::Set => {
                    values.insert(
                        edit.field.clone(),
                        edit.value.clone().unwrap_or(Value::Null),
                    );
                }
                BulkOp::Clear => {
                    values.remove(&edit.field);
                }
                BulkOp::Add | BulkOp::Remove if !is_list => {
                    report.skipped.push(format!(
                        "{}: \"{}\" is not a list field",
                        card.name, field.label
                    ));
                    continue;
                }
                BulkOp::Add => {
                    let mut list = as_list(values.get(&edit.field));
                    for v in as_list(edit.value.as_ref()) {
                        if !list.contains(&v) {
                            list.push(v);
                        }
                    }
                    values.insert(edit.field.clone(), Value::Array(list));
                }
                BulkOp::Remove => {
                    let remove = as_list(edit.value.as_ref());
                    let list: Vec<Value> = as_list(values.get(&edit.field))
                        .into_iter()
                        .filter(|v| !remove.contains(v))
                        .collect();
                    values.insert(edit.field.clone(), Value::Array(list));
                }
            }
            let input = CardInput::values_only(
                Some(card.id.clone()),
                card.card_type_id.clone(),
                card.name.clone(),
                values,
            );
            tx.execute_batch("SAVEPOINT bulk_card")?;
            match save_with_state(tx, &state, input, false) {
                Ok(_) => {
                    tx.execute_batch("RELEASE bulk_card")?;
                    report.updated += 1;
                }
                Err(e) => {
                    tx.execute_batch("ROLLBACK TO bulk_card; RELEASE bulk_card")?;
                    report.skipped.push(format!(
                        "{}: {}",
                        card.name,
                        e.to_string().trim_start_matches("validation failed: ")
                    ));
                }
            }
        }
        Ok(report)
    })
}

// --------------------------------------------------------------------- trash

/// Move cards to the trash. They keep all their data and can be restored.
pub fn trash(project: &Project, ids: &[String]) -> CoreResult<usize> {
    project.db().with_transaction(|tx| {
        let now = now_iso();
        let mut n = 0;
        for id in ids {
            n += tx.execute(
                "UPDATE cards SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
                params![id, now],
            )?;
        }
        Database::audit(
            tx,
            "card.trash",
            "cards",
            &serde_json::json!({ "ids": ids }),
        )?;
        Ok(n)
    })
}

pub fn restore(project: &Project, ids: &[String]) -> CoreResult<usize> {
    project.db().with_transaction(|tx| {
        let mut n = 0;
        for id in ids {
            n += tx.execute(
                "UPDATE cards SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL",
                [id],
            )?;
        }
        Database::audit(
            tx,
            "card.restore",
            "cards",
            &serde_json::json!({ "ids": ids }),
        )?;
        Ok(n)
    })
}

/// Permanently delete cards that are in the trash. Each removed card is
/// written in full to the audit log. Cards not in the trash are refused.
pub fn delete_forever(project: &Project, ids: &[String], confirmed: bool) -> CoreResult<usize> {
    if !confirmed {
        return Err(CoreError::Cancelled(
            "deleting cards permanently needs confirmation".into(),
        ));
    }
    project.db().with_transaction(|tx| {
        let mut n = 0;
        for id in ids {
            let card = get_tx(tx, id)?.ok_or_else(|| CoreError::NotFound(format!("card {id}")))?;
            if card.deleted_at.is_none() {
                return Err(CoreError::Validation(format!(
                    "\"{}\" is not in the trash; move it to the trash first",
                    card.name
                )));
            }
            tx.execute("DELETE FROM cards WHERE id = ?1", [id])?;
            Database::audit(
                tx,
                "card.delete",
                &format!("cards:{id}"),
                &serde_json::to_value(&card).unwrap_or_default(),
            )?;
            n += 1;
        }
        Ok(n)
    })
}

pub fn empty_trash(project: &Project, confirmed: bool) -> CoreResult<usize> {
    let ids: Vec<String> = {
        let conn = project.db().conn();
        let mut stmt = conn.prepare("SELECT id FROM cards WHERE deleted_at IS NOT NULL")?;
        let ids = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids
    };
    delete_forever(project, &ids, confirmed)
}

/// A deck that holds a card about to go to the trash.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckUse {
    pub deck_id: String,
    pub deck_name: String,
    pub card_id: String,
    pub card_name: String,
    /// Copies in the deck (0 when it is only the deck's leader).
    pub copies: u32,
    /// The card is the deck's leader.
    pub leader: bool,
}

/// Something else that names a card about to go to the trash: another
/// card's abilities or values (a token it creates, a leader's starting
/// cards), a setup item, or the game rules.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardUse {
    pub card_id: String,
    pub card_name: String,
    /// Who names it, for people: `card "Summoner"`, `keyword "Swarm"`, `the game rules`.
    pub used_by: String,
}

/// What trashing these cards would leave pointing at nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashImpact {
    pub decks: Vec<DeckUse>,
    pub uses: Vec<CardUse>,
}

/// Decks and other content that use the cards, checked before they go to
/// the trash. Card ids are UUIDs, so any stored value holding one names
/// that card (ability parameters, starting cards, showcases, sets).
pub fn trash_impact(project: &Project, ids: &[String]) -> CoreResult<TrashImpact> {
    let wanted: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    let conn = project.db().conn();
    let all = load_all(&conn)?;
    let name_of = |id: &str| {
        all.iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "an unknown card".into())
    };
    let mut out = TrashImpact::default();
    drop(conn);
    for d in crate::decks::list(project.db())? {
        for id in ids {
            let copies: u32 = d
                .cards
                .iter()
                .filter(|e| &e.card_id == id)
                .map(|e| e.count)
                .sum();
            let leader = d.leader_id.as_deref() == Some(id.as_str());
            if copies > 0 || leader {
                out.decks.push(DeckUse {
                    deck_id: d.id.clone(),
                    deck_name: d.name.clone(),
                    card_id: id.clone(),
                    card_name: name_of(id),
                    copies,
                    leader,
                });
            }
        }
    }
    let mut note = |text: &str, used_by: String| {
        for id in ids {
            if text.contains(id.as_str()) {
                out.uses.push(CardUse {
                    card_id: id.clone(),
                    card_name: name_of(id),
                    used_by: used_by.clone(),
                });
            }
        }
    };
    // Other cards that stay (cards in the trash and the cards going there
    // do not count).
    for c in all
        .iter()
        .filter(|c| c.deleted_at.is_none() && !wanted.contains(c.id.as_str()))
    {
        note(
            &Value::Object(c.values.clone()).to_string(),
            format!("card \"{}\"", c.name),
        );
    }
    let conn = project.db().conn();
    for kind in SetupKind::ALL {
        for item in super::list_items(&conn, kind)? {
            note(
                &item.data.to_string(),
                format!("{} \"{}\"", kind.label(), item.name),
            );
        }
    }
    if let Some(rules) = super::load_rules_row(&conn)? {
        note(
            &serde_json::to_string(&rules).unwrap_or_default(),
            "the game rules".into(),
        );
    }
    Ok(out)
}

/// Take cards out of every deck (as entries and as the leader), for cards
/// going to the trash. Returns how many decks changed. Demo decks stay demo
/// decks.
pub fn remove_from_decks(project: &Project, ids: &[String]) -> CoreResult<usize> {
    crate::decks::remove_cards(project, ids)
}

/// Single-card delete used by older callers: moves the card to the trash.
pub fn delete(project: &Project, id: &str, confirmed: bool) -> CoreResult<()> {
    if !confirmed {
        return Err(CoreError::Cancelled(
            "deleting a card needs confirmation".into(),
        ));
    }
    trash(project, &[id.to_string()]).map(|_| ())
}
