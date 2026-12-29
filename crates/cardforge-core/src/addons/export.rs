//! Export a project's game setup as an addon (addons milestone 3).
//!
//! The author picks items; everything they reference is added automatically
//! (found with [`refs::collect`], the same function the editors use for
//! delete checks). Items get stable keys that are stored in the project, so
//! the next export of the same addon keeps them. Assets and custom effects
//! the chosen items use are packed too; items that came from another
//! installed addon become a dependency on it unless the author copies them.
//!
//! Before anything is written, the package is read back with the normal
//! reader and checked like any addon someone downloads, which includes an
//! install into an empty in-memory project. Only a package that passes is
//! written, and an existing file is never overwritten.

use super::content::{
    content_key, CardsFile, ContentCard, ContentItem, SetupFile, CARDS_FORMAT, SETUP_FORMAT,
};
use super::demo::DEMO_ADDON_ID;
use super::manifest::{AddonType, Dependency};
use super::{inspect_package, package, AddonReport, AddonStatus};
use crate::db::Database;
use crate::effects::usage;
use crate::error::{CoreError, CoreResult};
use crate::extensions::manifest::valid_effect_id;
use crate::extensions::{EffectSource, Registry, MANIFEST_FILE as EFFECT_MANIFEST};
use crate::fsutil::{atomic_write, now_iso};
use crate::project::{Project, APP_VERSION};
use crate::scripting::{Sandbox, API_VERSION};
use crate::setup::model::SetupKind;
use crate::setup::refs::{self, kind_code, State, Target};
use crate::setup::unlocks::BonusCode;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};

/// What the author writes about the addon.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportDetails {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(rename = "type")]
    pub kind: AddonType,
    pub author: String,
    pub description: String,
    pub license: String,
    pub tags: Vec<String>,
}

impl Default for ExportDetails {
    fn default() -> Self {
        ExportDetails {
            id: String::new(),
            name: String::new(),
            version: "1.0.0".into(),
            kind: AddonType::Game,
            author: String::new(),
            description: String::new(),
            license: String::new(),
            tags: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub kind: SetupKind,
    pub id: String,
}

/// The author's choices.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportRequest {
    pub details: ExportDetails,
    /// Items the author picked; what they reference is added automatically.
    pub items: Vec<ItemRef>,
    pub include_rules: bool,
    /// Ids of cards to include as sample cards.
    pub cards: Vec<String>,
    /// Copy items that came from other installed addons instead of depending on them.
    pub copy_dependencies: bool,
    /// A game for players: its bonus codes cannot be read in the file.
    #[serde(skip)]
    pub for_players: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedItem {
    pub kind: SetupKind,
    pub id: String,
    pub name: String,
    /// The item key in the addon (for a dependency: `addon:key`).
    pub key: String,
    /// Picked by the author (false: added because something needs it).
    pub chosen: bool,
    /// What needs it, in words, when it was added automatically.
    pub needed_by: Vec<String>,
    /// Set when the item stays in another addon, which becomes a dependency.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedCard {
    pub id: String,
    pub name: String,
    pub key: String,
    /// Why a card that was not chosen is included (an ability names it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needed_by: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedAsset {
    pub id: String,
    /// Path inside the package, e.g. `assets/icons/fire.png`.
    pub path: String,
    pub needed_by: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedEffect {
    pub id: String,
    pub name: Option<String>,
    pub version: Option<String>,
    /// Packed into the addon (false: it comes with CardForge).
    pub bundled: bool,
    pub used_by: Vec<String>,
}

/// Everything an export would contain, and what stops it.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    pub items: Vec<PlannedItem>,
    pub cards: Vec<PlannedCard>,
    pub assets: Vec<PlannedAsset>,
    pub effects: Vec<PlannedEffect>,
    pub dependencies: Vec<Dependency>,
    pub rules: bool,
    /// Zones and phases a pack uses that the target project must have.
    pub requires_zones: Vec<String>,
    pub requires_phases: Vec<String>,
    /// Version of the last export of this addon from this project.
    pub previous_version: Option<String>,
    pub suggested_version: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// What the export screen starts with.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDefaults {
    pub request: ExportRequest,
    /// True once this project has exported an addon; its id can no longer change.
    pub exported_before: bool,
    pub previous_version: Option<String>,
    pub last_exported_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: PathBuf,
    pub plan: ExportPlan,
    /// The check of the written package, as anyone installing it will see it.
    pub report: AddonReport,
}

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.truncate(40);
    out.trim_end_matches('-').to_string()
}

/// The stored data of a holder in the export walk, and how to name it.
fn holder_data(state: &State, kind: &str, id: &str) -> (Option<Value>, String) {
    if kind == "rules" {
        return (
            serde_json::to_value(&state.rules).ok(),
            "the game rules".into(),
        );
    }
    if kind == "card" {
        return match state.cards.iter().find(|c| c.id == id) {
            Some(c) => (
                Some(Value::Object(c.values.clone())),
                format!("card \"{}\"", c.name),
            ),
            None => (None, String::new()),
        };
    }
    let Some(k) = kind_of(kind) else {
        return (None, String::new());
    };
    let item = match k {
        SetupKind::CardType => state.card_types.iter().map(|(i, _)| i).find(|i| i.id == id),
        SetupKind::Element => state.elements.iter().map(|(i, _)| i).find(|i| i.id == id),
        SetupKind::Resource => state.resources.iter().map(|(i, _)| i).find(|i| i.id == id),
        SetupKind::Keyword => state.keywords.iter().map(|(i, _)| i).find(|i| i.id == id),
        SetupKind::Requirement => state
            .requirements
            .iter()
            .map(|(i, _)| i)
            .find(|i| i.id == id),
        SetupKind::Rarity => state.rarities.iter().map(|(i, _)| i).find(|i| i.id == id),
        SetupKind::Template => state.templates.iter().map(|(i, _)| i).find(|i| i.id == id),
        SetupKind::VisualEffect => state
            .visual_effects
            .iter()
            .map(|(i, _)| i)
            .find(|i| i.id == id),
        SetupKind::AiOpponent => state
            .ai_opponents
            .iter()
            .map(|(i, _)| i)
            .find(|i| i.id == id),
        SetupKind::CardSet => state.card_sets.iter().map(|(i, _)| i).find(|i| i.id == id),
        SetupKind::Scenario => state.scenarios.iter().map(|(i, _)| i).find(|i| i.id == id),
    };
    match item {
        Some(i) => (
            Some(i.data.clone()),
            format!("{} \"{}\"", k.label(), i.name),
        ),
        None => (None, String::new()),
    }
}

fn kind_of(code: &str) -> Option<SetupKind> {
    SetupKind::ALL.into_iter().find(|k| kind_code(*k) == code)
}

/// Kind part of an item key: `cardtype`, `element`, ... (as the demo uses).
fn key_kind(kind: SetupKind) -> String {
    kind_code(kind).to_lowercase()
}

struct Previous {
    id: String,
    details: ExportDetails,
    version: String,
    exported_at: String,
    /// (kind code, item id) -> (key, in the last export)
    keys: HashMap<(String, String), (String, bool)>,
}

fn previous(conn: &Connection) -> CoreResult<Option<Previous>> {
    let row: Option<(String, String, String, String)> = conn
        .query_row(
            "SELECT id, details, last_version, exported_at FROM addon_exports ORDER BY exported_at DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((id, details, version, exported_at)) = row else {
        return Ok(None);
    };
    let mut details: ExportDetails = serde_json::from_str(&details).unwrap_or_default();
    details.id = id.clone();
    details.version = version.clone();
    let mut keys = HashMap::new();
    let mut st = conn.prepare(
        "SELECT kind, item_id, item_key, exported FROM addon_export_keys WHERE addon_id = ?1",
    )?;
    let rows = st.query_map([&id], |r| {
        Ok((
            (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
            (r.get::<_, String>(2)?, r.get::<_, i64>(3)? != 0),
        ))
    })?;
    for r in rows {
        let (k, v) = r?;
        keys.insert(k, v);
    }
    Ok(Some(Previous {
        id,
        details,
        version,
        exported_at,
        keys,
    }))
}

fn bump(v: &str, part: usize) -> String {
    match semver::Version::parse(v) {
        Ok(mut s) => {
            match part {
                0 => {
                    s.major += 1;
                    s.minor = 0;
                    s.patch = 0;
                }
                1 => {
                    s.minor += 1;
                    s.patch = 0;
                }
                _ => s.patch += 1,
            }
            s.pre = semver::Prerelease::EMPTY;
            s.build = semver::BuildMetadata::EMPTY;
            s.to_string()
        }
        Err(_) => "1.0.0".into(),
    }
}

/// The export screen's starting point: the last export's details and
/// selection, or every setup item and a suggested id for a first export.
pub fn defaults(project: &Project) -> CoreResult<ExportDefaults> {
    let conn = project.db().conn();
    let state = State::load(&conn)?;
    let all_items: Vec<ItemRef> = SetupKind::ALL
        .into_iter()
        // A scenario is of use only with the cards it places: picked by hand.
        .filter(|k| *k != SetupKind::Scenario)
        .flat_map(|k| {
            items_of(&state, k)
                .into_iter()
                .map(move |(id, _)| ItemRef { kind: k, id })
        })
        .collect();
    let rules_configured = crate::setup::ready::rules_to_play(&conn)?.is_some();
    match previous(&conn)? {
        Some(prev) => {
            let mut items = vec![];
            let mut cards = vec![];
            for ((kind, id), (_, exported)) in &prev.keys {
                if !exported {
                    continue;
                }
                if kind == "card" {
                    if state
                        .cards
                        .iter()
                        .any(|c| &c.id == id && c.deleted_at.is_none())
                    {
                        cards.push(id.clone());
                    }
                } else if let Some(k) = kind_of(kind) {
                    if state.exists(k, id) {
                        items.push(ItemRef {
                            kind: k,
                            id: id.clone(),
                        });
                    }
                }
            }
            items.sort();
            cards.sort();
            let mut details = prev.details.clone();
            details.version = bump(&prev.version, 2);
            Ok(ExportDefaults {
                request: ExportRequest {
                    include_rules: rules_configured && details.kind == AddonType::Game,
                    details,
                    items,
                    cards,
                    copy_dependencies: false,
                    for_players: false,
                },
                exported_before: true,
                previous_version: Some(prev.version),
                last_exported_at: Some(prev.exported_at),
            })
        }
        None => {
            let name = project.manifest().name.clone();
            let base = slug(&name);
            let details = ExportDetails {
                id: format!(
                    "me.{}",
                    if base.is_empty() {
                        "my-game".into()
                    } else {
                        base
                    }
                ),
                name,
                description: project.manifest().description.clone(),
                ..Default::default()
            };
            Ok(ExportDefaults {
                request: ExportRequest {
                    details,
                    items: all_items,
                    include_rules: rules_configured,
                    cards: vec![],
                    copy_dependencies: false,
                    for_players: false,
                },
                exported_before: false,
                previous_version: None,
                last_exported_at: None,
            })
        }
    }
}

pub(crate) fn items_of(state: &State, kind: SetupKind) -> Vec<(String, String)> {
    let pick =
        |v: Vec<(&String, &String)>| v.into_iter().map(|(a, b)| (a.clone(), b.clone())).collect();
    match kind {
        SetupKind::CardType => pick(
            state
                .card_types
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::Element => pick(
            state
                .elements
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::Resource => pick(
            state
                .resources
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::Keyword => pick(
            state
                .keywords
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::Requirement => pick(
            state
                .requirements
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::Rarity => pick(
            state
                .rarities
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::Template => pick(
            state
                .templates
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::VisualEffect => pick(
            state
                .visual_effects
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::AiOpponent => pick(
            state
                .ai_opponents
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::CardSet => pick(
            state
                .card_sets
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
        SetupKind::Scenario => pick(
            state
                .scenarios
                .iter()
                .map(|(i, _)| (&i.id, &i.name))
                .collect(),
        ),
    }
}

/// The package files of a planned export.
struct Built {
    files: Vec<(String, Vec<u8>)>,
    /// (kind code, item id, key) for every item and card in the package.
    keys: Vec<(String, String, String)>,
}

/// Work out what an export of these choices contains, without writing anything.
pub fn plan(project: &Project, registry: &Registry, req: &ExportRequest) -> CoreResult<ExportPlan> {
    Ok(build(project, registry, req)?.0)
}

fn build(
    project: &Project,
    registry: &Registry,
    req: &ExportRequest,
) -> CoreResult<(ExportPlan, Option<Built>)> {
    let conn = project.db().conn();
    let state = State::load(&conn)?;
    let all_refs = refs::collect(&state);
    let mut plan = ExportPlan {
        rules: req.include_rules,
        ..Default::default()
    };
    let d = &req.details;

    // The addon id is fixed after the first export.
    let prev = previous(&conn)?;
    if let Some(p) = &prev {
        if p.id != d.id {
            plan.errors.push(format!(
                "this project exports the addon \"{}\"; its id cannot change, so people who installed it can update",
                p.id
            ));
        }
    }
    if !valid_effect_id(&d.id) {
        plan.errors.push(format!(
            "the id \"{}\" must look like author.addon-name: lowercase letters, digits and hyphens, with at least one dot",
            d.id
        ));
    }
    if d.id.starts_with("cardforge.") {
        plan.errors
            .push("ids starting with \"cardforge.\" are reserved for Homebrew's own addons".into());
    }
    let namespace = d.id.split('.').next().unwrap_or_default().to_string();

    // Items that came from other installed addons.
    let mut owned: HashMap<(String, String), (String, String, String)> = HashMap::new();
    {
        let mut st = conn.prepare(
            "SELECT i.kind, i.item_id, i.item_key, a.id, a.version FROM addon_items i JOIN addons a ON a.id = i.addon_id
             WHERE a.id <> ?1 AND a.id <> ?2",
        )?;
        let rows = st.query_map(params![d.id, DEMO_ADDON_ID], |r| {
            Ok((
                (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
                (
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ),
            ))
        })?;
        for r in rows {
            let (k, v) = r?;
            owned.insert(k, v);
        }
    }

    // Refs by holder.
    let mut by_source: HashMap<(String, String), Vec<&refs::Ref>> = HashMap::new();
    for r in &all_refs {
        by_source
            .entry((r.from.source_kind.clone(), r.from.source_id.clone()))
            .or_default()
            .push(r);
    }

    let name_of = |kind: SetupKind, id: &str| state.name_of(kind, id).map(str::to_string);
    let mut included: BTreeMap<(String, String), PlannedItem> = BTreeMap::new();
    let mut deps_used: BTreeMap<(String, String), (String, String, String)> = BTreeMap::new();
    let mut assets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut zones = BTreeSet::new();
    let mut phases = BTreeSet::new();
    let mut queue: VecDeque<(String, String)> = VecDeque::new();

    for it in &req.items {
        let code = kind_code(it.kind).to_string();
        let Some(name) = name_of(it.kind, &it.id) else {
            plan.errors.push(format!(
                "the {} with id {} no longer exists",
                it.kind.label().to_lowercase(),
                it.id
            ));
            continue;
        };
        if let Some(dep) = owned
            .get(&(code.clone(), it.id.clone()))
            .filter(|_| !req.copy_dependencies)
        {
            deps_used.insert((code, it.id.clone()), dep.clone());
            continue;
        }
        included
            .entry((code.clone(), it.id.clone()))
            .or_insert(PlannedItem {
                kind: it.kind,
                id: it.id.clone(),
                name,
                key: String::new(),
                chosen: true,
                needed_by: vec![],
                dependency: None,
            });
        queue.push_back((code, it.id.clone()));
    }
    let mut cards = vec![];
    let mut seen_cards = HashSet::new();
    for id in &req.cards {
        match state
            .cards
            .iter()
            .find(|c| &c.id == id && c.deleted_at.is_none())
        {
            Some(c) if seen_cards.insert(id.clone()) => {
                cards.push(c);
                queue.push_back(("card".into(), id.clone()));
            }
            Some(_) => {}
            None => plan
                .errors
                .push(format!("the card with id {id} no longer exists")),
        }
    }
    if req.include_rules {
        if crate::setup::ready::rules_to_play(&conn)?.is_none() {
            plan.errors
                .push("this project has no game rules yet, so they cannot be included".into());
        }
        queue.push_back(("rules".into(), "rules".into()));
    }

    // Cards that included data names (for example the token a "create a
    // token" ability makes) come too; they are not references in
    // `setup::refs`, so they are found by their ids.
    let card_ids: HashSet<String> = state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| c.id.clone())
        .collect();
    let mut card_needed: HashMap<String, Vec<String>> = HashMap::new();
    let mut card_deps: Vec<(String, (String, String, String))> = vec![];

    while let Some(src) = queue.pop_front() {
        let (data, holder) = holder_data(&state, &src.0, &src.1);
        let mut named = BTreeSet::new();
        if let Some(v) = &data {
            super::content::named_in(v, &card_ids, &mut named);
        }
        for id in named {
            if id == src.1 && src.0 == "card" {
                continue;
            }
            if let Some(dep) = owned
                .get(&("card".to_string(), id.clone()))
                .filter(|_| !req.copy_dependencies)
            {
                card_deps.push((id, dep.clone()));
                continue;
            }
            if seen_cards.insert(id.clone()) {
                if let Some(c) = state.cards.iter().find(|c| c.id == id) {
                    cards.push(c);
                    queue.push_back(("card".into(), id.clone()));
                }
            }
            if !req.cards.contains(&id) {
                let w = card_needed.entry(id).or_default();
                if !w.contains(&holder) {
                    w.push(holder.clone());
                }
            }
        }
        for r in by_source.get(&src).into_iter().flatten() {
            if !r.from.blocking {
                continue;
            }
            match &r.target {
                Target::Item(kind, id) => {
                    let code = kind_code(*kind).to_string();
                    let k = (code.clone(), id.clone());
                    if let Some(dep) = owned.get(&k).filter(|_| !req.copy_dependencies) {
                        deps_used.insert(k, dep.clone());
                        continue;
                    }
                    let why = r.from.describe();
                    match included.get_mut(&k) {
                        Some(p) => {
                            if !p.chosen && !p.needed_by.contains(&why) {
                                p.needed_by.push(why);
                            }
                        }
                        None => {
                            let Some(name) = name_of(*kind, id) else {
                                continue;
                            };
                            included.insert(
                                k.clone(),
                                PlannedItem {
                                    kind: *kind,
                                    id: id.clone(),
                                    name,
                                    key: String::new(),
                                    chosen: false,
                                    needed_by: vec![why],
                                    dependency: None,
                                },
                            );
                            queue.push_back(k);
                        }
                    }
                }
                Target::Asset(a) => {
                    assets
                        .entry(a.clone())
                        .or_default()
                        .insert(r.from.describe());
                }
                Target::Zone(z) if !req.include_rules => {
                    zones.insert(z.clone());
                }
                Target::Phase(p) if !req.include_rules => {
                    phases.insert(p.clone());
                }
                Target::State(id, _) if !req.include_rules => plan.errors.push(format!(
                    "{} uses the match state \"{id}\", which is part of the game rules: include them, or leave it out",
                    r.from.describe()
                )),
                _ => {}
            }
        }
    }

    if d.kind == AddonType::Game && !req.include_rules {
        plan.errors.push(
            "a game addon brings its game rules: include them, or export a content pack instead"
                .into(),
        );
    }
    if d.kind == AddonType::Pack && req.include_rules {
        plan.errors.push(
            "a content pack cannot bring game rules; export a game addon to include them".into(),
        );
    }
    if included.is_empty() && cards.is_empty() && !req.include_rules {
        plan.errors
            .push("choose at least one item to export".into());
    }
    plan.requires_zones = zones.into_iter().collect();
    plan.requires_phases = phases.into_iter().collect();

    // Keys: reuse earlier ones, make new ones unique.
    let prev_keys = prev
        .as_ref()
        .filter(|p| p.id == d.id)
        .map(|p| p.keys.clone())
        .unwrap_or_default();
    let mut taken: HashSet<String> = prev_keys.values().map(|(k, _)| k.clone()).collect();
    let new_key = |kind: &str, name: &str, taken: &mut HashSet<String>| {
        let base = format!("{kind}.{}", {
            let s = slug(name);
            if s.is_empty() {
                "item".to_string()
            } else {
                s
            }
        });
        let mut key = base.clone();
        let mut n = 2;
        while taken.contains(&key) {
            key = format!("{base}-{n}");
            n += 1;
        }
        taken.insert(key.clone());
        key
    };
    for ((code, id), p) in included.iter_mut() {
        p.key = match prev_keys.get(&(code.clone(), id.clone())) {
            Some((k, _)) => k.clone(),
            None => new_key(&key_kind(p.kind), &p.name, &mut taken),
        };
    }
    for c in &cards {
        let key = match prev_keys.get(&("card".to_string(), c.id.clone())) {
            Some((k, _)) => k.clone(),
            None => new_key("card", &c.name, &mut taken),
        };
        plan.cards.push(PlannedCard {
            id: c.id.clone(),
            name: c.name.clone(),
            key,
            needed_by: card_needed.get(&c.id).cloned().unwrap_or_default(),
        });
    }

    // Dependencies.
    let mut dependencies: BTreeMap<String, String> = BTreeMap::new();
    let mut map: HashMap<String, String> = HashMap::new();
    for ((code, id), (key, addon, version)) in &deps_used {
        dependencies
            .entry(addon.clone())
            .or_insert_with(|| format!("^{version}"));
        map.insert(id.clone(), format!("{addon}:{key}"));
        if let Some(kind) = kind_of(code) {
            plan.items.push(PlannedItem {
                kind,
                id: id.clone(),
                name: name_of(kind, id).unwrap_or_default(),
                key: format!("{addon}:{key}"),
                chosen: req.items.iter().any(|i| &i.id == id),
                needed_by: vec![],
                dependency: Some(addon.clone()),
            });
        }
    }
    plan.dependencies = dependencies
        .into_iter()
        .map(|(id, version)| Dependency {
            id,
            version,
            optional: false,
        })
        .collect();
    for p in included.values() {
        map.insert(p.id.clone(), p.key.clone());
    }
    for c in &plan.cards {
        map.insert(c.id.clone(), c.key.clone());
    }
    for (id, (key, addon, version)) in &card_deps {
        map.insert(id.clone(), format!("{addon}:{key}"));
        if !plan.dependencies.iter().any(|d| &d.id == addon) {
            plan.dependencies.push(Dependency {
                id: addon.clone(),
                version: format!("^{version}"),
                optional: false,
            });
        }
    }

    // Assets.
    let mut asset_files: Vec<(String, PathBuf)> = vec![];
    let mut used_paths: HashSet<String> = HashSet::new();
    for (id, needed) in &assets {
        let row: Option<(String, String, String)> = conn
            .query_row(
                "SELECT kind, relative_path, mime FROM assets WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((kind, rel, mime)) = row else {
            plan.errors.push(format!(
                "an image used by {} is missing from the project",
                needed.iter().next().cloned().unwrap_or_default()
            ));
            continue;
        };
        let file = Path::new(&rel)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("asset");
        let (stem, ext) = match file.rsplit_once('.') {
            Some((s, e)) => (s.to_string(), format!(".{}", e.to_lowercase())),
            None => (file.to_string(), String::new()),
        };
        let stem = {
            let s = slug(&stem);
            if s.is_empty() {
                "asset".to_string()
            } else {
                s
            }
        };
        // Packages have no "other" folder: such a file goes with its type.
        let kind = match kind.as_str() {
            "other" if mime.starts_with("font/") => "fonts".to_string(),
            "other" if mime.starts_with("audio/") => "sounds".to_string(),
            "other" => "artwork".to_string(),
            _ => kind,
        };
        let mut path = format!("assets/{kind}/{stem}{ext}");
        let mut n = 2;
        while !used_paths.insert(path.to_lowercase()) {
            path = format!("assets/{kind}/{stem}-{n}{ext}");
            n += 1;
        }
        let abs = project.root().join(&rel);
        if !abs.is_file() {
            plan.errors.push(format!(
                "the file {rel} (used by {}) is missing",
                needed.iter().next().cloned().unwrap_or_default()
            ));
        }
        map.insert(id.clone(), path.clone());
        asset_files.push((path.clone(), abs));
        plan.assets.push(PlannedAsset {
            id: id.clone(),
            path,
            needed_by: needed.iter().cloned().collect(),
        });
    }

    // Custom effects used by what is exported.
    let mut filtered = State::load(&conn)?;
    let keep = |kind: SetupKind, id: &str| {
        included.contains_key(&(kind_code(kind).to_string(), id.to_string()))
    };
    filtered
        .card_types
        .retain(|(i, _)| keep(SetupKind::CardType, &i.id));
    filtered
        .elements
        .retain(|(i, _)| keep(SetupKind::Element, &i.id));
    filtered
        .resources
        .retain(|(i, _)| keep(SetupKind::Resource, &i.id));
    filtered
        .keywords
        .retain(|(i, _)| keep(SetupKind::Keyword, &i.id));
    filtered
        .requirements
        .retain(|(i, _)| keep(SetupKind::Requirement, &i.id));
    filtered
        .rarities
        .retain(|(i, _)| keep(SetupKind::Rarity, &i.id));
    filtered
        .templates
        .retain(|(i, _)| keep(SetupKind::Template, &i.id));
    filtered
        .visual_effects
        .retain(|(i, _)| keep(SetupKind::VisualEffect, &i.id));
    filtered.cards.retain(|c| seen_cards.contains(&c.id));
    if !req.include_rules {
        filtered.rules = Default::default();
    }
    let mut effect_places: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for u in usage::custom_uses(&filtered) {
        effect_places
            .entry(u.effect_id)
            .or_default()
            .insert(u.place);
    }
    let mut effect_files: Vec<(String, Vec<u8>)> = vec![];
    let mut folders_used = HashSet::new();
    for (id, places) in &effect_places {
        let used_by: Vec<String> = places.iter().cloned().collect();
        let Some(e) = registry.resolve(id) else {
            plan.errors.push(format!(
                "effect \"{id}\" is used by {} but is not installed, so it cannot be packed",
                used_by.join(", ")
            ));
            continue;
        };
        let bundled = e.source != EffectSource::Official;
        plan.effects.push(PlannedEffect {
            id: id.clone(),
            name: e.name.clone(),
            version: e.version.clone(),
            bundled,
            used_by: used_by.clone(),
        });
        if !bundled {
            continue;
        }
        let ns = id.split('.').next().unwrap_or_default();
        if ns != namespace {
            plan.errors.push(format!(
                "effect \"{id}\" belongs to \"{ns}\", but effects packed in this addon must use its own namespace \"{namespace}\" (the first part of the addon id); \
                 ask its author to share it as an addon, or rename it to {namespace}.…"
            ));
            continue;
        }
        let mut folder =
            slug(id.split_once('.').map(|(_, rest)| rest).unwrap_or(id)).replace('.', "-");
        if folder.is_empty() {
            folder = "effect".into();
        }
        let base = folder.clone();
        let mut n = 2;
        while !folders_used.insert(folder.clone()) {
            folder = format!("{base}-{n}");
            n += 1;
        }
        let entries = std::fs::read_dir(&e.folder).map_err(|err| CoreError::io(&e.folder, err))?;
        let mut found_manifest = false;
        let mut files: Vec<(String, Vec<u8>)> = vec![];
        for entry in entries {
            let entry = entry.map_err(|err| CoreError::io(&e.folder, err))?;
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                plan.warnings.push(format!("effect \"{id}\": the folder {fname} is not packed (addons hold effect.json and .lua files only)"));
                continue;
            }
            if fname == EFFECT_MANIFEST || fname.ends_with(".lua") {
                found_manifest |= fname == EFFECT_MANIFEST;
                let bytes = std::fs::read(&p).map_err(|err| CoreError::io(&p, err))?;
                files.push((format!("effects/{folder}/{fname}"), bytes));
            } else {
                plan.warnings.push(format!("effect \"{id}\": {fname} is not packed (addons hold effect.json and .lua files only)"));
            }
        }
        if !found_manifest {
            plan.errors
                .push(format!("effect \"{id}\" has no {EFFECT_MANIFEST}"));
        }
        files.sort();
        effect_files.extend(files);
    }

    // Version.
    plan.previous_version = prev
        .as_ref()
        .filter(|p| p.id == d.id)
        .map(|p| p.version.clone());
    plan.suggested_version = match &plan.previous_version {
        None => "1.0.0".into(),
        Some(pv) => {
            let now: HashSet<(String, String)> = included
                .keys()
                .cloned()
                .chain(
                    plan.cards
                        .iter()
                        .map(|c| ("card".to_string(), c.id.clone())),
                )
                .collect();
            let removed = prev_keys
                .iter()
                .any(|(k, (_, exported))| *exported && !now.contains(k));
            let added = now
                .iter()
                .any(|k| !prev_keys.get(k).is_some_and(|(_, e)| *e));
            bump(
                pv,
                if removed {
                    0
                } else if added {
                    1
                } else {
                    2
                },
            )
        }
    };
    match semver::Version::parse(&d.version) {
        Err(_) => plan.errors.push(format!(
            "the version \"{}\" must look like 1.0.0",
            d.version
        )),
        Ok(v) => {
            if let Some(pv) = plan
                .previous_version
                .as_deref()
                .and_then(|p| semver::Version::parse(p).ok())
            {
                if v <= pv {
                    plan.errors.push(format!(
                        "the version must be higher than the last export ({pv}); {} is suggested",
                        plan.suggested_version
                    ));
                }
            }
        }
    }
    if d.name.trim().is_empty() {
        plan.errors.push("give the addon a name".into());
    }

    let mut items: Vec<PlannedItem> = included.values().cloned().collect();
    items.extend(std::mem::take(&mut plan.items));
    items.sort_by_key(|i| (kind_order(i.kind), i.name.to_lowercase()));
    plan.items = items;

    if !plan.errors.is_empty() {
        return Ok((plan, None));
    }

    // Content.
    let mut content_items = vec![];
    for p in included.values() {
        let mut data = item_data(&conn, p.kind, &p.id)?;
        if p.kind == SetupKind::Element {
            if let Some(rel) = data.get_mut("relations").and_then(Value::as_object_mut) {
                rel.retain(|other, _| map.contains_key(other));
            }
        }
        if p.kind == SetupKind::Template {
            let working =
                crate::setup::get_item(&conn, SetupKind::Template, &p.id)?.map(|i| i.data);
            if working.as_ref() != Some(&data) {
                plan.warnings.push(format!(
                    "template \"{}\": changes made since it was last published are not exported",
                    p.name
                ));
            }
        }
        map_value(&mut data, &map);
        content_items.push(ContentItem {
            key: p.key.clone(),
            id: None,
            kind: p.kind,
            name: p.name.clone(),
            data,
        });
    }
    content_items.sort_by_key(|i| kind_order(i.kind));
    let rules = if req.include_rules {
        let mut own = state.rules.clone();
        if req.for_players {
            own.live.codes.iter_mut().for_each(BonusCode::seal);
        }
        let mut v = serde_json::to_value(&own).unwrap_or_default();
        if let Some(by) = v
            .pointer_mut("/deck/maxCopiesByRarity")
            .and_then(Value::as_object_mut)
        {
            by.retain(|r, _| map.contains_key(r));
        }
        map_value(&mut v, &map);
        Some(serde_json::from_value(v).map_err(|e| CoreError::Other(format!("game rules: {e}")))?)
    } else {
        None
    };
    let mut credits = BTreeMap::new();
    for a in &plan.assets {
        let stored: Option<String> =
            conn.query_row("SELECT credit FROM assets WHERE id = ?1", [&a.id], |r| {
                r.get(0)
            })?;
        if let Some(c) = stored.and_then(|c| serde_json::from_str(&c).ok()) {
            credits.insert(a.path.clone(), c);
        }
    }
    let setup = SetupFile {
        format: SETUP_FORMAT.into(),
        format_version: 1,
        items: content_items,
        rules,
        credits,
    };
    let mut content_cards = vec![];
    for (c, planned) in cards.iter().zip(&plan.cards) {
        let mut values = Value::Object(c.values.clone());
        map_value(&mut values, &map);
        content_cards.push(ContentCard {
            key: planned.key.clone(),
            id: None,
            card_type: map
                .get(&c.card_type_id)
                .cloned()
                .unwrap_or_else(|| c.card_type_id.clone()),
            name: c.name.clone(),
            values: match values {
                Value::Object(m) => m,
                _ => Map::new(),
            },
            template: c
                .template_id
                .as_ref()
                .map(|t| map.get(t).cloned().unwrap_or_else(|| t.clone())),
        });
    }

    let mut files: Vec<(String, Vec<u8>)> = vec![];
    files.push((
        "content/setup.json".into(),
        serde_json::to_vec_pretty(&setup).unwrap_or_default(),
    ));
    if !content_cards.is_empty() {
        let cf = CardsFile {
            format: CARDS_FORMAT.into(),
            format_version: 1,
            cards: content_cards,
        };
        files.push((
            "content/cards.json".into(),
            serde_json::to_vec_pretty(&cf).unwrap_or_default(),
        ));
    }
    for (path, abs) in &asset_files {
        let bytes = std::fs::read(abs).map_err(|e| CoreError::io(abs, e))?;
        files.push((path.clone(), bytes));
    }
    files.extend(effect_files);
    let mut readme = format!("# {}\n\nVersion {}", d.name.trim(), d.version);
    if !d.author.trim().is_empty() {
        readme.push_str(&format!(" by {}", d.author.trim()));
    }
    readme.push_str(".\n\n");
    if !d.description.trim().is_empty() {
        readme.push_str(d.description.trim());
        readme.push_str("\n\n");
    }
    readme.push_str(
        "Install it in Homebrew from the Addons screen, or start a new project from it.\n",
    );
    files.push(("README.md".into(), readme.into_bytes()));

    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for p in included.values() {
        *counts.entry(content_key(p.kind).to_string()).or_default() += 1;
    }
    if !plan.assets.is_empty() {
        counts.insert("assets".into(), plan.assets.len() as u64);
    }
    let bundled = plan.effects.iter().filter(|e| e.bundled).count();
    if bundled > 0 {
        counts.insert("effects".into(), bundled as u64);
    }
    if !plan.cards.is_empty() {
        counts.insert("cards".into(), plan.cards.len() as u64);
    }
    let mut compatibility = json!({ "minAppVersion": APP_VERSION, "contentFormat": 1 });
    if bundled > 0 {
        let api = semver::Version::parse(API_VERSION).expect("API_VERSION is semver");
        compatibility["scriptingApi"] = json!(format!("^{}.{}", api.major, api.minor));
    }
    let hashes: BTreeMap<&str, String> = files
        .iter()
        .map(|(p, b)| (p.as_str(), package::hash_bytes(b)))
        .collect();
    let manifest = json!({
        "manifestVersion": 1,
        "id": d.id,
        "name": d.name.trim(),
        "version": d.version,
        "type": d.kind,
        "author": d.author.trim(),
        "description": d.description.trim(),
        "license": d.license.trim(),
        "tags": d.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>(),
        "compatibility": compatibility,
        "dependencies": plan.dependencies,
        "contents": counts,
        "files": hashes,
    });
    files.insert(
        0,
        (
            "addon.json".into(),
            serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
        ),
    );

    let mut keys: Vec<(String, String, String)> = included
        .iter()
        .map(|((code, id), p)| (code.clone(), id.clone(), p.key.clone()))
        .collect();
    keys.extend(
        plan.cards
            .iter()
            .map(|c| ("card".to_string(), c.id.clone(), c.key.clone())),
    );
    Ok((plan, Some(Built { files, keys })))
}

fn kind_order(k: SetupKind) -> usize {
    [
        SetupKind::Template,
        SetupKind::Rarity,
        SetupKind::CardSet,
        SetupKind::Resource,
        SetupKind::Element,
        SetupKind::Keyword,
        SetupKind::Requirement,
        SetupKind::VisualEffect,
        SetupKind::CardType,
    ]
    .iter()
    .position(|x| *x == k)
    .unwrap_or(99)
}

/// An item's document as exported: templates as their latest published version.
fn item_data(conn: &Connection, kind: SetupKind, id: &str) -> CoreResult<Value> {
    if kind == SetupKind::Template {
        let published: Option<String> = conn
            .query_row(
                "SELECT data FROM template_versions WHERE template_id = ?1 ORDER BY version DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(text) = published {
            return serde_json::from_str(&text)
                .map_err(|e| CoreError::Other(format!("template: {e}")));
        }
    }
    let place = if kind == SetupKind::Scenario {
        crate::setup::list_items(conn, kind)?
            .iter()
            .position(|i| i.id == id)
    } else {
        None
    };
    crate::setup::get_item(conn, kind, id)?
        .map(|mut i| {
            // Saved decks are not part of an addon: the player picks one.
            if kind == SetupKind::Scenario {
                let players = i.data.get_mut("players").and_then(|p| p.as_array_mut());
                for p in players.into_iter().flatten() {
                    if let Some(o) = p.as_object_mut() {
                        o.remove("deckId");
                    }
                }
                // Installing does not keep the list's order, and puzzles and
                // tutorials are played in it.
                for part in ["puzzle", "tutorial"] {
                    if let (Some(p), Some(n)) =
                        (i.data.get_mut(part).and_then(|p| p.as_object_mut()), place)
                    {
                        p.insert("order".into(), json!(n));
                    }
                }
            }
            i.data
        })
        .ok_or_else(|| {
            refuse(format!(
                "the {} with id {id} no longer exists",
                kind.label().to_lowercase()
            ))
        })
}

/// Replace every string equal to a project id with its key (or package path).
fn map_value(v: &mut Value, map: &HashMap<String, String>) {
    match v {
        Value::String(s) => {
            if let Some(k) = map.get(s.as_str()) {
                *s = k.clone();
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| map_value(x, map)),
        Value::Object(o) => {
            let renamed: Vec<(String, String)> = o
                .keys()
                .filter_map(|k| map.get(k).map(|n| (k.clone(), n.clone())))
                .collect();
            for (old, new) in renamed {
                if let Some(x) = o.remove(&old) {
                    o.insert(new, x);
                }
            }
            o.values_mut().for_each(|x| map_value(x, map));
        }
        _ => {}
    }
}

fn zip_files(files: &[(String, Vec<u8>)]) -> CoreResult<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (path, bytes) in files {
            z.start_file(path.as_str(), opts)
                .map_err(|e| CoreError::Other(format!("zip: {e}")))?;
            z.write_all(bytes)
                .map_err(|e| CoreError::Other(format!("zip: {e}")))?;
        }
        z.finish()
            .map_err(|e| CoreError::Other(format!("zip: {e}")))?;
    }
    Ok(buf.into_inner())
}

/// The default file: `exports/<name>-<version>.cfaddon` in the project.
pub fn default_path(project: &Project, details: &ExportDetails) -> PathBuf {
    let name = {
        let s = slug(&details.name);
        if s.is_empty() {
            "addon".to_string()
        } else {
            s
        }
    };
    project
        .root()
        .join("exports")
        .join(format!("{name}-{}.cfaddon", details.version))
}

/// A package built from the author's choices that passed every check a
/// downloaded addon goes through. Nothing has been written yet.
pub(crate) struct Checked {
    pub plan: ExportPlan,
    pub report: AddonReport,
    pub bytes: Vec<u8>,
    /// (kind code, item id, key) for every item and card in the package.
    pub keys: Vec<(String, String, String)>,
}

/// Build the package in memory and check it like any downloaded addon.
pub(crate) fn build_checked(
    project: &Project,
    registry: &Registry,
    sandbox: &Sandbox,
    req: &ExportRequest,
) -> CoreResult<Checked> {
    let (plan, built) = build(project, registry, req)?;
    let Some(built) = built else {
        return Err(refuse(format!(
            "the addon was not exported: {}",
            plan.errors.join("; ")
        )));
    };
    let bytes = zip_files(&built.files)?;
    let pkg = package::read_bytes(bytes.clone(), "export.cfaddon")?;
    let report = inspect_package(&pkg, sandbox);
    if report.status != AddonStatus::Valid {
        let mut problems = report.errors.clone();
        problems.extend(report.incompatible.iter().cloned());
        return Err(refuse(format!(
            "the addon did not pass its check and was not written: {}",
            problems.join("; ")
        )));
    }
    Ok(Checked {
        plan,
        report,
        bytes,
        keys: built.keys,
    })
}

/// Remember the export (version and item keys) so the next one keeps the
/// same keys. `action` names the audit entry.
pub(crate) fn record_export(
    project: &Project,
    req: &ExportRequest,
    keys: &[(String, String, String)],
    path: &Path,
    action: &str,
) -> CoreResult<()> {
    let d = &req.details;
    let now = now_iso();
    let mut details = serde_json::to_value(d).unwrap_or_default();
    if let Some(o) = details.as_object_mut() {
        o.remove("id");
        o.remove("version");
    }
    project.db().with_transaction(|tx| {
        tx.execute(
            "INSERT INTO addon_exports(id, details, last_version, exported_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET details = excluded.details, last_version = excluded.last_version, exported_at = excluded.exported_at",
            params![d.id, details.to_string(), d.version, now],
        )?;
        tx.execute("UPDATE addon_export_keys SET exported = 0 WHERE addon_id = ?1", [&d.id])?;
        for (kind, id, key) in keys {
            tx.execute(
                "INSERT INTO addon_export_keys(addon_id, kind, item_id, item_key, exported) VALUES (?1, ?2, ?3, ?4, 1)
                 ON CONFLICT(addon_id, kind, item_id) DO UPDATE SET exported = 1",
                params![d.id, kind, id, key],
            )?;
        }
        Database::audit(
            tx,
            action,
            &d.id,
            &json!({ "version": d.version, "items": keys.len(), "file": path.display().to_string() }),
        )?;
        Ok(())
    })
}

/// Export the addon. Nothing is written unless the package passes every
/// check a downloaded addon goes through; an existing file is never replaced.
pub fn export(
    project: &mut Project,
    registry: &Registry,
    sandbox: &Sandbox,
    req: &ExportRequest,
    dest: Option<&Path>,
) -> CoreResult<ExportResult> {
    project.ensure_writable()?;
    let Checked {
        plan,
        report,
        bytes,
        keys,
    } = build_checked(project, registry, sandbox, req)?;
    let path = match dest {
        Some(p) => p.to_path_buf(),
        None => default_path(project, &req.details),
    };
    if path.exists() {
        return Err(refuse(format!(
            "{} already exists; choose another name or a higher version",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
    }
    atomic_write(&path, &bytes)?;
    if let Err(e) = record_export(project, req, &keys, &path, "addon.export") {
        // Keep the project and the file in step: without the keys, the file must go.
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(ExportResult { path, plan, report })
}
