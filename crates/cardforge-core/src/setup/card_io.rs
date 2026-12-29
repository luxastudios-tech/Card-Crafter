//! Card import and export.
//!
//! * JSON (`cardforge.cards`) is lossless: values keep their ids, parked
//!   values are included, and a name table lets another project map ids by name.
//! * CSV is for spreadsheets: one row per card, references written as names,
//!   lists separated by `;`, costs as `2 Energy; 1 Gold`.
//!
//! Imports always run as a preview first: the whole import is performed in a
//! transaction, a report is built (what would be added, replaced or skipped,
//! and every problem per row), and the transaction is rolled back unless the
//! caller asked to commit. Rows with problems are never imported; existing
//! cards are only replaced when the caller chose that.

use super::auto_text::CARD_AUTO_TEXT_KEY;
use super::back::CARD_BACK_KEY;
use super::cards::{self, CardInput, CardQuery, CARD_KEPT_OUT_KEY};
use super::leader::{LeaderStats, CARD_LEADER_KEY};
use super::living::{self, CARD_LIVING_KEY};
use super::model::*;
use super::refs::State;
use super::versions::CARD_VERSIONS_KEY;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::atomic_write;
use crate::project::{Project, APP_VERSION};
use rusqlite::Transaction;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub const FORMAT: &str = "cardforge.cards";
pub const FORMAT_VERSION: u32 = 1;
const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub(super) const MAX_ROWS: usize = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCard {
    #[serde(default)]
    pub id: Option<String>,
    pub card_type_id: String,
    #[serde(default)]
    pub card_type_name: String,
    pub name: String,
    #[serde(default)]
    pub values: Map<String, Value>,
    #[serde(default)]
    pub parked: Map<String, Value>,
    /// The card's own template choice (absent = its card type's default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub layout: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NameTable {
    pub templates: BTreeMap<String, String>,
    pub card_types: BTreeMap<String, String>,
    pub elements: BTreeMap<String, String>,
    pub keywords: BTreeMap<String, String>,
    pub rarities: BTreeMap<String, String>,
    pub card_sets: BTreeMap<String, String>,
    pub resources: BTreeMap<String, String>,
    pub requirements: BTreeMap<String, String>,
    pub visual_effects: BTreeMap<String, String>,
    pub assets: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardsFile {
    pub format: String,
    pub format_version: u32,
    #[serde(default)]
    pub exported_with: String,
    #[serde(default)]
    pub project_name: String,
    #[serde(default)]
    pub names: NameTable,
    pub cards: Vec<FileCard>,
}

// -------------------------------------------------------------------- export

fn name_table(conn: &rusqlite::Connection, state: &State) -> CoreResult<NameTable> {
    fn pairs<T>(v: &[(SetupItem, T)]) -> BTreeMap<String, String> {
        v.iter()
            .map(|(i, _)| (i.id.clone(), i.name.clone()))
            .collect()
    }
    let mut stmt = conn.prepare("SELECT id, original_filename FROM assets")?;
    let assets = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(NameTable {
        card_types: pairs(&state.card_types),
        elements: pairs(&state.elements),
        keywords: pairs(&state.keywords),
        rarities: pairs(&state.rarities),
        card_sets: pairs(&state.card_sets),
        resources: pairs(&state.resources),
        requirements: pairs(&state.requirements),
        templates: pairs(&state.templates),
        visual_effects: pairs(&state.visual_effects),
        assets,
    })
}

/// Export the cards matching `q` as lossless JSON. Returns the number of cards.
pub fn export_json(project: &Project, q: &CardQuery, dest: &Path) -> CoreResult<usize> {
    let list = cards::list(project.db(), q)?;
    let file = {
        let conn = project.db().conn();
        let state = State::load_setup(&conn)?;
        CardsFile {
            format: FORMAT.into(),
            format_version: FORMAT_VERSION,
            exported_with: APP_VERSION.into(),
            project_name: project.manifest().name.clone(),
            names: name_table(&conn, &state)?,
            cards: list
                .iter()
                .map(|c| FileCard {
                    id: Some(c.id.clone()),
                    card_type_id: c.card_type_id.clone(),
                    card_type_name: state
                        .name_of(SetupKind::CardType, &c.card_type_id)
                        .unwrap_or("")
                        .into(),
                    name: c.name.clone(),
                    values: c.values.clone(),
                    parked: c.parked.clone(),
                    template_id: c.template_id.clone(),
                    layout: c.layout.clone(),
                })
                .collect(),
        }
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|e| CoreError::Other(e.to_string()))?;
    atomic_write(dest, &bytes)?;
    Ok(file.cards.len())
}

pub(crate) fn csv_value(
    field: &FieldDef,
    v: &Value,
    s: &State,
    assets: &HashMap<String, String>,
) -> String {
    let name = |k: SetupKind, id: &str| {
        s.name_of(k, id)
            .map(String::from)
            .unwrap_or_else(|| id.to_string())
    };
    let list = |v: &Value| -> Vec<String> {
        match v {
            Value::Array(a) => a
                .iter()
                .map(|x| {
                    x.as_str()
                        .map(String::from)
                        .unwrap_or_else(|| x.to_string())
                })
                .collect(),
            Value::String(x) => vec![x.clone()],
            Value::Null => vec![],
            other => vec![other.to_string()],
        }
    };
    match field.kind {
        FieldKind::Element => list(v)
            .iter()
            .map(|id| name(SetupKind::Element, id))
            .collect::<Vec<_>>()
            .join("; "),
        FieldKind::Keywords => keyword_entries(v)
            .iter()
            .map(|(id, values)| {
                let mut parts = vec![name(SetupKind::Keyword, id)];
                let params = s
                    .keywords
                    .iter()
                    .find(|(i, _)| i.id == *id)
                    .map(|(_, d)| d.parameters.clone())
                    .unwrap_or_default();
                for p in &params {
                    if let Some(x) = values.get(&p.key) {
                        parts.push(
                            x.as_str()
                                .map(String::from)
                                .unwrap_or_else(|| x.to_string()),
                        );
                    }
                }
                parts.join(" ")
            })
            .collect::<Vec<_>>()
            .join("; "),
        FieldKind::Requirements => list(v)
            .iter()
            .map(|id| name(SetupKind::Requirement, id))
            .collect::<Vec<_>>()
            .join("; "),
        FieldKind::Rarity => list(v)
            .iter()
            .map(|id| name(SetupKind::Rarity, id))
            .collect::<Vec<_>>()
            .join("; "),
        FieldKind::CardSet => list(v)
            .iter()
            .map(|id| name(SetupKind::CardSet, id))
            .collect::<Vec<_>>()
            .join("; "),
        FieldKind::Image => list(v)
            .iter()
            .map(|id| assets.get(id).cloned().unwrap_or_else(|| id.clone()))
            .collect::<Vec<_>>()
            .join("; "),
        FieldKind::Cost => v
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, n)| format!("{} {}", amount_text(n), name(SetupKind::Resource, k)))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default(),
        FieldKind::ElementCost => v
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, n)| format!("{} {}", amount_text(n), cards::element_cost_name(s, k)))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default(),
        FieldKind::Boolean => match v.as_bool() {
            Some(true) => "yes".into(),
            Some(false) => "no".into(),
            None => String::new(),
        },
        FieldKind::Tags | FieldKind::Choice => list(v).join("; "),
        _ => match v {
            Value::String(x) => x.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        },
    }
}

/// Export the cards matching `q` as CSV. Columns: id, name, type, then every
/// field key used by the exported cards' types, in order of first appearance.
pub fn export_csv(project: &Project, q: &CardQuery, dest: &Path) -> CoreResult<usize> {
    let list = cards::list(project.db(), q)?;
    let conn = project.db().conn();
    let state = State::load_setup(&conn)?;
    let assets: HashMap<String, String> = name_table(&conn, &state)?.assets.into_iter().collect();
    let mut columns: Vec<String> = vec![];
    for c in &list {
        if let Some(t) = state.card_type(&c.card_type_id) {
            for f in &t.fields {
                if !columns.contains(&f.id) {
                    columns.push(f.id.clone());
                }
            }
        }
    }
    // Visual effect settings: one JSON column naming effects by name.
    let with_visuals = list.iter().any(|c| c.values.contains_key(CARD_VISUALS_KEY));
    let visuals_cell = |c: &Card| -> String {
        let Some(v) = c.values.get(CARD_VISUALS_KEY) else {
            return String::new();
        };
        let Ok(mut cv) = serde_json::from_value::<CardVisuals>(v.clone()) else {
            return String::new();
        };
        let mut name = |slot: &mut VisualSlot| {
            if let Some(e) = &slot.effect {
                if let Some(n) = state.name_of(SetupKind::VisualEffect, e) {
                    slot.effect = Some(n.to_string());
                }
            }
        };
        cv.played.iter_mut().for_each(&mut name);
        cv.destroyed.iter_mut().for_each(&mut name);
        cv.abilities.values_mut().for_each(&mut name);
        cv.actions.values_mut().for_each(&mut name);
        serde_json::to_string(&cv).unwrap_or_default()
    };
    // Leader stats: one JSON column naming resources and filter items by name.
    let with_leader = list.iter().any(|c| c.values.contains_key(CARD_LEADER_KEY));
    let leader_cell = |c: &Card| -> String {
        let Some(mut ls) = super::leader::of_values(&c.values) else {
            return String::new();
        };
        ls.resources = ls
            .resources
            .into_iter()
            .map(|(id, r)| {
                let n = state.name_of(SetupKind::Resource, &id).map(String::from);
                (n.unwrap_or(id), r)
            })
            .collect();
        for t in &mut ls.secondary_card_type_ids {
            if let Some(n) = state.name_of(SetupKind::CardType, t) {
                *t = n.to_string();
            }
        }
        for d in ls.deck_rules.iter_mut().chain(&mut ls.secondary_deck_rules) {
            for f in d.filters_mut() {
                for (slot, kind) in [
                    (&mut f.card_type_id, SetupKind::CardType),
                    (&mut f.element_id, SetupKind::Element),
                    (&mut f.keyword_id, SetupKind::Keyword),
                    (&mut f.rarity_id, SetupKind::Rarity),
                ] {
                    if let Some(id) = slot.as_mut() {
                        if let Some(n) = state.name_of(kind, id) {
                            *id = n.to_string();
                        }
                    }
                }
            }
        }
        serde_json::to_string(&ls).unwrap_or_default()
    };
    // Living artwork: one JSON column, with the pictures by file name.
    let by_file = |v: &Value| {
        living::map_assets(v, |id| {
            Some(assets.get(id).cloned().unwrap_or_else(|| id.to_string()))
        })
        .0
    };
    // Back sides: one JSON column, card type and template by name.
    let with_back = list.iter().any(|c| c.values.contains_key(CARD_BACK_KEY));
    let back_cell = |c: &Card| -> String {
        let Some(mut b) = c
            .values
            .get(CARD_BACK_KEY)
            .and_then(|v| serde_json::from_value::<super::back::CardBack>(v.clone()).ok())
        else {
            return String::new();
        };
        for (slot, kind) in [
            (&mut b.card_type_id, SetupKind::CardType),
            (&mut b.template_id, SetupKind::Template),
        ] {
            if let Some(id) = slot.as_mut() {
                if let Some(n) = state.name_of(kind, id) {
                    *id = n.to_string();
                }
            }
        }
        if let Some(v) = b.values.get_mut(CARD_LIVING_KEY) {
            *v = by_file(v);
        }
        // Values that name setup items are written by name, so another
        // project matches them (CSV files carry no name table).
        if let Some(t) = state.card_type(b.type_id(&c.card_type_id)) {
            for f in &t.fields {
                let Some(v) = b.values.get_mut(&f.id) else {
                    continue;
                };
                let name = |kind: SetupKind, id: &str| -> String {
                    state.name_of(kind, id).unwrap_or(id).to_string()
                };
                match (Resolver::kind_of(f), f.kind) {
                    (Some(kind), _) => {
                        let one = |x: &mut Value| match x {
                            Value::String(id) => *id = name(kind, id),
                            Value::Object(o) => {
                                if let Some(Value::String(id)) = o.get_mut("id") {
                                    *id = name(kind, id);
                                }
                            }
                            _ => {}
                        };
                        match v {
                            Value::Array(a) => a.iter_mut().for_each(one),
                            other => one(other),
                        }
                    }
                    (None, FieldKind::Cost | FieldKind::ElementCost) => {
                        let kind = if f.kind == FieldKind::Cost {
                            SetupKind::Resource
                        } else {
                            SetupKind::Element
                        };
                        if let Value::Object(o) = v {
                            *o = std::mem::take(o)
                                .into_iter()
                                .map(|(k, n)| (name(kind, &k), n))
                                .collect();
                        }
                    }
                    _ => {}
                }
            }
        }
        serde_json::to_string(&b).unwrap_or_default()
    };
    // Versions: one JSON column, with templates, rarities and pictures by name.
    let with_versions = list
        .iter()
        .any(|c| c.values.contains_key(CARD_VERSIONS_KEY));
    let versions_cell = |c: &Card| -> String {
        let mut all = super::versions::of_values(&c.values);
        if all.is_empty() {
            return String::new();
        }
        for v in &mut all {
            if let Some(l) = v.values.get_mut(CARD_LIVING_KEY) {
                *l = by_file(l);
            }
            if let Some(n) = v
                .template_id
                .as_ref()
                .and_then(|t| state.name_of(SetupKind::Template, t))
            {
                v.template_id = Some(n.to_string());
            }
            for f in state
                .card_type(&c.card_type_id)
                .iter()
                .flat_map(|t| &t.fields)
            {
                if let (FieldKind::Image | FieldKind::Rarity, Some(x)) =
                    (f.kind, v.values.get_mut(&f.id))
                {
                    *x = Value::String(csv_value(f, x, &state, &assets));
                }
            }
        }
        serde_json::to_string(&all).unwrap_or_default()
    };
    let mut w = csv::Writer::from_writer(vec![]);
    let csv_err = |e: csv::Error| CoreError::Other(format!("could not write CSV: {e}"));
    let mut header = vec!["id".to_string(), "name".into(), "type".into()];
    header.extend(columns.iter().cloned());
    if with_visuals {
        header.push(CARD_VISUALS_KEY.into());
    }
    if with_leader {
        header.push(CARD_LEADER_KEY.into());
    }
    if with_back {
        header.push(CARD_BACK_KEY.into());
    }
    if with_versions {
        header.push(CARD_VERSIONS_KEY.into());
    }
    let with_auto_text = list
        .iter()
        .any(|c| c.values.contains_key(CARD_AUTO_TEXT_KEY));
    if with_auto_text {
        header.push(CARD_AUTO_TEXT_KEY.into());
    }
    let with_living = list.iter().any(|c| c.values.contains_key(CARD_LIVING_KEY));
    if with_living {
        header.push(CARD_LIVING_KEY.into());
    }
    let with_kept_out = list
        .iter()
        .any(|c| c.values.contains_key(CARD_KEPT_OUT_KEY));
    if with_kept_out {
        header.push(CARD_KEPT_OUT_KEY.into());
    }
    w.write_record(&header).map_err(csv_err)?;
    for c in &list {
        let ty = state.card_type(&c.card_type_id);
        let mut row = vec![
            c.id.clone(),
            c.name.clone(),
            state
                .name_of(SetupKind::CardType, &c.card_type_id)
                .unwrap_or("")
                .to_string(),
        ];
        for col in &columns {
            let cell = match (
                ty.and_then(|t| t.fields.iter().find(|f| &f.id == col)),
                c.values.get(col),
            ) {
                (Some(f), Some(v)) => csv_value(f, v, &state, &assets),
                _ => String::new(),
            };
            row.push(cell);
        }
        if with_visuals {
            row.push(visuals_cell(c));
        }
        if with_leader {
            row.push(leader_cell(c));
        }
        if with_back {
            row.push(back_cell(c));
        }
        if with_versions {
            row.push(versions_cell(c));
        }
        if with_auto_text {
            let cell = c.values.get(CARD_AUTO_TEXT_KEY).map(Value::to_string);
            row.push(cell.unwrap_or_default());
        }
        if with_living {
            let cell = c
                .values
                .get(CARD_LIVING_KEY)
                .map(|v| by_file(v).to_string());
            row.push(cell.unwrap_or_default());
        }
        if with_kept_out {
            let cell = c.values.get(CARD_KEPT_OUT_KEY).map(Value::to_string);
            row.push(cell.unwrap_or_default());
        }
        w.write_record(&row).map_err(csv_err)?;
    }
    let bytes = w
        .into_inner()
        .map_err(|e| CoreError::Other(e.to_string()))?;
    // A UTF-8 byte order mark makes Excel open accented names correctly.
    let mut out = vec![0xEF, 0xBB, 0xBF];
    out.extend(bytes);
    atomic_write(dest, &out)?;
    Ok(list.len())
}

// -------------------------------------------------------------------- import

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    /// Keep the existing card; skip the imported one.
    #[default]
    Skip,
    /// Overwrite the existing card with the imported one.
    Replace,
    /// Import as a new card with a new id.
    Copy,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardImportOptions {
    pub on_conflict: ConflictPolicy,
    /// False: preview only, nothing is written.
    pub commit: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowProblem {
    /// 1-based row (CSV: spreadsheet row including the header) or card position (JSON).
    pub row: usize,
    pub name: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardImportReport {
    pub format: String,
    pub total: usize,
    pub added: usize,
    pub replaced: usize,
    /// Cards whose id already exists and were kept as they are.
    pub skipped: Vec<String>,
    pub problems: Vec<RowProblem>,
    pub warnings: Vec<String>,
    pub committed: bool,
}

struct Incoming {
    row: usize,
    id: Option<String>,
    type_token: String,
    name: String,
    /// JSON: values with ids. CSV: text cells keyed by column header.
    values: Map<String, Value>,
    cells: Vec<(String, String)>,
    parked: Map<String, Value>,
    template: Option<String>,
    layout: Map<String, Value>,
}

/// The name table of a kind cards never refer to.
static NO_NAMES: BTreeMap<String, String> = BTreeMap::new();

pub(super) struct Resolver<'a> {
    pub(super) state: &'a State,
    file_names: NameTable,
    assets_by_id: HashMap<String, String>,
}

impl<'a> Resolver<'a> {
    pub(super) fn new(
        tx: &Transaction<'_>,
        state: &'a State,
        file_names: NameTable,
    ) -> CoreResult<Self> {
        let mut stmt = tx.prepare("SELECT id, original_filename FROM assets")?;
        let assets_by_id = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(Self {
            state,
            file_names,
            assets_by_id,
        })
    }
}

impl Resolver<'_> {
    fn items(&self, kind: SetupKind) -> Vec<(&str, &str)> {
        let s = self.state;
        match kind {
            SetupKind::CardType => s
                .card_types
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            SetupKind::Element => s
                .elements
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            SetupKind::Resource => s
                .resources
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            SetupKind::Keyword => s
                .keywords
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            SetupKind::Requirement => s
                .requirements
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            SetupKind::Rarity => s
                .rarities
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            SetupKind::Template => s
                .templates
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            SetupKind::VisualEffect => s
                .visual_effects
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
            // Cards never name computer opponents or scenarios.
            SetupKind::AiOpponent | SetupKind::Scenario => vec![],
            SetupKind::CardSet => s
                .card_sets
                .iter()
                .map(|(i, _)| (i.id.as_str(), i.name.as_str()))
                .collect(),
        }
    }

    fn file_table(&self, kind: SetupKind) -> &BTreeMap<String, String> {
        let n = &self.file_names;
        match kind {
            SetupKind::CardType => &n.card_types,
            SetupKind::Element => &n.elements,
            SetupKind::Resource => &n.resources,
            SetupKind::Keyword => &n.keywords,
            SetupKind::Requirement => &n.requirements,
            SetupKind::Rarity => &n.rarities,
            SetupKind::Template => &n.templates,
            SetupKind::VisualEffect => &n.visual_effects,
            SetupKind::AiOpponent | SetupKind::Scenario => &NO_NAMES,
            SetupKind::CardSet => &n.card_sets,
        }
    }

    /// An id or a name (case-insensitive) -> this project's id. A foreign id
    /// is translated through the file's name table.
    pub(super) fn resolve(&self, kind: SetupKind, token: &str) -> Option<String> {
        let t = token.trim();
        let items = self.items(kind);
        if let Some((id, _)) = items.iter().find(|(id, _)| *id == t) {
            return Some(id.to_string());
        }
        let name = self
            .file_table(kind)
            .get(t)
            .map(String::as_str)
            .unwrap_or(t);
        items
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name.trim()))
            .map(|(id, _)| id.to_string())
    }

    fn resolve_asset(&self, token: &str) -> Option<String> {
        let t = token.trim();
        if self.assets_by_id.contains_key(t) {
            return Some(t.to_string());
        }
        let name = self
            .file_names
            .assets
            .get(t)
            .map(String::as_str)
            .unwrap_or(t);
        self.assets_by_id
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(id, _)| id.clone())
    }

    fn kind_of(field: &FieldDef) -> Option<SetupKind> {
        match field.kind {
            FieldKind::Element => Some(SetupKind::Element),
            FieldKind::Keywords => Some(SetupKind::Keyword),
            FieldKind::Rarity => Some(SetupKind::Rarity),
            FieldKind::CardSet => Some(SetupKind::CardSet),
            FieldKind::Requirements => Some(SetupKind::Requirement),
            _ => None,
        }
    }

    /// Translate a JSON value's references into this project's ids.
    fn remap_json(&self, field: &FieldDef, v: &Value) -> Result<Value, String> {
        let map_one = |x: &Value, kind: SetupKind| -> Result<Value, String> {
            if kind == SetupKind::Keyword {
                if let Some(o) = x.as_object() {
                    let id = o
                        .get("id")
                        .and_then(|i| i.as_str())
                        .ok_or("expects a keyword id")?;
                    let mapped = self.resolve(kind, id).ok_or_else(|| {
                        format!(
                            "no keyword matches \"{}\"",
                            self.file_table(kind)
                                .get(id)
                                .map(String::as_str)
                                .unwrap_or(id)
                        )
                    })?;
                    let mut o = o.clone();
                    o.insert("id".into(), Value::String(mapped));
                    return Ok(Value::Object(o));
                }
            }
            let s = x.as_str().ok_or("expects an id")?;
            self.resolve(kind, s).map(Value::String).ok_or_else(|| {
                format!(
                    "no {} matches \"{}\"",
                    kind.label(),
                    self.file_table(kind)
                        .get(s)
                        .map(String::as_str)
                        .unwrap_or(s)
                )
            })
        };
        if let Some(kind) = Self::kind_of(field) {
            return match v {
                Value::Array(a) => a
                    .iter()
                    .map(|x| map_one(x, kind))
                    .collect::<Result<Vec<_>, _>>()
                    .map(Value::Array),
                other => map_one(other, kind),
            };
        }
        match field.kind {
            FieldKind::Cost | FieldKind::ElementCost => {
                let ck = if field.kind == FieldKind::Cost {
                    SetupKind::Resource
                } else {
                    SetupKind::Element
                };
                let o = v.as_object().ok_or("expects amounts per item")?;
                let mut out = Map::new();
                for (k, n) in o {
                    let id = if ck == SetupKind::Element && k == ANY_ELEMENT {
                        Some(k.clone())
                    } else {
                        self.resolve(ck, k)
                    };
                    let id = id.ok_or_else(|| {
                        format!(
                            "no {} matches \"{}\"",
                            ck.label(),
                            self.file_table(ck).get(k).map(String::as_str).unwrap_or(k)
                        )
                    })?;
                    out.insert(id, n.clone());
                }
                Ok(Value::Object(out))
            }
            FieldKind::Image => {
                let s = v.as_str().ok_or("expects an asset id")?;
                self.resolve_asset(s).map(Value::String).ok_or_else(|| {
                    format!(
                        "image \"{}\" is not in this project's assets",
                        self.file_names
                            .assets
                            .get(s)
                            .map(String::as_str)
                            .unwrap_or(s)
                    )
                })
            }
            _ => Ok(v.clone()),
        }
    }

    /// A card's visual effect settings in this project's ids. Slots naming
    /// a visual effect the project does not have are dropped; their names
    /// are returned.
    fn remap_visuals(&self, v: &Value) -> (Value, Vec<String>) {
        let Ok(mut cv) = serde_json::from_value::<CardVisuals>(v.clone()) else {
            return (v.clone(), vec![]);
        };
        let mut lost = vec![];
        let mut fix = |slot: &mut VisualSlot| -> bool {
            let Some(e) = slot.effect.clone() else {
                return true;
            };
            match self.resolve(SetupKind::VisualEffect, &e) {
                Some(id) => {
                    slot.effect = Some(id);
                    true
                }
                None => {
                    lost.push(
                        self.file_table(SetupKind::VisualEffect)
                            .get(&e)
                            .cloned()
                            .unwrap_or(e),
                    );
                    false
                }
            }
        };
        for s in [&mut cv.played, &mut cv.destroyed] {
            if let Some(slot) = s {
                if !fix(slot) {
                    *s = None;
                }
            }
        }
        cv.abilities.retain(|_, slot| fix(slot));
        cv.actions.retain(|_, slot| fix(slot));
        (serde_json::to_value(cv).unwrap_or_default(), lost)
    }

    /// Living artwork with this project's pictures. How many it lacks is
    /// returned as something to name.
    fn remap_living(&self, v: &Value) -> (Value, Option<String>) {
        let (v, lost) = living::map_assets(v, |t| self.resolve_asset(t));
        let lost = (lost > 0).then(|| {
            format!(
                "{lost} living artwork layer{}",
                if lost == 1 { "" } else { "s" }
            )
        });
        (v, lost)
    }

    /// Leader stats in this project's terms: resources and deck rule
    /// filters by id. Resources and rules naming things the project does
    /// not have are dropped; what was dropped is returned.
    /// Translate a back side's card type, template and values into this
    /// project's ids. Things this project lacks are left out and named.
    fn remap_back(&self, v: &Value, front_type_id: &str) -> (Value, Vec<String>) {
        let Ok(mut b) = serde_json::from_value::<super::back::CardBack>(v.clone()) else {
            return (v.clone(), vec![]);
        };
        let mut lost = vec![];
        let named = |kind: SetupKind, token: &str| -> String {
            self.file_table(kind)
                .get(token)
                .cloned()
                .unwrap_or_else(|| token.to_string())
        };
        if let Some(t) = b.card_type_id.take() {
            match self.resolve(SetupKind::CardType, &t) {
                Some(id) => b.card_type_id = Some(id),
                None => lost.push(format!("card type {}", named(SetupKind::CardType, &t))),
            }
        }
        if let Some(t) = b.template_id.take() {
            match self.resolve(SetupKind::Template, &t) {
                Some(id) => b.template_id = Some(id),
                None => lost.push(format!("template {}", named(SetupKind::Template, &t))),
            }
            // Pinned again to this project's latest version on save.
            b.template_version = None;
        }
        let ty = self.state.card_type(b.type_id(front_type_id));
        let mut values = Map::new();
        for (k, v) in std::mem::take(&mut b.values) {
            if k == CARD_AUTO_TEXT_KEY {
                values.insert(k, v);
                continue;
            }
            if k == CARD_LIVING_KEY {
                let (v, gone) = self.remap_living(&v);
                values.insert(k, v);
                lost.extend(gone);
                continue;
            }
            match ty.and_then(|t| t.fields.iter().find(|f| f.id == k)) {
                Some(f) => match self.remap_json(f, &v) {
                    Ok(v) => {
                        values.insert(k, v);
                    }
                    Err(e) => lost.push(format!("{}: {e}", f.label)),
                },
                None => lost.push(format!("field \"{k}\"")),
            }
        }
        b.values = values;
        (serde_json::to_value(b).unwrap_or_default(), lost)
    }

    /// A card's versions in this project's ids. What the project does not
    /// have is left out and named.
    fn remap_versions(&self, v: &Value, type_id: &str) -> (Value, Vec<String>) {
        let Ok(mut all) = serde_json::from_value::<Vec<super::versions::CardVersion>>(v.clone())
        else {
            return (v.clone(), vec![]);
        };
        let mut lost = vec![];
        for x in &mut all {
            if let Some(t) = x.template_id.take() {
                x.template_id = self.resolve(SetupKind::Template, &t);
                if x.template_id.is_none() {
                    let name = self.file_table(SetupKind::Template).get(&t).unwrap_or(&t);
                    lost.push(format!("{}: template {name}", x.name));
                }
            }
            // Pinned again to this project's latest version on save.
            x.template_version = None;
            let fields = self.state.card_type(type_id).map(|t| &t.fields);
            for (k, v) in std::mem::take(&mut x.values) {
                if k == CARD_LIVING_KEY {
                    let (v, gone) = self.remap_living(&v);
                    x.values.insert(k, v);
                    lost.extend(gone.map(|g| format!("{}: {g}", x.name)));
                    continue;
                }
                let Some(f) = fields.and_then(|l| l.iter().find(|f| f.id == k)) else {
                    lost.push(format!("{}: field \"{k}\"", x.name));
                    continue;
                };
                match self.remap_json(f, &v) {
                    Ok(v) => {
                        x.values.insert(k, v);
                    }
                    Err(e) => lost.push(format!("{}: {}: {e}", x.name, f.label)),
                }
            }
        }
        (serde_json::to_value(all).unwrap_or_default(), lost)
    }

    fn remap_leader(&self, v: &Value) -> (Value, Vec<String>) {
        let Ok(mut ls) = serde_json::from_value::<LeaderStats>(v.clone()) else {
            return (v.clone(), vec![]);
        };
        let mut lost = vec![];
        let named = |kind: SetupKind, token: &str| -> String {
            self.file_table(kind)
                .get(token)
                .cloned()
                .unwrap_or_else(|| token.to_string())
        };
        ls.resources = std::mem::take(&mut ls.resources)
            .into_iter()
            .filter_map(|(k, r)| match self.resolve(SetupKind::Resource, &k) {
                Some(id) => Some((id, r)),
                None => {
                    lost.push(named(SetupKind::Resource, &k));
                    None
                }
            })
            .collect();
        ls.secondary_card_type_ids = std::mem::take(&mut ls.secondary_card_type_ids)
            .into_iter()
            .filter_map(|t| match self.resolve(SetupKind::CardType, &t) {
                Some(id) => Some(id),
                None => {
                    lost.push(named(SetupKind::CardType, &t));
                    None
                }
            })
            .collect();
        let mut keep = |d: &mut DeckRule| -> bool {
            let name = d.name.clone();
            for f in d.filters_mut() {
                for (slot, kind) in [
                    (&mut f.card_type_id, SetupKind::CardType),
                    (&mut f.element_id, SetupKind::Element),
                    (&mut f.keyword_id, SetupKind::Keyword),
                    (&mut f.rarity_id, SetupKind::Rarity),
                ] {
                    if let Some(token) = slot.clone() {
                        match self.resolve(kind, &token) {
                            Some(id) => *slot = Some(id),
                            None => {
                                lost.push(format!("deck rule \"{name}\""));
                                return false;
                            }
                        }
                    }
                }
            }
            true
        };
        ls.deck_rules.retain_mut(&mut keep);
        ls.secondary_deck_rules.retain_mut(&mut keep);
        (serde_json::to_value(ls).unwrap_or_default(), lost)
    }

    /// "Rally 2": a keyword name followed by its values, in parameter order.
    fn keyword_with_values(&self, token: &str) -> Option<Value> {
        let words: Vec<&str> = token.split_whitespace().collect();
        for cut in (1..words.len()).rev() {
            let Some(id) = self.resolve(SetupKind::Keyword, &words[..cut].join(" ")) else {
                continue;
            };
            let params = self
                .state
                .keywords
                .iter()
                .find(|(i, _)| i.id == id)
                .map(|(_, d)| d.parameters.clone())
                .unwrap_or_default();
            let rest = &words[cut..];
            if rest.len() > params.len() {
                return None;
            }
            let mut values = Map::new();
            for (p, w) in params.iter().zip(rest) {
                let v = match p.kind {
                    KeywordParamKind::Number => Value::from(w.parse::<i64>().ok()?),
                    _ => Value::String(w.to_string()),
                };
                values.insert(p.key.clone(), v);
            }
            return Some(serde_json::json!({ "id": id, "values": values }));
        }
        None
    }

    /// Parse a CSV cell for a field.
    pub(super) fn parse_cell(&self, field: &FieldDef, cell: &str) -> Result<Option<Value>, String> {
        let cell = cell.trim();
        if cell.is_empty() {
            return Ok(None);
        }
        let parts = |sep: &[char]| -> Vec<String> {
            cell.split(sep)
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect()
        };
        if let Some(kind) = Self::kind_of(field) {
            let many = matches!(field.kind, FieldKind::Keywords | FieldKind::Requirements)
                || field.multiple;
            let tokens = if many {
                parts(&[';'])
            } else {
                vec![cell.to_string()]
            };
            let ids = tokens
                .iter()
                .map(|t| match self.resolve(kind, t) {
                    Some(id) => Ok(Value::String(id)),
                    None if kind == SetupKind::Keyword => self
                        .keyword_with_values(t)
                        .ok_or_else(|| format!("no keyword named \"{t}\"")),
                    None => Err(format!("no {} named \"{t}\"", kind.label())),
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Some(if many {
                Value::Array(ids)
            } else {
                ids[0].clone()
            }));
        }
        Ok(Some(match field.kind {
            FieldKind::Text | FieldKind::LongText => Value::String(cell.to_string()),
            FieldKind::Number if cell.trim().eq_ignore_ascii_case(X_VALUE) => Value::from(X_VALUE),
            FieldKind::Number => {
                let n: f64 = cell
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| format!("\"{cell}\" is not a number"))?;
                if n.fract() == 0.0 && n.abs() < 9e15 {
                    Value::from(n as i64)
                } else {
                    Value::from(n)
                }
            }
            FieldKind::Boolean => match cell.to_lowercase().as_str() {
                "yes" | "y" | "true" | "1" | "x" => Value::Bool(true),
                "no" | "n" | "false" | "0" => Value::Bool(false),
                _ => return Err(format!("\"{cell}\" is not yes or no")),
            },
            FieldKind::Choice => {
                let find = |t: &str| {
                    field
                        .options
                        .iter()
                        .find(|o| o.eq_ignore_ascii_case(t))
                        .cloned()
                        .ok_or_else(|| {
                            format!("\"{t}\" is not one of: {}", field.options.join(", "))
                        })
                };
                if field.multiple {
                    Value::Array(
                        parts(&[';'])
                            .iter()
                            .map(|t| find(t).map(Value::String))
                            .collect::<Result<_, _>>()?,
                    )
                } else {
                    Value::String(find(cell)?)
                }
            }
            FieldKind::Tags => {
                Value::Array(parts(&[';', ',']).into_iter().map(Value::String).collect())
            }
            FieldKind::Image => Value::String(
                self.resolve_asset(cell)
                    .ok_or_else(|| format!("image \"{cell}\" is not in this project's assets"))?,
            ),
            FieldKind::Cost | FieldKind::ElementCost => {
                let elemental = field.kind == FieldKind::ElementCost;
                let resources = self.items(SetupKind::Resource);
                let mut out = Map::new();
                for part in parts(&[';', ',']) {
                    let (num, rest): (String, String) = {
                        let tokens: Vec<&str> = part.split_whitespace().collect();
                        match tokens.iter().position(|t| {
                            t.parse::<i64>().is_ok() || t.eq_ignore_ascii_case(X_VALUE)
                        }) {
                            Some(i) => (
                                tokens[i].to_string(),
                                tokens
                                    .iter()
                                    .enumerate()
                                    .filter(|(j, _)| *j != i)
                                    .map(|(_, t)| *t)
                                    .collect::<Vec<_>>()
                                    .join(" "),
                            ),
                            None => return Err(format!("cost \"{part}\" needs a whole number")),
                        }
                    };
                    let amount: Value = if num.eq_ignore_ascii_case(X_VALUE) {
                        Value::from(X_VALUE)
                    } else {
                        Value::from(num.parse::<i64>().unwrap_or(0))
                    };
                    let id = if elemental {
                        if rest.is_empty() || rest.eq_ignore_ascii_case(ANY_ELEMENT) {
                            ANY_ELEMENT.to_string()
                        } else {
                            self.resolve(SetupKind::Element, &rest)
                                .ok_or_else(|| format!("no element named \"{rest}\""))?
                        }
                    } else if rest.is_empty() {
                        if resources.len() == 1 {
                            resources[0].0.to_string()
                        } else {
                            return Err(format!(
                                "cost \"{part}\" must name a resource, e.g. \"{num} Energy\""
                            ));
                        }
                    } else {
                        self.resolve(SetupKind::Resource, &rest)
                            .ok_or_else(|| format!("no resource named \"{rest}\""))?
                    };
                    out.insert(id, amount);
                }
                Value::Object(out)
            }
            FieldKind::Abilities => serde_json::from_str::<Value>(cell)
                .map_err(|e| format!("abilities must be written as JSON: {e}"))?,
            FieldKind::XValue => serde_json::from_str::<Value>(cell)
                .map_err(|e| format!("an X rule must be written as JSON: {e}"))?,
            _ => unreachable!("reference kinds handled above"),
        }))
    }
}

pub(super) fn read_bytes(path: &Path) -> CoreResult<Vec<u8>> {
    let meta = std::fs::metadata(path).at(path)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(CoreError::Validation(
            "the file is larger than 50 MB".into(),
        ));
    }
    std::fs::read(path).at(path)
}

fn parse_json(bytes: &[u8], path: &Path) -> CoreResult<(Vec<Incoming>, NameTable)> {
    let f: CardsFile = serde_json::from_slice(bytes).map_err(|e| CoreError::Json {
        path: path.into(),
        message: e.to_string(),
    })?;
    if f.format != FORMAT {
        return Err(CoreError::Validation(format!(
            "this is not a Homebrew card file (format \"{}\")",
            f.format
        )));
    }
    if f.format_version > FORMAT_VERSION {
        return Err(CoreError::TooNew {
            required: format!("card file format {}", f.format_version),
            current: format!("card file format {FORMAT_VERSION}"),
        });
    }
    if f.cards.len() > MAX_ROWS {
        return Err(CoreError::Validation(format!(
            "a file can hold at most {MAX_ROWS} cards"
        )));
    }
    let incoming = f
        .cards
        .into_iter()
        .enumerate()
        .map(|(i, c)| Incoming {
            row: i + 1,
            id: c.id,
            type_token: if c.card_type_id.is_empty() {
                c.card_type_name.clone()
            } else {
                c.card_type_id.clone()
            },
            name: c.name,
            values: c.values,
            cells: vec![],
            parked: c.parked,
            template: c.template_id,
            layout: c.layout,
        })
        .collect();
    Ok((incoming, f.names))
}

fn parse_csv(bytes: &[u8]) -> CoreResult<Vec<Incoming>> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let mut r = csv::ReaderBuilder::new().flexible(true).from_reader(bytes);
    let headers: Vec<String> = r
        .headers()
        .map_err(|e| CoreError::Validation(format!("could not read the CSV header: {e}")))?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();
    let col = |names: &[&str]| {
        headers
            .iter()
            .position(|h| names.iter().any(|n| h.eq_ignore_ascii_case(n)))
    };
    let name_col = col(&["name"])
        .ok_or_else(|| CoreError::Validation("the CSV needs a \"name\" column".into()))?;
    let type_col = col(&["type", "card type", "card_type"])
        .ok_or_else(|| CoreError::Validation("the CSV needs a \"type\" column".into()))?;
    let id_col = col(&["id"]);
    let mut out = vec![];
    for (i, rec) in r.records().enumerate() {
        if i >= MAX_ROWS {
            return Err(CoreError::Validation(format!(
                "a file can hold at most {MAX_ROWS} cards"
            )));
        }
        let rec = rec.map_err(|e| CoreError::Validation(format!("row {}: {e}", i + 2)))?;
        if rec.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let get = |c: usize| rec.get(c).unwrap_or("").trim().to_string();
        let cells = headers
            .iter()
            .enumerate()
            .filter(|(c, _)| *c != name_col && *c != type_col && Some(*c) != id_col)
            .map(|(c, h)| (h.clone(), get(c)))
            .collect();
        out.push(Incoming {
            row: i + 2,
            id: id_col.map(get).filter(|s| !s.is_empty()),
            type_token: get(type_col),
            name: get(name_col),
            values: Map::new(),
            cells,
            parked: Map::new(),
            template: None,
            layout: Map::new(),
        });
    }
    Ok(out)
}

/// Preview or perform an import of a `.json` or `.csv` card file.
pub fn import(
    project: &Project,
    path: &Path,
    opts: CardImportOptions,
) -> CoreResult<CardImportReport> {
    let bytes = read_bytes(path)?;
    let is_json = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{');
    let (incoming, names, format) = if is_json {
        let (i, n) = parse_json(&bytes, path)?;
        (i, n, "json")
    } else {
        (parse_csv(&bytes)?, NameTable::default(), "csv")
    };

    preview_or_commit(project, opts.commit, |tx| {
        import_tx(tx, incoming, names, format, opts)
    })
}

/// Run an import in a transaction and take it back unless `commit`.
pub(super) fn preview_or_commit(
    project: &Project,
    commit: bool,
    f: impl FnOnce(&Transaction<'_>) -> CoreResult<CardImportReport>,
) -> CoreResult<CardImportReport> {
    let mut result: Option<CardImportReport> = None;
    let outcome = project.db().with_transaction(|tx| {
        result = Some(f(tx)?);
        if commit {
            Ok(())
        } else {
            // Roll the preview back.
            Err(CoreError::Cancelled("preview".into()))
        }
    });
    match (outcome, result) {
        (Ok(()), Some(mut r)) => {
            r.committed = true;
            Ok(r)
        }
        (Err(CoreError::Cancelled(m)), Some(r)) if m == "preview" => Ok(r),
        (Err(e), _) => Err(e),
        (Ok(()), None) => Err(CoreError::Other("import produced no report".into())),
    }
}

fn import_tx(
    tx: &Transaction<'_>,
    incoming: Vec<Incoming>,
    names: NameTable,
    format: &str,
    opts: CardImportOptions,
) -> CoreResult<CardImportReport> {
    let state = State::load_setup(tx)?;
    let resolver = Resolver::new(tx, &state, names)?;
    let mut report = CardImportReport {
        format: format.into(),
        total: incoming.len(),
        ..Default::default()
    };
    let mut ignored_columns: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for inc in incoming {
        let problem = |message: String| RowProblem {
            row: inc.row,
            name: inc.name.clone(),
            message,
        };
        let Some(type_id) = resolver.resolve(SetupKind::CardType, &inc.type_token) else {
            report.problems.push(problem(format!(
                "no card type matches \"{}\"",
                inc.type_token
            )));
            continue;
        };
        let ty = state.card_type(&type_id).expect("resolved type exists");
        let type_name = state
            .name_of(SetupKind::CardType, &type_id)
            .unwrap_or("")
            .to_string();

        // Build values in this project's terms.
        let mut values = Map::new();
        let mut errors = vec![];
        if format == "json" {
            for (k, v) in &inc.values {
                if k == CARD_VISUALS_KEY {
                    let (v, lost) = resolver.remap_visuals(v);
                    if !lost.is_empty() {
                        report.warnings.push(format!(
                            "\"{}\": visual effects not in this project were left out: {}",
                            inc.name,
                            lost.join(", ")
                        ));
                    }
                    values.insert(k.clone(), v);
                    continue;
                }
                if k == CARD_AUTO_TEXT_KEY || k == CARD_KEPT_OUT_KEY {
                    values.insert(k.clone(), v.clone());
                    continue;
                }
                if k == CARD_LIVING_KEY {
                    let (v, lost) = resolver.remap_living(v);
                    if let Some(lost) = lost {
                        report.warnings.push(format!(
                            "\"{}\": pictures not in this project were left out: {lost}",
                            inc.name
                        ));
                    }
                    values.insert(k.clone(), v);
                    continue;
                }
                if k == CARD_BACK_KEY {
                    let (v, lost) = resolver.remap_back(v, &type_id);
                    if !lost.is_empty() {
                        report.warnings.push(format!(
                            "\"{}\": parts of the back side not in this project were left out: {}",
                            inc.name,
                            lost.join(", ")
                        ));
                    }
                    values.insert(k.clone(), v);
                    continue;
                }
                if k == CARD_VERSIONS_KEY {
                    let (v, lost) = resolver.remap_versions(v, &type_id);
                    if !lost.is_empty() {
                        report.warnings.push(format!(
                            "\"{}\": parts of its versions not in this project were left out: {}",
                            inc.name,
                            lost.join(", ")
                        ));
                    }
                    values.insert(k.clone(), v);
                    continue;
                }
                if k == CARD_LEADER_KEY {
                    let (v, lost) = resolver.remap_leader(v);
                    if !lost.is_empty() {
                        report.warnings.push(format!(
                            "\"{}\": leader stats for things not in this project were left out: {}",
                            inc.name,
                            lost.join(", ")
                        ));
                    }
                    values.insert(k.clone(), v);
                    continue;
                }
                match ty.fields.iter().find(|f| &f.id == k) {
                    Some(f) => match resolver.remap_json(f, v) {
                        Ok(v) => {
                            values.insert(k.clone(), v);
                        }
                        Err(e) => errors.push(format!("{}: {e}", f.label)),
                    },
                    None => errors.push(format!("\"{k}\" is not a field of {type_name}")),
                }
            }
        } else {
            for (header, cell) in &inc.cells {
                if header == CARD_VISUALS_KEY {
                    if cell.trim().is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Value>(cell) {
                        Ok(v) => {
                            let (v, lost) = resolver.remap_visuals(&v);
                            if !lost.is_empty() {
                                report.warnings.push(format!(
                                    "\"{}\": visual effects not in this project were left out: {}",
                                    inc.name,
                                    lost.join(", ")
                                ));
                            }
                            values.insert(CARD_VISUALS_KEY.into(), v);
                        }
                        Err(e) => errors.push(format!("visual effects: {e}")),
                    }
                    continue;
                }
                if header == CARD_AUTO_TEXT_KEY {
                    if cell.trim().is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Value>(cell) {
                        Ok(v) => {
                            values.insert(CARD_AUTO_TEXT_KEY.into(), v);
                        }
                        Err(e) => errors.push(format!("text written from the abilities: {e}")),
                    }
                    continue;
                }
                if header == CARD_KEPT_OUT_KEY {
                    // Spreadsheets write TRUE.
                    match cell.trim().to_lowercase().as_str() {
                        "" | "false" => {}
                        "true" => {
                            values.insert(CARD_KEPT_OUT_KEY.into(), Value::Bool(true));
                        }
                        _ => errors.push("kept out of decks: use true or false".into()),
                    }
                    continue;
                }
                if header == CARD_LIVING_KEY {
                    if cell.trim().is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Value>(cell) {
                        Ok(v) => {
                            let (v, lost) = resolver.remap_living(&v);
                            if let Some(lost) = lost {
                                report.warnings.push(format!(
                                    "\"{}\": pictures not in this project were left out: {lost}",
                                    inc.name
                                ));
                            }
                            values.insert(CARD_LIVING_KEY.into(), v);
                        }
                        Err(e) => errors.push(format!("living artwork: {e}")),
                    }
                    continue;
                }
                if header == CARD_BACK_KEY {
                    if cell.trim().is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Value>(cell) {
                        Ok(v) => {
                            let (v, lost) = resolver.remap_back(&v, &type_id);
                            if !lost.is_empty() {
                                report.warnings.push(format!(
                                    "\"{}\": parts of the back side not in this project were left out: {}",
                                    inc.name,
                                    lost.join(", ")
                                ));
                            }
                            values.insert(CARD_BACK_KEY.into(), v);
                        }
                        Err(e) => errors.push(format!("back side: {e}")),
                    }
                    continue;
                }
                if header == CARD_VERSIONS_KEY {
                    if cell.trim().is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Value>(cell) {
                        Ok(v) => {
                            let (v, lost) = resolver.remap_versions(&v, &type_id);
                            if !lost.is_empty() {
                                report.warnings.push(format!(
                                    "\"{}\": parts of its versions not in this project were left out: {}",
                                    inc.name,
                                    lost.join(", ")
                                ));
                            }
                            values.insert(CARD_VERSIONS_KEY.into(), v);
                        }
                        Err(e) => errors.push(format!("versions: {e}")),
                    }
                    continue;
                }
                if header == CARD_LEADER_KEY {
                    if cell.trim().is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<Value>(cell) {
                        Ok(v) => {
                            let (v, lost) = resolver.remap_leader(&v);
                            if !lost.is_empty() {
                                report.warnings.push(format!(
                                    "\"{}\": leader stats for things not in this project were left out: {}",
                                    inc.name,
                                    lost.join(", ")
                                ));
                            }
                            values.insert(CARD_LEADER_KEY.into(), v);
                        }
                        Err(e) => errors.push(format!("leader stats: {e}")),
                    }
                    continue;
                }
                let field = ty
                    .fields
                    .iter()
                    .find(|f| f.id.eq_ignore_ascii_case(header))
                    .or_else(|| {
                        ty.fields
                            .iter()
                            .find(|f| f.label.eq_ignore_ascii_case(header))
                    });
                match field {
                    Some(f) => match resolver.parse_cell(f, cell) {
                        Ok(Some(v)) => {
                            values.insert(f.id.clone(), v);
                        }
                        Ok(None) => {}
                        Err(e) => errors.push(format!("{}: {e}", f.label)),
                    },
                    None if !cell.is_empty() => ignored_columns
                        .entry(header.clone())
                        .or_default()
                        .push(type_name.clone()),
                    None => {}
                }
            }
        }
        if !errors.is_empty() {
            report.problems.push(problem(errors.join("; ")));
            continue;
        }

        let exists = match &inc.id {
            Some(id) => {
                tx.query_row("SELECT count(*) FROM cards WHERE id = ?1", [id], |r| {
                    r.get::<_, i64>(0)
                })? > 0
            }
            None => false,
        };
        let id = match (exists, opts.on_conflict) {
            (true, ConflictPolicy::Skip) => {
                report.skipped.push(inc.name.clone());
                continue;
            }
            (true, ConflictPolicy::Replace) => inc.id.clone(),
            (true, ConflictPolicy::Copy) => None,
            (false, _) => inc.id.clone().filter(|i| uuid::Uuid::parse_str(i).is_ok()),
        };
        if exists && opts.on_conflict == ConflictPolicy::Replace {
            // Replacing a trashed card brings it back.
            tx.execute(
                "UPDATE cards SET deleted_at = NULL WHERE id = ?1",
                [id.as_deref().unwrap_or("")],
            )?;
        }
        // A template the project does not have falls back to the type default.
        let template = match &inc.template {
            Some(t) => match resolver.resolve(SetupKind::Template, t) {
                Some(id) => Some(Some(id)),
                None => {
                    report.warnings.push(format!("\"{}\": template {t} is not in this project; the card type's default is used", inc.name));
                    Some(None)
                }
            },
            None if format == "json" => Some(None),
            None => None,
        };
        let input = CardInput {
            id: id.clone(),
            card_type_id: type_id.clone(),
            name: inc.name.clone(),
            values,
            parked: None,
            template_id: template,
            layout: (format == "json").then(|| inc.layout.clone()),
        };
        tx.execute_batch("SAVEPOINT import_card")?;
        // `demo = true` lets a new card keep the id from the file; the demo flag is cleared below.
        match cards::save_with_state(tx, &state, input, !exists && id.is_some()) {
            Ok(card) => {
                tx.execute("UPDATE cards SET is_demo = 0 WHERE id = ?1", [&card.id])?;
                if format == "json" && !inc.parked.is_empty() {
                    let mut parked = card.parked.clone();
                    parked.extend(inc.parked.clone());
                    tx.execute(
                        "UPDATE cards SET parked = ?2 WHERE id = ?1",
                        rusqlite::params![card.id, Value::Object(parked).to_string()],
                    )?;
                }
                tx.execute_batch("RELEASE import_card")?;
                if exists && opts.on_conflict == ConflictPolicy::Replace {
                    report.replaced += 1;
                } else {
                    report.added += 1;
                }
            }
            Err(e) => {
                tx.execute_batch("ROLLBACK TO import_card; RELEASE import_card")?;
                report.problems.push(problem(
                    e.to_string()
                        .trim_start_matches("validation failed: ")
                        .to_string(),
                ));
            }
        }
    }
    for (col, mut types) in ignored_columns {
        types.sort();
        types.dedup();
        report.warnings.push(format!(
            "column \"{col}\" was ignored for {} (no such field)",
            types.join(", ")
        ));
    }
    crate::db::Database::audit(
        tx,
        "cards.import",
        format,
        &serde_json::json!({ "added": report.added, "replaced": report.replaced, "problems": report.problems.len(), "commit": opts.commit }),
    )?;
    Ok(report)
}

/// A cost amount as text: a number, or X.
pub(crate) fn amount_text(n: &Value) -> String {
    n.as_str()
        .map(String::from)
        .unwrap_or_else(|| n.to_string())
}
