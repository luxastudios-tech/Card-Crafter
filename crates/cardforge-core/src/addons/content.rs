//! Content format v1: `content/setup.json` and `content/cards.json`.
//!
//! The content is the rule set format with one change: items are identified
//! by a stable **item key** (`element.fire`, `frame.creature`) instead of a
//! project UUID, and every reference inside the content uses those keys.
//! Assets are referenced by their path in the package (`assets/icons/fire.png`)
//! and items of a dependency as `<addon id>:<item key>`.
//!
//! [`check`] validates the content completely by installing it into a
//! throwaway in-memory database with the same validators and reference
//! checks a real project uses, so a package that passes here cannot fail an
//! install into an empty project for content reasons.

use super::manifest::{AddonManifest, AddonType, CONTENT_FORMAT};
use super::package::{EntryKind, Package, CARDS_FILE, SETUP_FILE};
use crate::assets::AssetCredit;
use crate::db::Database;
use crate::effects::usage;
use crate::error::CoreResult;
use crate::extensions::manifest::{valid_effect_id, EffectKind};
use crate::fsutil::now_iso;
use crate::setup::cards::{self, CardInput};
use crate::setup::model::{GameRules, SetupKind};
use crate::setup::refs::{self, State, Target};
use crate::setup::{templates, validate};
use rusqlite::{params, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

pub const SETUP_FORMAT: &str = "cardforge.addon.setup";
pub const CARDS_FORMAT: &str = "cardforge.addon.cards";
const MAX_KEY: usize = 80;
const MAX_ITEMS: usize = 5_000;
const MAX_CARDS: usize = 20_000;
const MAX_JSON_DEPTH: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentItem {
    pub key: String,
    /// Optional preferred project id, used when it is free (keeps the demo's ids stable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub kind: SetupKind,
    pub name: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupFile {
    pub format: String,
    pub format_version: u32,
    #[serde(default)]
    pub items: Vec<ContentItem>,
    /// Only `game` addons may bring rules.
    #[serde(default)]
    pub rules: Option<GameRules>,
    /// Who made the package's pictures, sounds and fonts, by path. Older
    /// Homebrew versions ignore it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub credits: BTreeMap<String, AssetCredit>,
}

/// Fill in the credits the package brings, for assets that have none yet
/// (a credit the creator wrote in the project is never replaced).
pub(crate) fn apply_credits(
    tx: &Transaction<'_>,
    credits: &BTreeMap<String, AssetCredit>,
    ids: &HashMap<String, String>,
) -> CoreResult<()> {
    for (path, credit) in credits {
        let (Some(id), Some(json)) = (ids.get(path), AssetCredit::to_column(Some(credit))?) else {
            continue;
        };
        tx.execute(
            "UPDATE assets SET credit = ?2 WHERE id = ?1 AND credit IS NULL",
            params![id, json],
        )?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentCard {
    pub key: String,
    /// Optional preferred card id; only official addons' card ids are kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Item key of the card's type.
    pub card_type: String,
    pub name: String,
    #[serde(default)]
    pub values: Map<String, Value>,
    /// Item key of a template other than the type's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardsFile {
    pub format: String,
    pub format_version: u32,
    #[serde(default)]
    pub cards: Vec<ContentCard>,
}

/// One place in the content that runs a custom (Lua) effect.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EffectUse {
    pub effect_id: String,
    pub kind: EffectKind,
    pub place: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentReport {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// Real counts, by the manifest's `contents` keys.
    pub counts: BTreeMap<String, u64>,
    pub has_rules: bool,
    /// `addon:key` references to dependencies' items.
    pub dependency_refs: BTreeSet<String>,
    /// Zones and phases a `pack` expects the project to have, by key.
    pub requires_zones: BTreeSet<String>,
    pub requires_phases: BTreeSet<String>,
    pub effect_uses: Vec<EffectUse>,
    /// False when the in-memory install was skipped (dependencies are needed for it).
    pub fully_checked: bool,
}

/// `kind.name` style: 2 to 6 dot-separated parts of `a-z 0-9 - _`, at most 80 characters.
pub fn valid_item_key(k: &str) -> bool {
    let parts: Vec<&str> = k.split('.').collect();
    k.len() <= MAX_KEY
        && (2..=6).contains(&parts.len())
        && parts.iter().all(|p| {
            p.chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        })
}

/// `<addon id>:<item key>`, a reference to an item of a dependency.
pub fn dependency_ref(s: &str) -> Option<(&str, &str)> {
    let (addon, key) = s.split_once(':')?;
    (valid_effect_id(addon) && valid_item_key(key)).then_some((addon, key))
}

fn depth(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(
    text: &str,
    path: &str,
    errors: &mut Vec<String>,
) -> Option<T> {
    let raw: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            errors.push(format!("{path} is not valid JSON: {e}"));
            return None;
        }
    };
    if depth(&raw) > MAX_JSON_DEPTH {
        errors.push(format!(
            "{path} is nested more than {MAX_JSON_DEPTH} levels deep"
        ));
        return None;
    }
    match serde_json::from_value(raw) {
        Ok(v) => Some(v),
        Err(e) => {
            errors.push(format!("{path}: {e}"));
            None
        }
    }
}

fn check_format(found: &str, version: u32, expected: &str, path: &str, errors: &mut Vec<String>) {
    if found != expected {
        errors.push(format!(
            "{path} must have format \"{expected}\" (found \"{found}\")"
        ));
    }
    if version == 0 || version > CONTENT_FORMAT {
        errors.push(format!(
            "{path} uses content format {version}; this Homebrew reads up to {CONTENT_FORMAT}"
        ));
    }
}

/// Replaces item keys and asset paths with ids, and notes dependency references.
pub(crate) struct Mapper<'a> {
    pub ids: &'a HashMap<String, String>,
    pub deps: BTreeSet<String>,
    pub assets_used: HashSet<String>,
    pub missing_assets: BTreeSet<String>,
}

impl<'a> Mapper<'a> {
    pub fn new(ids: &'a HashMap<String, String>) -> Self {
        Mapper {
            ids,
            deps: BTreeSet::new(),
            assets_used: HashSet::new(),
            missing_assets: BTreeSet::new(),
        }
    }

    fn string(&mut self, s: &str) -> Option<String> {
        if let Some(id) = self.ids.get(s) {
            if s.starts_with("assets/") {
                self.assets_used.insert(s.to_string());
            }
            return Some(id.clone());
        }
        if s.starts_with("assets/") && !s.contains(char::is_whitespace) {
            self.missing_assets.insert(s.to_string());
        } else if dependency_ref(s).is_some() {
            self.deps.insert(s.to_string());
        }
        None
    }

    pub fn value(&mut self, v: &mut Value) {
        match v {
            Value::String(s) => {
                if let Some(n) = self.string(s) {
                    *s = n;
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| self.value(x)),
            Value::Object(o) => {
                let entries: Vec<(String, Value)> = std::mem::take(o).into_iter().collect();
                for (k, mut val) in entries {
                    self.value(&mut val);
                    let key = self.string(&k).unwrap_or(k);
                    o.insert(key, val);
                }
            }
            _ => {}
        }
    }
}

fn label(kind: SetupKind) -> &'static str {
    kind.label()
}

pub(crate) fn plural(kind: SetupKind) -> String {
    let l = label(kind);
    match l.strip_suffix('y') {
        Some(stem) => format!("{stem}ies"),
        None => format!("{l}s"),
    }
}

pub(crate) fn content_key(kind: SetupKind) -> &'static str {
    match kind {
        SetupKind::CardType => "cardTypes",
        SetupKind::Element => "elements",
        SetupKind::Resource => "resources",
        SetupKind::Keyword => "keywords",
        SetupKind::Requirement => "requirements",
        SetupKind::Rarity => "rarities",
        SetupKind::Template => "templates",
        SetupKind::VisualEffect => "visualEffects",
        SetupKind::AiOpponent => "aiOpponents",
        SetupKind::CardSet => "cardSets",
        SetupKind::Scenario => "scenarios",
    }
}

/// Read and parse the content files (missing files mean empty content).
pub fn parse(pkg: &Package) -> Result<(SetupFile, CardsFile), Vec<String>> {
    let mut errors = vec![];
    let setup: SetupFile = match pkg.text(SETUP_FILE) {
        None => SetupFile {
            format: SETUP_FORMAT.into(),
            format_version: 1,
            items: vec![],
            rules: None,
            credits: BTreeMap::new(),
        },
        Some(t) => match parse_json(t, SETUP_FILE, &mut errors) {
            Some(s) => s,
            None => return Err(errors),
        },
    };
    check_format(
        &setup.format,
        setup.format_version,
        SETUP_FORMAT,
        SETUP_FILE,
        &mut errors,
    );
    let cards: CardsFile = match pkg.text(CARDS_FILE) {
        None => CardsFile {
            format: CARDS_FORMAT.into(),
            format_version: 1,
            cards: vec![],
        },
        Some(t) => match parse_json(t, CARDS_FILE, &mut errors) {
            Some(c) => c,
            None => return Err(errors),
        },
    };
    check_format(
        &cards.format,
        cards.format_version,
        CARDS_FORMAT,
        CARDS_FILE,
        &mut errors,
    );
    if errors.is_empty() {
        Ok((setup, cards))
    } else {
        Err(errors)
    }
}

/// Validate the content of a package. Effects are checked separately
/// (`super::check_effects`); their uses are reported here.
pub fn check(pkg: &Package) -> ContentReport {
    let mut r = ContentReport::default();
    let m = &pkg.manifest;

    let (setup, cards_file) = match parse(pkg) {
        Ok(x) => x,
        Err(e) => {
            r.errors.extend(e);
            return r;
        }
    };
    if setup.items.len() > MAX_ITEMS {
        r.errors.push(format!("at most {MAX_ITEMS} setup items"));
    }
    if cards_file.cards.len() > MAX_CARDS {
        r.errors.push(format!("at most {MAX_CARDS} cards"));
    }

    // Keys: valid and unique across the whole addon.
    let mut seen = HashSet::new();
    for (key, what) in setup
        .items
        .iter()
        .map(|i| (&i.key, format!("{} \"{}\"", label(i.kind), i.name)))
        .chain(
            cards_file
                .cards
                .iter()
                .map(|c| (&c.key, format!("card \"{}\"", c.name))),
        )
    {
        if !valid_item_key(key) {
            r.errors.push(format!(
                "{what}: key \"{key}\" must be 2 to 6 dot-separated parts of lowercase letters, digits, hyphens and underscores, like element.fire"
            ));
        }
        if !seen.insert(key.as_str()) {
            r.errors.push(format!("key \"{key}\" is used twice"));
        }
    }

    for (path, credit) in &setup.credits {
        if let Err(e) = credit.cleaned() {
            r.errors.push(format!("credit of {path}: {e}"));
        }
    }

    r.has_rules = setup.rules.is_some();
    if m.kind == AddonType::Pack && r.has_rules {
        r.errors.push(
            "a pack addon cannot bring game rules; make it a game addon, or remove the rules"
                .into(),
        );
    }
    if m.kind == AddonType::Game && !r.has_rules {
        r.warnings
            .push("this game addon has no game rules; the project's own rules will be used".into());
    }

    // Counts must match what the manifest says.
    let mut counts: BTreeMap<String, u64> = super::manifest::CONTENT_KEYS
        .iter()
        .map(|k| (k.to_string(), 0))
        .collect();
    for i in &setup.items {
        *counts.entry(content_key(i.kind).into()).or_default() += 1;
    }
    *counts.entry("assets".into()).or_default() = pkg.assets().count() as u64;
    *counts.entry("effects".into()).or_default() = pkg.effect_folders().len() as u64;
    *counts.entry("cards".into()).or_default() = cards_file.cards.len() as u64;
    for (k, actual) in &counts {
        let said = m.contents.get(k).copied().unwrap_or(0);
        if said != *actual {
            r.errors.push(format!(
                "addon.json says it holds {said} {k}, but the content has {actual}"
            ));
        }
    }
    r.counts = counts;
    if !r.errors.is_empty() {
        return r;
    }

    // Map keys and asset paths to fresh ids for the in-memory install.
    let mut ids: HashMap<String, String> = HashMap::new();
    for i in &setup.items {
        ids.insert(i.key.clone(), uuid::Uuid::new_v4().to_string());
    }
    // Cards get their ids first too, so abilities and cards can name cards.
    for c in &cards_file.cards {
        ids.insert(c.key.clone(), uuid::Uuid::new_v4().to_string());
    }
    for a in pkg.assets() {
        ids.insert(a.path.clone(), uuid::Uuid::new_v4().to_string());
    }
    let reverse: HashMap<String, String> =
        ids.iter().map(|(k, v)| (v.clone(), k.clone())).collect();
    let mut mapper = Mapper::new(&ids);
    let mut items = setup.items.clone();
    for i in items.iter_mut() {
        mapper.value(&mut i.data);
    }
    let rules = setup.rules.clone().map(|rules| {
        let mut v = serde_json::to_value(rules).unwrap_or_default();
        mapper.value(&mut v);
        v
    });
    let mut cards_mapped = cards_file.cards.clone();
    for c in cards_mapped.iter_mut() {
        let mut v = Value::Object(std::mem::take(&mut c.values));
        mapper.value(&mut v);
        c.values = v.as_object().cloned().unwrap_or_default();
    }
    for a in &mapper.missing_assets {
        r.errors.push(format!(
            "the content refers to \"{a}\", which is not in the addon"
        ));
    }
    for a in pkg.assets() {
        if !mapper.assets_used.contains(&a.path) {
            r.warnings.push(format!(
                "\"{}\" is not used by anything in the addon",
                a.path
            ));
        }
    }
    for d in &mapper.deps {
        let (addon, _) = dependency_ref(d).expect("only valid references are collected");
        if !m.dependencies.iter().any(|x| x.id == addon) {
            r.errors.push(format!(
                "the content refers to \"{d}\", but \"{addon}\" is not listed as a dependency"
            ));
        }
    }
    r.dependency_refs = mapper.deps;
    if !r.errors.is_empty() {
        return r;
    }
    if !r.dependency_refs.is_empty() {
        r.warnings.push(
            "the content uses items from its dependencies, so it is fully checked when it is installed next to them".into(),
        );
        return r;
    }

    match dry_run(pkg, m, &items, rules, &cards_mapped, &ids, &reverse, &mut r) {
        Ok(()) => r.fully_checked = r.errors.is_empty(),
        Err(e) => r
            .errors
            .push(format!("the content could not be checked: {e}")),
    }
    r
}

/// Leave out every reference to the items of `absent` addons (optional
/// dependencies that are not installed): list elements and object entries
/// that name one are removed. Returns the references left out.
pub(crate) fn drop_refs_to(
    setup: &mut SetupFile,
    cards: &mut CardsFile,
    absent: &HashSet<String>,
) -> BTreeSet<String> {
    fn gone(s: &str, absent: &HashSet<String>) -> bool {
        dependency_ref(s).is_some_and(|(a, _)| absent.contains(a))
    }
    fn strip(v: &mut Value, absent: &HashSet<String>, out: &mut BTreeSet<String>) -> bool {
        match v {
            Value::String(s) if gone(s, absent) => {
                out.insert(s.clone());
                true
            }
            Value::Array(a) => {
                a.retain_mut(|x| !strip(x, absent, out));
                false
            }
            Value::Object(o) => {
                let keys: Vec<String> = o.keys().cloned().collect();
                for k in keys {
                    if gone(&k, absent) {
                        out.insert(k.clone());
                        o.remove(&k);
                    } else if strip(o.get_mut(&k).expect("key listed"), absent, out) {
                        o.remove(&k);
                    }
                }
                false
            }
            _ => false,
        }
    }
    let mut out = BTreeSet::new();
    if absent.is_empty() {
        return out;
    }
    for it in setup.items.iter_mut() {
        strip(&mut it.data, absent, &mut out);
    }
    if let Some(r) = &setup.rules {
        let mut v = serde_json::to_value(r).unwrap_or_default();
        strip(&mut v, absent, &mut out);
        if let Ok(r) = serde_json::from_value(v) {
            setup.rules = Some(r);
        }
    }
    for c in cards.cards.iter_mut() {
        let mut v = Value::Object(std::mem::take(&mut c.values));
        strip(&mut v, absent, &mut out);
        c.values = v.as_object().cloned().unwrap_or_default();
    }
    out
}

/// Every string in `v` that is one of `known` (card ids or card keys).
pub(crate) fn named_in(v: &Value, known: &HashSet<String>, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) if known.contains(s) => {
            out.insert(s.clone());
        }
        Value::Array(a) => a.iter().for_each(|x| named_in(x, known, out)),
        Value::Object(o) => o.values().for_each(|x| named_in(x, known, out)),
        _ => {}
    }
}

/// Keys of the sample cards that the setup items or rules name (for example
/// the token a "create a token" ability makes), and the cards those name in
/// turn. They are installed even when sample cards are not.
pub(crate) fn needed_cards(setup: &SetupFile, cards: &CardsFile) -> BTreeSet<String> {
    let keys: HashSet<String> = cards.cards.iter().map(|c| c.key.clone()).collect();
    let mut out = BTreeSet::new();
    for it in &setup.items {
        named_in(&it.data, &keys, &mut out);
    }
    if let Some(r) = &setup.rules {
        named_in(
            &serde_json::to_value(r).unwrap_or_default(),
            &keys,
            &mut out,
        );
    }
    loop {
        let mut more = BTreeSet::new();
        for c in cards.cards.iter().filter(|c| out.contains(&c.key)) {
            named_in(&Value::Object(c.values.clone()), &keys, &mut more);
        }
        let before = out.len();
        out.extend(more);
        if out.len() == before {
            return out;
        }
    }
}

/// Put back item keys and asset paths in a message that names ids.
pub(crate) fn keyed(msg: String, reverse: &HashMap<String, String>) -> String {
    let mut out = msg;
    for (id, key) in reverse {
        if out.contains(id.as_str()) {
            out = out.replace(id.as_str(), key);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn dry_run(
    pkg: &Package,
    m: &AddonManifest,
    items: &[ContentItem],
    rules: Option<Value>,
    cards_in: &[ContentCard],
    ids: &HashMap<String, String>,
    reverse: &HashMap<String, String>,
    r: &mut ContentReport,
) -> CoreResult<()> {
    let (db, _) = Database::open(Path::new(":memory:"), Path::new(""))?;
    db.with_transaction(|tx| {
        insert_assets(tx, pkg, ids)?;
        let mut item_errors = vec![];

        if let Some(v) = rules {
            match serde_json::from_value::<GameRules>(v) {
                Err(e) => item_errors.push(format!("game rules: {e}")),
                Ok(rules) => match validate::rules(&rules) {
                    Err(e) => item_errors.push(format!("game rules: {e}")),
                    Ok(()) => {
                        tx.execute(
                            "INSERT INTO game_rules(id, is_demo, data, updated_at) VALUES (1, 0, ?1, ?2)",
                            params![serde_json::to_string(&rules).unwrap_or_default(), now_iso()],
                        )?;
                    }
                },
            }
        }

        let now = now_iso();
        let mut templates_written = vec![];
        for (n, it) in items.iter().enumerate() {
            let what = format!("{} \"{}\" ({})", label(it.kind), it.name, it.key);
            let name = match validate::item_name(&it.name, label(it.kind)) {
                Ok(n) => n,
                Err(e) => {
                    item_errors.push(format!("{what}: {e}"));
                    continue;
                }
            };
            let data = match validate::item_data(it.kind, &it.data) {
                Ok(d) => d,
                Err(e) => {
                    item_errors.push(keyed(format!("{what}: {e}"), reverse));
                    continue;
                }
            };
            let table = it.kind.table();
            let id = &ids[&it.key];
            let res = tx.execute(
                &format!("INSERT INTO {table}(id, name, sort_order, is_demo, data, created_at, updated_at) VALUES (?1, ?2, ?3, 0, ?4, ?5, ?5)"),
                params![id, name, n as i64, data.to_string(), now],
            );
            if let Err(e) = res {
                if e.to_string().contains("UNIQUE") {
                    item_errors.push(format!("two {} are named \"{name}\"", plural(it.kind)));
                } else {
                    return Err(e.into());
                }
            } else if it.kind == SetupKind::Template {
                templates_written.push(id.clone());
            }
        }
        if !item_errors.is_empty() {
            r.errors.extend(item_errors);
            return Ok(());
        }
        for t in &templates_written {
            templates::publish_tx(tx, t, "")?;
        }

        // Every reference must resolve inside the addon; a pack may expect zones and phases.
        let state = State::load(tx)?;
        for rf in refs::collect(&state) {
            if state.resolves(&rf.target) {
                continue;
            }
            match (&rf.target, m.kind) {
                (Target::Zone(z), AddonType::Pack) => {
                    r.requires_zones.insert(z.clone());
                }
                (Target::Phase(p), AddonType::Pack) => {
                    r.requires_phases.insert(p.clone());
                }
                (t, _) => r.errors.push(keyed(format!("{}: {}", rf.from.describe(), state.describe_missing(t)), reverse)),
            }
        }
        if !r.errors.is_empty() {
            return Ok(());
        }

        for c in cards_in {
            let Some(card_type_id) = ids.get(&c.card_type) else {
                r.errors.push(format!("card \"{}\": card type \"{}\" is not in the addon", c.name, c.card_type));
                continue;
            };
            let template_id = match &c.template {
                None => None,
                Some(t) => match ids.get(t) {
                    Some(id) => Some(Some(id.clone())),
                    None => {
                        r.errors.push(format!("card \"{}\": template \"{t}\" is not in the addon", c.name));
                        continue;
                    }
                },
            };
            let input = CardInput {
                id: ids.get(&c.key).cloned(),
                card_type_id: card_type_id.clone(),
                name: c.name.clone(),
                values: c.values.clone(),
                parked: None,
                template_id,
                layout: None,
            };
            tx.execute_batch("SAVEPOINT addon_card")?;
            match cards::insert_with_id_tx(tx, input) {
                Ok(_) => tx.execute_batch("RELEASE addon_card")?,
                Err(e) => {
                    tx.execute_batch("ROLLBACK TO addon_card; RELEASE addon_card")?;
                    r.errors.push(keyed(format!("card \"{}\" ({}): {e}", c.name, c.key), reverse));
                }
            }
        }

        let state = State::load(tx)?;
        r.effect_uses = usage::custom_uses(&state)
            .into_iter()
            .map(|u| EffectUse { effect_id: u.effect_id, kind: u.kind, place: u.place })
            .collect();
        Ok(())
    })
}

fn insert_assets(
    tx: &Transaction<'_>,
    pkg: &Package,
    ids: &HashMap<String, String>,
) -> CoreResult<()> {
    let now = now_iso();
    for e in pkg.assets() {
        let EntryKind::Asset(kind, t) = &e.kind else {
            continue;
        };
        let file_name = e.path.rsplit('/').next().unwrap_or_default();
        tx.execute(
            "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                ids[&e.path],
                kind.as_str(),
                e.path,
                file_name,
                e.hash.trim_start_matches("sha256:"),
                e.size as i64,
                t.mime(),
                now
            ],
        )?;
    }
    Ok(())
}
