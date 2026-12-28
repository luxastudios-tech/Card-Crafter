//! Rule set files: a game's setup (and optionally cards) in one JSON file,
//! for reuse in another project. The built-in demo content uses the same
//! format and the same import path.
//!
//! Import rules:
//! * An item whose id already exists is kept as it is (or replaced, if asked).
//! * An item whose name matches an existing item of the same kind is not
//!   duplicated: the existing item is used, and references are remapped to it.
//! * Asset references (icons) are dropped when the asset is not in the project.
//! * Everything happens in one transaction; if any imported reference cannot
//!   be resolved at the end, nothing is imported.

use super::model::*;
use super::refs::{self, State};
use super::{cards, list_items, validate, SetupSnapshot};
use crate::db::Database;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{atomic_write, now_iso};
use crate::project::{Project, APP_VERSION};
use rusqlite::{params, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const FORMAT: &str = "cardforge.ruleset";
pub const FORMAT_VERSION: u32 = 1;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileItem {
    pub id: String,
    pub kind: SetupKind,
    pub name: String,
    pub data: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCard {
    pub id: String,
    pub card_type_id: String,
    pub name: String,
    #[serde(default)]
    pub values: serde_json::Map<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesetFile {
    pub format: String,
    pub format_version: u32,
    #[serde(default)]
    pub exported_with: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub items: Vec<FileItem>,
    #[serde(default)]
    pub rules: Option<GameRules>,
    #[serde(default)]
    pub cards: Vec<FileCard>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOptions {
    /// Overwrite items whose id already exists (needs confirmation in the UI).
    pub replace_existing: bool,
    /// Import the file's game rules when the project has none.
    pub include_rules: bool,
    /// Replace the project's existing game rules with the file's.
    pub replace_rules: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    /// Already in the project (same id or same name); the existing one is kept.
    pub kept_existing: Vec<String>,
    pub rules: String,
    pub cards_added: usize,
    pub cards_skipped: Vec<String>,
    pub warnings: Vec<String>,
}

/// Build a rule set from the project's current setup (no cards).
pub fn build(snapshot: &SetupSnapshot, name: &str) -> RulesetFile {
    // Templates are shared as their latest published version.
    let templates: Vec<SetupItem> = snapshot
        .templates
        .iter()
        .map(|t| {
            let latest = snapshot
                .template_info
                .iter()
                .find(|i| i.id == t.id)
                .map(|i| i.latest_version);
            let published = snapshot
                .template_versions
                .iter()
                .find(|v| v.template_id == t.id && Some(v.version) == latest);
            SetupItem {
                data: published
                    .map(|v| v.data.clone())
                    .unwrap_or_else(|| t.data.clone()),
                ..t.clone()
            }
        })
        .collect();
    let items = [
        &templates,
        &snapshot.rarities,
        &snapshot.resources,
        &snapshot.elements,
        &snapshot.keywords,
        &snapshot.requirements,
        &snapshot.visual_effects,
        &snapshot.card_types,
    ]
    .into_iter()
    .flatten()
    .map(|i| FileItem {
        id: i.id.clone(),
        kind: i.kind,
        name: i.name.clone(),
        data: i.data.clone(),
    })
    .collect();
    RulesetFile {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        exported_with: APP_VERSION.into(),
        name: name.into(),
        items,
        rules: snapshot.rules_configured.then(|| snapshot.rules.clone()),
        cards: vec![],
    }
}

pub fn export(project: &Project, dest: &Path) -> CoreResult<()> {
    let snap = super::snapshot(project.db())?;
    let file = build(&snap, &project.manifest().name);
    let bytes = serde_json::to_vec_pretty(&file).map_err(|e| CoreError::Other(e.to_string()))?;
    atomic_write(dest, &bytes)
}

pub fn read_file(path: &Path) -> CoreResult<RulesetFile> {
    let meta = std::fs::metadata(path).at(path)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(CoreError::Validation(
            "rule set file is larger than 20 MB".into(),
        ));
    }
    let bytes = std::fs::read(path).at(path)?;
    parse(&bytes, path)
}

pub fn parse(bytes: &[u8], path: &Path) -> CoreResult<RulesetFile> {
    let f: RulesetFile = serde_json::from_slice(bytes).map_err(|e| CoreError::Json {
        path: path.into(),
        message: e.to_string(),
    })?;
    if f.format != FORMAT {
        return Err(CoreError::Validation(format!(
            "this is not a Homebrew rule set (format \"{}\")",
            f.format
        )));
    }
    if f.format_version > FORMAT_VERSION {
        return Err(CoreError::TooNew {
            required: format!("rule set format {}", f.format_version),
            current: format!("rule set format {FORMAT_VERSION}"),
        });
    }
    Ok(f)
}

pub fn import(
    project: &Project,
    file: &RulesetFile,
    opts: ImportOptions,
) -> CoreResult<ImportReport> {
    project
        .db()
        .with_transaction(|tx| import_tx(tx, file, opts, false))
}

/// Replace every string equal to a key of `map` (values and object keys).
pub(crate) fn remap(v: &mut serde_json::Value, map: &HashMap<String, String>) {
    use serde_json::Value;
    match v {
        Value::String(s) => {
            if let Some(n) = map.get(s.as_str()) {
                *s = n.clone();
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| remap(x, map)),
        Value::Object(o) => {
            let entries: Vec<(String, Value)> = std::mem::take(o).into_iter().collect();
            for (k, mut val) in entries {
                remap(&mut val, map);
                o.insert(map.get(&k).cloned().unwrap_or(k), val);
            }
        }
        _ => {}
    }
}

fn strip_missing_assets(item: &mut FileItem, assets: &HashSet<String>, warnings: &mut Vec<String>) {
    let missing = |id: &serde_json::Value| id.as_str().is_some_and(|s| !assets.contains(s));
    if item.kind == SetupKind::Template {
        let mut dropped = 0;
        if let Some(list) = item
            .data
            .get_mut("components")
            .and_then(|c| c.as_array_mut())
        {
            for c in list {
                if c.get("imageAssetId").is_some_and(missing) {
                    c["imageAssetId"] = serde_json::Value::Null;
                    dropped += 1;
                }
                if c.get("shapeAssetId").is_some_and(missing) {
                    c["shapeAssetId"] = serde_json::Value::Null;
                    c["shape"] = "rect".into();
                    dropped += 1;
                }
                if let Some(font) = c.get_mut("font") {
                    if font.get("assetId").is_some_and(missing) {
                        font["assetId"] = serde_json::Value::Null;
                        dropped += 1;
                    }
                }
            }
        }
        if dropped > 0 {
            warnings.push(format!("template \"{}\": {dropped} image, icon or font reference(s) removed (the files are not in this project)", item.name));
        }
        return;
    }
    if let Some(icon) = item.data.get("iconAssetId") {
        if missing(icon) {
            item.data["iconAssetId"] = serde_json::Value::Null;
            warnings.push(format!(
                "\"{}\": its icon is not in this project and was left out",
                item.name
            ));
        }
    }
    if item.kind == SetupKind::CardType {
        if let Some(fields) = item.data.get_mut("fields").and_then(|f| f.as_array_mut()) {
            for f in fields {
                if f.get("kind").and_then(|k| k.as_str()) == Some("image")
                    && f.get("default").is_some_and(missing)
                {
                    if let Some(o) = f.as_object_mut() {
                        o.remove("default");
                    }
                }
            }
        }
    }
}

pub(crate) fn import_tx(
    tx: &Transaction<'_>,
    file: &RulesetFile,
    opts: ImportOptions,
    demo: bool,
) -> CoreResult<ImportReport> {
    let mut report = ImportReport::default();
    let mut items = file.items.clone();

    // 1. Structural validation of every item before anything is written.
    let mut seen_ids = HashSet::new();
    for it in &items {
        validate::uuid(&it.id)?;
        if !seen_ids.insert(it.id.clone()) {
            return Err(CoreError::Validation(format!(
                "the file lists id {} twice",
                it.id
            )));
        }
        validate::item_name(&it.name, it.kind.label())?;
        validate::item_data(it.kind, &it.data)
            .map_err(|e| CoreError::Validation(format!("\"{}\": {e}", it.name)))?;
    }
    if let Some(r) = &file.rules {
        validate::rules(r)?;
    }

    // 2. Decide what happens to each item.
    let mut map: HashMap<String, String> = HashMap::new();
    let mut existing_ids: HashMap<SetupKind, HashSet<String>> = HashMap::new();
    let mut existing_names: HashMap<SetupKind, HashMap<String, String>> = HashMap::new();
    for k in SetupKind::ALL {
        let all = list_items(tx, k)?;
        existing_ids.insert(k, all.iter().map(|i| i.id.clone()).collect());
        existing_names.insert(
            k,
            all.into_iter()
                .map(|i| (i.name.to_lowercase(), i.id))
                .collect(),
        );
    }
    #[derive(PartialEq)]
    enum Plan {
        Insert,
        Replace,
        Keep,
    }
    let mut plans = vec![];
    for it in &items {
        let plan = if existing_ids[&it.kind].contains(&it.id) {
            if opts.replace_existing {
                Plan::Replace
            } else {
                Plan::Keep
            }
        } else if let Some(other) = existing_names[&it.kind].get(&it.name.trim().to_lowercase()) {
            map.insert(it.id.clone(), other.clone());
            Plan::Keep
        } else {
            Plan::Insert
        };
        plans.push(plan);
    }

    // 3. Remap references and drop icons that are not in this project.
    let assets: HashSet<String> = {
        let mut stmt = tx.prepare("SELECT id FROM assets")?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<_, _>>()?;
        ids
    };
    for it in items.iter_mut() {
        remap(&mut it.data, &map);
        strip_missing_assets(it, &assets, &mut report.warnings);
    }
    let rules = file.rules.clone().map(|r| {
        let mut v = serde_json::to_value(r).unwrap_or_default();
        remap(&mut v, &map);
        serde_json::from_value::<GameRules>(v).unwrap_or_default()
    });

    // 4. Rules first: zones and phases are referenced by other items.
    let now = now_iso();
    let configured = super::ready::rules_to_play(tx)?.is_some();
    report.rules = match (&rules, configured) {
        (None, _) => "The file has no game rules.".into(),
        (Some(_), false) if opts.include_rules || opts.replace_rules => {
            "Game rules imported.".into()
        }
        (Some(_), true) if opts.replace_rules => "Game rules replaced.".into(),
        (Some(_), true) => "This project's existing game rules were kept.".into(),
        (Some(_), false) => "Game rules were not imported.".into(),
    };
    let rules_written = rules.is_some()
        && ((!configured && (opts.include_rules || opts.replace_rules))
            || (configured && opts.replace_rules));
    if let Some(mut r) = rules {
        if rules_written {
            super::linked::keep(tx, &mut r)?;
            super::ready::keep_screens(tx, &mut r)?;
            tx.execute(
                "INSERT INTO game_rules(id, is_demo, data, updated_at) VALUES (1, ?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET is_demo = excluded.is_demo, data = excluded.data, updated_at = excluded.updated_at",
                params![demo as i64, serde_json::to_string(&r).unwrap_or_default(), now],
            )?;
        }
    }

    // 5. Write items.
    let mut touched: Vec<(SetupKind, String)> = vec![];
    for (it, plan) in items.iter().zip(plans) {
        let data = validate::item_data(it.kind, &it.data)?.to_string();
        let table = it.kind.table();
        let name = it.name.trim();
        match plan {
            Plan::Insert => {
                let next: i64 = tx.query_row(
                    &format!("SELECT coalesce(max(sort_order), -1) + 1 FROM {table}"),
                    [],
                    |r| r.get(0),
                )?;
                tx.execute(
                    &format!(
                        "INSERT INTO {table}(id, name, sort_order, is_demo, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)"
                    ),
                    params![it.id, name, next, demo as i64, data, now],
                )?;
                report.added.push(format!("{} \"{name}\"", it.kind.label()));
                touched.push((it.kind, it.id.clone()));
            }
            Plan::Replace => {
                let clash: Option<String> = rusqlite::OptionalExtension::optional(tx.query_row(
                    &format!("SELECT id FROM {table} WHERE name = ?1 COLLATE NOCASE AND id <> ?2"),
                    params![name, it.id],
                    |r| r.get(0),
                ))?;
                if clash.is_some() {
                    return Err(CoreError::AlreadyExists(format!(
                        "another {} is already named \"{name}\"",
                        it.kind.label()
                    )));
                }
                tx.execute(
                    &format!(
                        "UPDATE {table} SET name = ?2, data = ?3, updated_at = ?4 WHERE id = ?1"
                    ),
                    params![it.id, name, data, now],
                )?;
                report
                    .replaced
                    .push(format!("{} \"{name}\"", it.kind.label()));
                touched.push((it.kind, it.id.clone()));
            }
            Plan::Keep => report
                .kept_existing
                .push(format!("{} \"{name}\"", it.kind.label())),
        }
    }

    // Imported or replaced templates get a published version for cards to use.
    for (k, id) in &touched {
        if *k == SetupKind::Template {
            super::templates::publish_tx(tx, id, if demo { "" } else { "Imported" })?;
        }
    }

    // 6. Everything written must resolve.
    let state = State::load(tx)?;
    let broken: Vec<String> = refs::collect(&state)
        .into_iter()
        .filter(|r| {
            touched.iter().any(|(k, id)| r.from.is(*k, id))
                || (r.from.source_kind == "rules" && rules_written)
        })
        .filter(|r| !state.resolves(&r.target))
        .map(|r| {
            format!(
                "{}: {}",
                r.from.describe(),
                state.describe_missing(&r.target)
            )
        })
        .collect();
    if !broken.is_empty() {
        let extra = if broken
            .iter()
            .any(|b| b.contains("zone") || b.contains("phase"))
        {
            " Import the file's game rules too, or add the missing zones and phases first."
        } else {
            ""
        };
        return Err(CoreError::Validation(format!(
            "nothing was imported: {}.{extra}",
            broken.join("; ")
        )));
    }

    // 7. Cards (demo content only). A card that does not fit is skipped.
    for c in &file.cards {
        let mut values = serde_json::Value::Object(c.values.clone());
        remap(&mut values, &map);
        let card_type_id = map
            .get(&c.card_type_id)
            .cloned()
            .unwrap_or_else(|| c.card_type_id.clone());
        let exists: i64 =
            tx.query_row("SELECT count(*) FROM cards WHERE id = ?1", [&c.id], |r| {
                r.get(0)
            })?;
        let name_taken: i64 = tx.query_row(
            "SELECT count(*) FROM cards WHERE name = ?1 COLLATE NOCASE",
            [c.name.trim()],
            |r| r.get(0),
        )?;
        if exists > 0 || name_taken > 0 {
            report
                .cards_skipped
                .push(format!("\"{}\" (already in the project)", c.name));
            continue;
        }
        let input = cards::CardInput {
            id: Some(c.id.clone()),
            card_type_id,
            name: c.name.clone(),
            values: values.as_object().cloned().unwrap_or_default(),
            parked: None,
            template_id: c
                .template_id
                .as_ref()
                .map(|t| Some(map.get(t).cloned().unwrap_or_else(|| t.clone()))),
            layout: None,
        };
        tx.execute_batch("SAVEPOINT import_card")?;
        match cards::save_tx(tx, input, demo) {
            Ok(_) => {
                tx.execute_batch("RELEASE import_card")?;
                report.cards_added += 1;
            }
            Err(e) => {
                tx.execute_batch("ROLLBACK TO import_card; RELEASE import_card")?;
                report.cards_skipped.push(format!("\"{}\" ({e})", c.name));
            }
        }
    }
    Database::audit(
        tx,
        if demo { "demo.add" } else { "ruleset.import" },
        &file.name,
        &serde_json::json!({ "added": report.added.len(), "cards": report.cards_added }),
    )?;
    Ok(report)
}
