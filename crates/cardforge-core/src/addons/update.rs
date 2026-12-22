//! Updating and removing installed addons (addons milestone 4).
//!
//! An update compares three copies of every item: the base (as the old
//! version installed it, kept in `addon_items.base_data`), the project's
//! current item, and the new version's item.
//!
//! | base vs current | base vs new | result |
//! | --- | --- | --- |
//! | same | changed | updated automatically |
//! | edited | same | the user's version is kept |
//! | edited | changed | the person chooses: keep mine (default), take theirs, or keep both |
//! | item gone from the new version | | removed if untouched and unused, otherwise kept and detached |
//! | new item | | added |
//!
//! An updated template is published as a new template version; cards stay
//! on the version they use until the person applies it (Review update), so
//! an update never changes how existing cards look. Sample cards are updated
//! the same way but never deleted. Lua effects are replaced as folders.
//!
//! Like an install: the plan reads only, the preview is the real update in a
//! rolled-back transaction, and the update writes a backup first and runs in
//! one transaction. Effect folders are swapped only after it commits.
//!
//! Removal deletes every item of the addon that the person has not edited and
//! that nothing else uses, keeps (and detaches) the rest, and says why.

use super::content::{self, keyed, CardsFile, ContentItem, Mapper, SetupFile};
use super::install::{
    base_of, existing_items, package_hash, plan_with, record, refuse, renamed, without_absent,
};
use super::manifest::AddonType;
use super::package::{self, EntryKind, Package};
use super::AddonReport;
use crate::db::Database;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::extensions::MANIFEST_FILE as EFFECT_MANIFEST;
use crate::fsutil::{atomic_write, now_iso, now_stamp, unique_path};
use crate::project::Project;
use crate::scripting::Sandbox;
use crate::setup::cards::{self, CardInput};
use crate::setup::model::{GameRules, SetupKind};
use crate::setup::refs::{self, kind_code, State, Target};
use crate::setup::{delete_item_tx, get_item, load_rules_row, templates, validate};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What to do with one row of an update.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    /// Keep the project's version (the item keeps the person's edits).
    KeepMine,
    /// Take the new version's item, replacing the person's edits.
    TakeTheirs,
    /// Keep the person's item and add the new version's as a renamed copy.
    KeepBoth,
    /// Delete an item the new version no longer has.
    Remove,
    /// Keep an item the new version no longer has, as an ordinary project item.
    Keep,
    /// Add back an item the person deleted.
    AddBack,
    /// Leave out an item the person deleted.
    Skip,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RowStatus {
    /// Untouched by the person and changed in the new version: updated.
    Updated,
    /// Edited by the person, unchanged in the new version: kept.
    KeptMine,
    /// Edited on both sides: the person chooses.
    Conflict,
    /// New in this version.
    Added,
    /// The new version no longer has it.
    Removed,
    /// The person deleted it; the new version still has it.
    Missing,
}

/// One copy of an item, for the side-by-side compare.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemCopy {
    pub name: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRow {
    pub key: String,
    /// `cardType`, `element`, ..., or `rules`, `card`, `effect`.
    pub kind: String,
    pub name: String,
    pub status: RowStatus,
    pub message: String,
    /// Empty when there is nothing to choose.
    pub choices: Vec<Choice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Choice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mine: Option<ItemCopy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<ItemCopy>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateOptions {
    /// Choices by row key; missing keys use the row's default.
    pub choices: BTreeMap<String, Choice>,
    /// Add sample cards that are new in this version. Default: only when the
    /// addon's sample cards were installed before.
    pub include_new_cards: Option<bool>,
    /// Needed when a choice replaces the person's edits, or for a downgrade.
    pub confirmed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePlan {
    pub report: AddonReport,
    pub from_version: String,
    pub to_version: String,
    pub downgrade: bool,
    /// Rows that change something or need a choice.
    pub rows: Vec<UpdateRow>,
    /// Items that are the same in the project and both versions.
    pub unchanged: usize,
    pub blockers: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReport {
    pub addon_id: String,
    pub name: String,
    pub from_version: String,
    pub to_version: String,
    pub preview: bool,
    pub updated: Vec<String>,
    pub kept: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Kept items that no longer belong to the addon, with the reason.
    pub detached: Vec<String>,
    pub skipped: Vec<String>,
    /// Templates that got a new version; cards move only when it is applied.
    pub templates_published: Vec<String>,
    pub effects_updated: Vec<String>,
    pub effects_added: Vec<String>,
    pub assets_added: usize,
    pub cards_updated: usize,
    pub cards_added: usize,
    pub rules: String,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalReport {
    pub addon_id: String,
    pub name: String,
    pub preview: bool,
    pub removed: Vec<String>,
    /// Items kept as ordinary project items, with the reason.
    pub kept: Vec<String>,
    pub rules_removed: bool,
    pub effects_removed: Vec<String>,
    pub assets_removed: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<PathBuf>,
    /// Assets the addon added that nothing uses any more; removed after commit.
    #[serde(skip)]
    pub(crate) unused_assets: Vec<String>,
}

// ------------------------------------------------------------------ helpers

fn kind_of(code: &str) -> Option<SetupKind> {
    SetupKind::ALL.into_iter().find(|k| kind_code(*k) == code)
}

fn label(kind: &str) -> String {
    match kind_of(kind) {
        Some(k) => k.label().to_string(),
        None => match kind {
            "card" => "Card".into(),
            "effect" => "Effect".into(),
            "rules" => "Game rules".into(),
            other => other.to_string(),
        },
    }
}

fn describe(kind: &str, name: &str) -> String {
    if kind == "rules" {
        "the game rules".into()
    } else {
        format!("{} \"{name}\"", label(kind))
    }
}

#[derive(Debug, Clone)]
struct Row {
    kind: String,
    item_id: String,
    base_hash: String,
}

fn rows_of(tx: &Transaction<'_>, addon: &str) -> CoreResult<BTreeMap<String, Row>> {
    let mut st = tx.prepare(
        "SELECT item_key, kind, item_id, base_hash FROM addon_items WHERE addon_id = ?1",
    )?;
    let rows = st.query_map([addon], |r| {
        Ok((
            r.get::<_, String>(0)?,
            Row {
                kind: r.get(1)?,
                item_id: r.get(2)?,
                base_hash: r.get(3)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn current_item(tx: &Transaction<'_>, kind: SetupKind, id: &str) -> CoreResult<Option<ItemCopy>> {
    Ok(get_item(tx, kind, id)?.map(|i| ItemCopy {
        name: i.name,
        data: i.data,
    }))
}

fn current_card(tx: &Transaction<'_>, id: &str) -> CoreResult<Option<ItemCopy>> {
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT name, data FROM cards WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(row.map(|(name, data)| ItemCopy {
        name,
        data: serde_json::from_str(&data).unwrap_or_default(),
    }))
}

fn hash_of(c: &ItemCopy) -> String {
    base_of(&c.name, &c.data).1
}

/// The built-in demo content (`cardforge.demo`). Its updates are stricter:
/// they only ever touch items still marked as demo that the person has not
/// changed, offer no choice that would replace the person's edits, and keep
/// what they update or add marked as demo.
fn is_demo_pkg(pkg: &Package) -> bool {
    pkg.official && pkg.manifest.id == super::demo::DEMO_ADDON_ID
}

/// Whether a row is still marked as demo (editing a demo item clears the mark).
fn still_demo(tx: &Transaction<'_>, table: &str, id: &str) -> CoreResult<bool> {
    let flag: Option<i64> = tx
        .query_row(
            &format!("SELECT is_demo FROM {table} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(flag == Some(1))
}

const DEMO_KEPT: &str = "You changed this demo item, so the update leaves it as it is.";

fn set_base(
    tx: &Transaction<'_>,
    addon: &str,
    key: &str,
    kind: &str,
    item_id: &str,
    version: &str,
    copy: &ItemCopy,
) -> CoreResult<()> {
    let (base, hash) = base_of(&copy.name, &copy.data);
    tx.execute(
        "DELETE FROM addon_items WHERE addon_id = ?1 AND item_key = ?2",
        params![addon, key],
    )?;
    record(tx, addon, key, kind, item_id, version, &base, &hash)
}

fn forget(tx: &Transaction<'_>, addon: &str, key: &str) -> CoreResult<()> {
    tx.execute(
        "DELETE FROM addon_items WHERE addon_id = ?1 AND item_key = ?2",
        params![addon, key],
    )?;
    Ok(())
}

/// Folder of the project's own copy of an effect, by id.
fn effect_folder(root: &Path, id: &str) -> Option<PathBuf> {
    let dir = std::fs::read_dir(root.join("effects")).ok()?;
    for e in dir.flatten() {
        let path = e.path();
        if e.file_name().to_string_lossy().starts_with('.') || !path.is_dir() {
            continue;
        }
        if let Ok(raw) = std::fs::read(path.join(EFFECT_MANIFEST)) {
            let found = serde_json::from_slice::<Value>(&raw)
                .ok()
                .and_then(|v| v["id"].as_str().map(String::from));
            if found.as_deref() == Some(id) {
                return Some(path);
            }
        }
    }
    None
}

/// True when the project's folder holds exactly the package's effect files.
fn same_effect_files(files: &[&package::Entry], folder: &Path) -> CoreResult<bool> {
    let mut names = HashSet::new();
    for f in files {
        let EntryKind::EffectFile { file, .. } = &f.kind else {
            continue;
        };
        names.insert(file.clone());
        let Ok(have) = std::fs::read(folder.join(file)) else {
            return Ok(false);
        };
        if package::hash_bytes(&have) != f.hash {
            return Ok(false);
        }
    }
    let mut extra = false;
    if let Ok(dir) = std::fs::read_dir(folder) {
        for e in dir.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if (n == EFFECT_MANIFEST || n.ends_with(".lua")) && !names.contains(&n) {
                extra = true;
            }
        }
    }
    Ok(!extra)
}

// ------------------------------------------------------------------ update

/// What an update needs to know before anything is written.
struct Analysis {
    rows: Vec<UpdateRow>,
    unchanged: usize,
    /// Every key the new version has, mapped as far as possible.
    include_cards: bool,
}

struct Ctx<'a> {
    root: &'a Path,
    pkg: &'a Package,
    setup: &'a SetupFile,
    cards: &'a CardsFile,
    from_version: String,
    preview: bool,
    /// Files and folders this update created, removed again if it fails.
    created: Vec<PathBuf>,
    /// (staged folder, folder it replaces or None for a new effect)
    swaps: Vec<(PathBuf, Option<PathBuf>)>,
}

/// Placeholder ids for what the update would add: well-formed ids (so the
/// new version's items validate) that no real item has.
const PLACEHOLDER: &str = "ffffffff-ffff-4fff-bfff-";

fn placeholder(n: usize) -> String {
    format!("{PLACEHOLDER}{n:012x}")
}

/// Map the package's references to project ids: items through the addon's
/// rows, dependencies through theirs, assets by path or identical file.
/// Unknown targets get placeholders, so a change to them is seen as a change.
fn id_map(
    tx: &Transaction<'_>,
    pkg: &Package,
    rows: &BTreeMap<String, Row>,
    placeholders: bool,
) -> CoreResult<HashMap<String, String>> {
    let m = &pkg.manifest;
    let mut ids: HashMap<String, String> = HashMap::new();
    for d in &m.dependencies {
        let mut stmt =
            tx.prepare("SELECT item_key, item_id FROM addon_items WHERE addon_id = ?1")?;
        let r = stmt.query_map([&d.id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in r {
            let (k, id) = row?;
            ids.insert(format!("{}:{k}", d.id), id);
        }
    }
    for (key, row) in rows {
        if key.starts_with("asset:") || key.starts_with("effect.") || key == "rules" {
            continue;
        }
        let exists = match kind_of(&row.kind) {
            Some(k) => get_item(tx, k, &row.item_id)?.is_some(),
            None if row.kind == "card" => current_card(tx, &row.item_id)?.is_some(),
            None => false,
        };
        if exists {
            ids.insert(key.clone(), row.item_id.clone());
        }
    }
    for e in pkg.assets() {
        let sha = e.hash.trim_start_matches("sha256:");
        let by_row = rows
            .get(&format!("asset:{}", e.path))
            .filter(|r| r.base_hash == e.hash)
            .map(|r| r.item_id.clone());
        let id = match by_row {
            Some(id) => Some(id),
            None => tx
                .query_row(
                    "SELECT id FROM assets WHERE sha256 = ?1 LIMIT 1",
                    [sha],
                    |r| r.get(0),
                )
                .optional()?,
        };
        match id {
            Some(id) => {
                ids.insert(e.path.clone(), id);
            }
            None if placeholders => {
                ids.insert(e.path.clone(), placeholder(ids.len()));
            }
            None => {}
        }
    }
    if placeholders {
        let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
        let keys = setup
            .items
            .iter()
            .map(|i| &i.key)
            .chain(cards.cards.iter().map(|c| &c.key));
        for key in keys {
            if !ids.contains_key(key) {
                let p = placeholder(ids.len());
                ids.insert(key.clone(), p);
            }
        }
    }
    Ok(ids)
}

/// The new version's item as it would be stored: references mapped, validated.
fn new_copy(it: &ContentItem, ids: &HashMap<String, String>) -> CoreResult<ItemCopy> {
    let mut data = it.data.clone();
    Mapper::new(ids).value(&mut data);
    let name = validate::item_name(&it.name, it.kind.label())?;
    let data = validate::item_data(it.kind, &data)?;
    Ok(ItemCopy { name, data })
}

/// The name an incoming item gets: its own, unless another item of the kind has it.
fn free_name(tx: &Transaction<'_>, kind: SetupKind, name: &str, own_id: &str) -> CoreResult<bool> {
    let other: Option<String> = tx
        .query_row(
            &format!(
                "SELECT id FROM {} WHERE name = ?1 COLLATE NOCASE",
                kind.table()
            ),
            [name.trim()],
            |r| r.get(0),
        )
        .optional()?;
    Ok(other.is_none_or(|id| id == own_id))
}

fn analyse(tx: &Transaction<'_>, ctx: &Ctx<'_>, opts: &UpdateOptions) -> CoreResult<Analysis> {
    let m = &ctx.pkg.manifest;
    let rows = rows_of(tx, &m.id)?;
    let ids = id_map(tx, ctx.pkg, &rows, true)?;
    let demo = is_demo_pkg(ctx.pkg);
    let mut out = vec![];
    let mut unchanged = 0;
    let mut seen: HashSet<String> = HashSet::new();

    // Setup items.
    for it in &ctx.setup.items {
        seen.insert(it.key.clone());
        let code = kind_code(it.kind).to_string();
        let mut theirs = new_copy(it, &ids).map_err(|e| {
            refuse(format!(
                "{} \"{}\": {}",
                it.kind.label(),
                it.name,
                super::message(e)
            ))
        })?;
        let push = |out: &mut Vec<UpdateRow>,
                    status,
                    message: String,
                    choices: Vec<Choice>,
                    default,
                    mine,
                    theirs| {
            out.push(UpdateRow {
                key: it.key.clone(),
                kind: code.clone(),
                name: it.name.clone(),
                status,
                message,
                choices,
                default,
                mine,
                theirs,
            })
        };
        match rows.get(&it.key) {
            None => {
                push(
                    &mut out,
                    RowStatus::Added,
                    format!("New in version {}.", m.version),
                    vec![],
                    None,
                    None,
                    None,
                );
            }
            Some(row) => match current_item(tx, it.kind, &row.item_id)? {
                None => push(
                    &mut out,
                    RowStatus::Missing,
                    "You deleted this item. It stays deleted unless you add it back.".into(),
                    vec![Choice::Skip, Choice::AddBack],
                    Some(Choice::Skip),
                    None,
                    Some(theirs),
                ),
                Some(mine) => {
                    // An item installed under a new name keeps it while the addon's name is taken.
                    if !free_name(tx, it.kind, &theirs.name, &row.item_id)? {
                        theirs.name = mine.name.clone();
                    }
                    let (cur, new) = (hash_of(&mine), hash_of(&theirs));
                    let changed = new != row.base_hash;
                    let edited = cur != row.base_hash
                        || (demo && changed && !still_demo(tx, it.kind.table(), &row.item_id)?);
                    match (edited, changed) {
                        (false, false) => unchanged += 1,
                        (_, true) if cur == new => unchanged += 1,
                        (true, true) if demo => push(
                            &mut out,
                            RowStatus::KeptMine,
                            DEMO_KEPT.into(),
                            vec![],
                            None,
                            None,
                            None,
                        ),
                        (false, true) => push(
                            &mut out,
                            RowStatus::Updated,
                            "Updated: you had not changed it.".into(),
                            vec![],
                            None,
                            Some(mine),
                            Some(theirs),
                        ),
                        (true, false) => push(
                            &mut out,
                            RowStatus::KeptMine,
                            "Your changes are kept: the new version did not change it.".into(),
                            vec![],
                            None,
                            None,
                            None,
                        ),
                        (true, true) => push(
                            &mut out,
                            RowStatus::Conflict,
                            "Changed by you and in the new version.".into(),
                            vec![Choice::KeepMine, Choice::TakeTheirs, Choice::KeepBoth],
                            Some(Choice::KeepMine),
                            Some(mine),
                            Some(theirs),
                        ),
                    }
                }
            },
        }
    }

    // Rules.
    if let Some(rules) = &ctx.setup.rules {
        let mut v = serde_json::to_value(rules).unwrap_or_default();
        Mapper::new(&ids).value(&mut v);
        let theirs = ItemCopy {
            name: "Game rules".into(),
            data: v,
        };
        match (rows.get("rules"), load_rules_row(tx)?) {
            (Some(row), Some(cur)) => {
                let mine = ItemCopy {
                    name: "Game rules".into(),
                    data: serde_json::to_value(&cur).unwrap_or_default(),
                };
                let (c, n) = (hash_of(&mine), hash_of(&theirs));
                let changed = n != row.base_hash;
                let edited =
                    c != row.base_hash || (demo && changed && !still_demo(tx, "game_rules", "1")?);
                let row = |status, message: &str, choices: Vec<Choice>, default, mine, theirs| {
                    UpdateRow {
                        key: "rules".into(),
                        kind: "rules".into(),
                        name: "Game rules".into(),
                        status,
                        message: message.into(),
                        choices,
                        default,
                        mine,
                        theirs,
                    }
                };
                match (edited, changed) {
                    (false, false) => unchanged += 1,
                    (_, true) if c == n => unchanged += 1,
                    (true, true) if demo => out.push(row(
                        RowStatus::KeptMine,
                        "You changed the demo game rules, so the update leaves them as they are.",
                        vec![],
                        None,
                        None,
                        None,
                    )),
                    (false, true) => out.push(row(
                        RowStatus::Updated,
                        "Updated: you had not changed them.",
                        vec![],
                        None,
                        Some(mine),
                        Some(theirs),
                    )),
                    (true, false) => out.push(row(
                        RowStatus::KeptMine,
                        "Your changes are kept: the new version did not change them.",
                        vec![],
                        None,
                        None,
                        None,
                    )),
                    (true, true) => out.push(row(
                        RowStatus::Conflict,
                        "Changed by you and in the new version.",
                        vec![Choice::KeepMine, Choice::TakeTheirs],
                        Some(Choice::KeepMine),
                        Some(mine),
                        Some(theirs),
                    )),
                }
            }
            (None, _) => {}
            (Some(_), None) => {}
        }
    }

    // Sample cards.
    let had_cards = rows.values().any(|r| r.kind == "card");
    let include_cards = opts.include_new_cards.unwrap_or(had_cards);
    let needed = content::needed_cards(ctx.setup, ctx.cards);
    for c in &ctx.cards.cards {
        seen.insert(c.key.clone());
        match rows.get(&c.key) {
            None => {
                if include_cards || needed.contains(&c.key) {
                    out.push(UpdateRow {
                        key: c.key.clone(),
                        kind: "card".into(),
                        name: c.name.clone(),
                        status: RowStatus::Added,
                        message: format!("New sample card in version {}.", m.version),
                        choices: vec![],
                        default: None,
                        mine: None,
                        theirs: None,
                    });
                }
            }
            Some(row) => {
                let Some(mine) = current_card(tx, &row.item_id)? else {
                    continue;
                };
                let Some(theirs) = card_copy(tx, c, &ids, Some(&row.item_id))? else {
                    continue;
                };
                let (cur, new) = (hash_of(&mine), hash_of(&theirs));
                let changed = new != row.base_hash;
                let edited = cur != row.base_hash
                    || (demo && changed && !still_demo(tx, "cards", &row.item_id)?);
                let mk = |status, message: &str, choices: Vec<Choice>, default, mine, theirs| {
                    UpdateRow {
                        key: c.key.clone(),
                        kind: "card".into(),
                        name: c.name.clone(),
                        status,
                        message: message.into(),
                        choices,
                        default,
                        mine,
                        theirs,
                    }
                };
                match (edited, changed) {
                    (false, false) => unchanged += 1,
                    (_, true) if cur == new => unchanged += 1,
                    (true, true) if demo => out.push(mk(
                        RowStatus::KeptMine,
                        "You changed this demo card, so the update leaves it as it is.",
                        vec![],
                        None,
                        None,
                        None,
                    )),
                    (false, true) => out.push(mk(
                        RowStatus::Updated,
                        "Updated: you had not changed it.",
                        vec![],
                        None,
                        Some(mine),
                        Some(theirs),
                    )),
                    (true, false) => out.push(mk(
                        RowStatus::KeptMine,
                        "Your changes are kept.",
                        vec![],
                        None,
                        None,
                        None,
                    )),
                    (true, true) => out.push(mk(
                        RowStatus::Conflict,
                        "Changed by you and in the new version.",
                        vec![Choice::KeepMine, Choice::TakeTheirs],
                        Some(Choice::KeepMine),
                        Some(mine),
                        Some(theirs),
                    )),
                }
            }
        }
    }

    // Effects.
    for (folder, files) in ctx.pkg.effect_folders() {
        let key = format!("effect.{folder}");
        seen.insert(key.clone());
        let mpath = format!("effects/{folder}/{EFFECT_MANIFEST}");
        let raw = ctx.pkg.text(&mpath).unwrap_or_default();
        let id = serde_json::from_str::<Value>(raw)
            .ok()
            .and_then(|v| v["id"].as_str().map(String::from))
            .unwrap_or_default();
        let local = effect_folder(ctx.root, &id);
        let mk = |status, message: String, choices: Vec<Choice>, default| UpdateRow {
            key: key.clone(),
            kind: "effect".into(),
            name: id.clone(),
            status,
            message,
            choices,
            default,
            mine: None,
            theirs: None,
        };
        match (rows.get(&key), local) {
            (_, Some(dir)) if same_effect_files(&files, &dir)? => unchanged += 1,
            (Some(row), Some(dir)) => {
                let cur = std::fs::read(dir.join(EFFECT_MANIFEST))
                    .map(|b| package::hash_bytes(&b))
                    .unwrap_or_default();
                if cur == row.base_hash {
                    out.push(mk(
                        RowStatus::Updated,
                        "The effect's files are replaced with the new version's.".into(),
                        vec![],
                        None,
                    ));
                } else {
                    out.push(mk(
                        RowStatus::Conflict,
                        "You changed this effect, and the new version changes it too.".into(),
                        vec![Choice::KeepMine, Choice::TakeTheirs],
                        Some(Choice::KeepMine),
                    ));
                }
            }
            (None, Some(_)) => out.push(mk(
                RowStatus::KeptMine,
                "The project already has its own copy of this effect, which is kept.".into(),
                vec![],
                None,
            )),
            (_, None) => out.push(mk(
                RowStatus::Added,
                format!("New in version {}.", m.version),
                vec![],
                None,
            )),
        }
    }

    // What the new version no longer has.
    for (key, row) in &rows {
        if seen.contains(key) || key.starts_with("asset:") || key == "rules" {
            continue;
        }
        let (name, edited, kind_ok) = match kind_of(&row.kind) {
            Some(k) => match current_item(tx, k, &row.item_id)? {
                Some(c) => (
                    c.name.clone(),
                    hash_of(&c) != row.base_hash
                        || (demo && !still_demo(tx, k.table(), &row.item_id)?),
                    true,
                ),
                None => continue,
            },
            None if row.kind == "card" => match current_card(tx, &row.item_id)? {
                Some(c) => (c.name.clone(), hash_of(&c) != row.base_hash, false),
                None => continue,
            },
            None if row.kind == "effect" => (row.item_id.clone(), false, false),
            None => continue,
        };
        let (message, choices, default) = if !kind_ok {
            (
                if row.kind == "card" {
                    "Version ".to_string()
                        + &m.version
                        + " no longer has this sample card; it is kept (cards are never deleted)."
                } else {
                    "Version ".to_string()
                        + &m.version
                        + " no longer has this effect; the project keeps its copy."
                },
                vec![],
                None,
            )
        } else if edited && demo {
            (
                format!(
                    "Version {} no longer has it. You changed it, so it is kept as your own item.",
                    m.version
                ),
                vec![Choice::Keep],
                Some(Choice::Keep),
            )
        } else if edited {
            (
                format!(
                    "Version {} no longer has it. You changed it, so it is kept by default.",
                    m.version
                ),
                vec![Choice::Keep, Choice::Remove],
                Some(Choice::Keep),
            )
        } else {
            (
                format!(
                    "Version {} no longer has it. It is removed unless something still uses it.",
                    m.version
                ),
                vec![Choice::Remove, Choice::Keep],
                Some(Choice::Remove),
            )
        };
        out.push(UpdateRow {
            key: key.clone(),
            kind: row.kind.clone(),
            name,
            status: RowStatus::Removed,
            message,
            choices,
            default,
            mine: None,
            theirs: None,
        });
    }

    Ok(Analysis {
        rows: out,
        unchanged,
        include_cards,
    })
}

/// A sample card as the new version would store it: saved and rolled back, so
/// the comparison sees the same normalised values the card table holds.
fn card_copy(
    tx: &Transaction<'_>,
    c: &content::ContentCard,
    ids: &HashMap<String, String>,
    existing: Option<&str>,
) -> CoreResult<Option<ItemCopy>> {
    let Some(card_type_id) = ids.get(&c.card_type).cloned() else {
        return Ok(None);
    };
    if card_type_id.starts_with(PLACEHOLDER) {
        return Ok(Some(ItemCopy {
            name: c.name.clone(),
            data: Value::Object(c.values.clone()),
        }));
    }
    let mut values = Value::Object(c.values.clone());
    Mapper::new(ids).value(&mut values);
    let input = CardInput {
        id: existing.map(String::from),
        card_type_id,
        name: c.name.clone(),
        values: values.as_object().cloned().unwrap_or_default(),
        parked: None,
        template_id: c.template.as_ref().map(|t| ids.get(t).cloned()),
        layout: None,
    };
    tx.execute_batch("SAVEPOINT addon_card_copy")?;
    let saved = cards::save_tx(tx, input, false);
    tx.execute_batch("ROLLBACK TO addon_card_copy; RELEASE addon_card_copy")?;
    Ok(match saved {
        Ok(card) => Some(ItemCopy {
            name: card.name,
            data: serde_json::to_value(&card.values).unwrap_or_default(),
        }),
        Err(_) => Some(ItemCopy {
            name: c.name.clone(),
            data: values,
        }),
    })
}

fn installed_version(project: &Project, id: &str) -> CoreResult<Option<String>> {
    Ok(project
        .db()
        .conn()
        .query_row("SELECT version FROM addons WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?)
}

/// Check a new version against the installed one and list every row.
pub fn plan(project: &Project, pkg: &Package, sandbox: &Sandbox) -> CoreResult<UpdatePlan> {
    plan_inner(project, pkg, sandbox, &UpdateOptions::default())
}

fn plan_inner(
    project: &Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &UpdateOptions,
) -> CoreResult<UpdatePlan> {
    let m = &pkg.manifest;
    let from = installed_version(project, &m.id)?.ok_or_else(|| {
        refuse(format!(
            "{} is not installed in this project, so it cannot be updated",
            m.name
        ))
    })?;
    let base = plan_with(project, pkg, sandbox, true)?;
    let mut blockers = base.blockers;
    let (from_v, to_v) = (
        semver::Version::parse(&from).ok(),
        semver::Version::parse(&m.version).ok(),
    );
    let downgrade = matches!((&from_v, &to_v), (Some(a), Some(b)) if b < a);
    if from_v.is_some() && from_v == to_v {
        blockers.push(format!("version {from} is already installed"));
    }
    let mut rows = vec![];
    let mut unchanged = 0;
    if blockers.is_empty() {
        let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
        let (setup, cards, _) = {
            let conn = project.db().conn();
            without_absent(&conn, &pkg.manifest, &setup, &cards)?
        };
        let root = project.root().to_path_buf();
        let ctx = Ctx {
            root: &root,
            pkg,
            setup: &setup,
            cards: &cards,
            from_version: from.clone(),
            preview: true,
            created: vec![],
            swaps: vec![],
        };
        let analysis = project.db().with_transaction(|tx| {
            let a = analyse(tx, &ctx, opts);
            // Read only: roll back whatever the card normalisation touched.
            Err::<(), _>(CoreError::Cancelled(match a {
                Ok(a) => {
                    rows = a.rows;
                    unchanged = a.unchanged;
                    String::new()
                }
                Err(e) => super::message(e),
            }))
        });
        if let Err(CoreError::Cancelled(msg)) = analysis {
            if !msg.is_empty() {
                blockers.push(msg);
            }
        }
    }
    Ok(UpdatePlan {
        report: base.report,
        from_version: from,
        to_version: m.version.clone(),
        downgrade,
        rows,
        unchanged,
        blockers,
    })
}

fn check(plan: &UpdatePlan, opts: &UpdateOptions) -> CoreResult<()> {
    if !plan.blockers.is_empty() {
        return Err(refuse(format!(
            "the addon cannot be updated: {}",
            plan.blockers.join("; ")
        )));
    }
    let replaces = plan.rows.iter().any(|r| {
        r.status == RowStatus::Conflict
            && opts.choices.get(&r.key).copied().or(r.default) == Some(Choice::TakeTheirs)
    }) || plan.rows.iter().any(|r| {
        r.status == RowStatus::Removed
            && r.default == Some(Choice::Keep)
            && opts.choices.get(&r.key) == Some(&Choice::Remove)
    });
    if (replaces || plan.downgrade) && !opts.confirmed {
        return Err(CoreError::Cancelled(if plan.downgrade {
            format!(
                "going back from version {} to {} needs confirmation",
                plan.from_version, plan.to_version
            )
        } else {
            "replacing your changes needs confirmation".into()
        }));
    }
    for (key, choice) in &opts.choices {
        if let Some(r) = plan.rows.iter().find(|r| &r.key == key) {
            if !r.choices.contains(choice) {
                return Err(refuse(format!(
                    "{} cannot use that choice",
                    describe(&r.kind, &r.name)
                )));
            }
        }
    }
    Ok(())
}

/// The real update inside a transaction that is rolled back.
pub fn preview(
    project: &Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &UpdateOptions,
) -> CoreResult<UpdateReport> {
    let plan = plan_inner(project, pkg, sandbox, opts)?;
    check(
        &plan,
        &UpdateOptions {
            confirmed: true,
            ..opts.clone()
        },
    )?;
    let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
    let (setup, cards, _) = {
        let conn = project.db().conn();
        without_absent(&conn, &pkg.manifest, &setup, &cards)?
    };
    let root = project.root().to_path_buf();
    let mut ctx = Ctx {
        root: &root,
        pkg,
        setup: &setup,
        cards: &cards,
        from_version: plan.from_version.clone(),
        preview: true,
        created: vec![],
        swaps: vec![],
    };
    let mut out = None;
    let r = project.db().with_transaction(|tx| {
        out = Some(update_tx(tx, &mut ctx, opts)?);
        Err::<(), _>(CoreError::Cancelled("preview".into()))
    });
    match (r, out) {
        (Err(CoreError::Cancelled(_)), Some(report)) => Ok(report),
        (Err(e), _) => Err(e),
        (Ok(()), _) => Err(CoreError::Other("preview did not roll back".into())),
    }
}

/// Update the addon. A `pre-addon-update` backup is written first; the
/// database changes are one transaction, and effect folders are swapped only
/// after it commits (replaced folders go to `backups/trash/`).
pub fn update(
    project: &mut Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &UpdateOptions,
) -> CoreResult<UpdateReport> {
    if project.is_read_only() {
        return Err(refuse("project is open read-only"));
    }
    let plan = plan_inner(project, pkg, sandbox, opts)?;
    check(&plan, opts)?;
    let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
    let (setup, cards, _) = {
        let conn = project.db().conn();
        without_absent(&conn, &pkg.manifest, &setup, &cards)?
    };
    let backup = crate::backup::create_safety_backup(project, "addon-update")?;
    let root = project.root().to_path_buf();
    let mut ctx = Ctx {
        root: &root,
        pkg,
        setup: &setup,
        cards: &cards,
        from_version: plan.from_version.clone(),
        preview: false,
        created: vec![],
        swaps: vec![],
    };
    let result = project
        .db()
        .with_transaction(|tx| update_tx(tx, &mut ctx, opts));
    let mut report = match result {
        Ok(r) => r,
        Err(e) => {
            for p in ctx.created.iter().rev() {
                if p.is_dir() {
                    let _ = std::fs::remove_dir_all(p);
                } else {
                    let _ = std::fs::remove_file(p);
                }
            }
            return Err(e);
        }
    };
    // Swap effect folders now that the database has the new version.
    let trash = root.join("backups").join("trash");
    for (staged, target) in &ctx.swaps {
        match target {
            Some(old) => {
                std::fs::create_dir_all(&trash).at(&trash)?;
                let name = old
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let moved = unique_path(&trash.join(format!("{}-effect-{name}", now_stamp())));
                std::fs::rename(old, &moved).at(old)?;
                std::fs::rename(staged, old).at(staged)?;
            }
            None => {
                let name = staged
                    .file_name()
                    .map(|n| {
                        n.to_string_lossy()
                            .trim_start_matches(".update-")
                            .to_string()
                    })
                    .unwrap_or_default();
                let dest = unique_path(&root.join("effects").join(name));
                std::fs::rename(staged, &dest).at(staged)?;
            }
        }
    }
    report.backup = Some(backup);
    project.sync_addons()?;
    Ok(report)
}

fn update_tx(
    tx: &Transaction<'_>,
    ctx: &mut Ctx<'_>,
    opts: &UpdateOptions,
) -> CoreResult<UpdateReport> {
    let m = &ctx.pkg.manifest;
    let demo = is_demo_pkg(ctx.pkg);
    let analysis = analyse(tx, ctx, opts)?;
    let choice = |r: &UpdateRow| opts.choices.get(&r.key).copied().or(r.default);
    let mut report = UpdateReport {
        addon_id: m.id.clone(),
        name: m.name.clone(),
        from_version: ctx.from_version.clone(),
        to_version: m.version.clone(),
        preview: ctx.preview,
        ..Default::default()
    };
    let now = now_iso();
    tx.execute(
        "UPDATE addons SET version = ?2, name = ?3, type = ?4, manifest = ?5, package_hash = ?6, updated_at = ?7 WHERE id = ?1",
        params![
            m.id,
            m.version,
            m.name,
            match m.kind {
                AddonType::Game => "game",
                AddonType::Pack => "pack",
            },
            serde_json::to_string(m).unwrap_or_default(),
            package_hash(ctx.pkg),
            now
        ],
    )?;
    let rows = rows_of(tx, &m.id)?;

    // 1. Assets: copy files that are new; the addon's asset rows follow the package.
    let mut ids = id_map(tx, ctx.pkg, &rows, false)?;
    for e in ctx.pkg.assets() {
        let EntryKind::Asset(kind, t) = &e.kind else {
            continue;
        };
        let key = format!("asset:{}", e.path);
        if !ids.contains_key(&e.path) {
            let file_name = e.path.rsplit('/').next().unwrap_or_default();
            let stem = Path::new(file_name)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let mut rel = format!("assets/{}/{stem}.{}", kind.as_str(), t.extension());
            let mut n = 2;
            loop {
                let in_db: i64 = tx.query_row(
                    "SELECT count(*) FROM assets WHERE relative_path = ?1",
                    [&rel],
                    |r| r.get(0),
                )?;
                if in_db == 0 && !ctx.root.join(&rel).exists() {
                    break;
                }
                rel = format!("assets/{}/{stem}-{n}.{}", kind.as_str(), t.extension());
                n += 1;
            }
            if !ctx.preview {
                let bytes = package::read_entry(ctx.pkg, e)?;
                let dest = ctx.root.join(&rel);
                if let Some(dir) = dest.parent() {
                    std::fs::create_dir_all(dir).at(dir)?;
                }
                atomic_write(&dest, &bytes)?;
                ctx.created.push(dest);
            }
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![id, kind.as_str(), rel, file_name, e.hash.trim_start_matches("sha256:"), e.size as i64, t.mime(), now],
            )?;
            ids.insert(e.path.clone(), id);
            report.assets_added += 1;
        }
        let id = ids[&e.path].clone();
        forget(tx, &m.id, &key)?;
        record(
            tx,
            &m.id,
            &key,
            "asset",
            &id,
            &m.version,
            &json!({ "path": e.path }).to_string(),
            &e.hash,
        )?;
    }

    // 2. Ids for new cards first (abilities and cards can name them); a new
    // card whose name the project already has is the project's card.
    let mut new_cards: HashSet<String> = HashSet::new();
    for r in analysis
        .rows
        .iter()
        .filter(|r| r.kind == "card" && r.status == RowStatus::Added)
    {
        let Some(c) = ctx.cards.cards.iter().find(|c| c.key == r.key) else {
            continue;
        };
        let same_name: Option<String> = tx
            .query_row(
                "SELECT id FROM cards WHERE name = ?1 COLLATE NOCASE AND deleted_at IS NULL LIMIT 1",
                [c.name.trim()],
                |r| r.get(0),
            )
            .optional()?;
        match same_name {
            Some(id) => {
                ids.insert(c.key.clone(), id);
            }
            None => {
                // New demo cards keep the demo's own ids, as when the demo is added.
                let own = match (&c.id, demo) {
                    (Some(id), true) => {
                        let n: i64 =
                            tx.query_row("SELECT count(*) FROM cards WHERE id = ?1", [id], |r| {
                                r.get(0)
                            })?;
                        (n == 0).then(|| id.clone())
                    }
                    _ => None,
                };
                ids.insert(
                    c.key.clone(),
                    own.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                );
                new_cards.insert(c.key.clone());
            }
        }
    }

    // 2b. Ids for items that are added, added back or copied.
    let existing = existing_items(tx)?;
    let mut taken: HashMap<SetupKind, HashSet<String>> = existing
        .iter()
        .map(|(k, m)| (*k, m.keys().cloned().collect()))
        .collect();
    let by_key: HashMap<&str, &ContentItem> = ctx
        .setup
        .items
        .iter()
        .map(|i| (i.key.as_str(), i))
        .collect();
    let mut inserts: Vec<(&ContentItem, String, String, Option<String>)> = vec![]; // item, id, name, detached old id
    for r in &analysis.rows {
        let Some(kind) = kind_of(&r.kind) else {
            continue;
        };
        let Some(it) = by_key.get(r.key.as_str()) else {
            continue;
        };
        let add = match (r.status, choice(r)) {
            (RowStatus::Added, _) | (RowStatus::Missing, Some(Choice::AddBack)) => Some(None),
            (RowStatus::Conflict, Some(Choice::KeepBoth)) => {
                Some(rows.get(&r.key).map(|x| x.item_id.clone()))
            }
            _ => None,
        };
        let Some(detached) = add else { continue };
        let t = taken.entry(kind).or_default();
        let name = if t.contains(&it.name.trim().to_lowercase()) {
            renamed(it.name.trim(), &m.name, t)
        } else {
            it.name.trim().to_string()
        };
        t.insert(name.to_lowercase());
        let id = uuid::Uuid::new_v4().to_string();
        ids.insert(it.key.clone(), id.clone());
        inserts.push((it, id, name, detached));
    }
    let reverse: HashMap<String, String> =
        ids.iter().map(|(k, v)| (v.clone(), k.clone())).collect();
    let fail = |what: String, e: CoreError| {
        refuse(keyed(
            format!("nothing was updated: {what}: {}", super::message(e)),
            &reverse,
        ))
    };

    // 3. Rules.
    let mut rules_written = false;
    report.rules = if ctx.setup.rules.is_some() {
        if rows.contains_key("rules") {
            "The game rules are unchanged.".into()
        } else {
            "This project's own game rules were kept.".into()
        }
    } else {
        String::new()
    };
    if let Some(r) = analysis.rows.iter().find(|r| r.kind == "rules") {
        let rules = ctx
            .setup
            .rules
            .as_ref()
            .expect("a rules row comes from the package's rules");
        let mut v = serde_json::to_value(rules).unwrap_or_default();
        Mapper::new(&ids).value(&mut v);
        let new_rules: GameRules =
            serde_json::from_value(v).map_err(|e| refuse(format!("game rules: {e}")))?;
        validate::rules(&new_rules)?;
        let copy = ItemCopy {
            name: "Game rules".into(),
            data: serde_json::to_value(&new_rules).unwrap_or_default(),
        };
        match (r.status, choice(r)) {
            (RowStatus::Updated, _) | (RowStatus::Conflict, Some(Choice::TakeTheirs)) => {
                let mut stored = new_rules.clone();
                crate::setup::linked::keep(tx, &mut stored)?;
                tx.execute(
                    "UPDATE game_rules SET data = ?1, is_demo = ?3, updated_at = ?2 WHERE id = 1",
                    params![
                        serde_json::to_string(&stored).unwrap_or_default(),
                        now,
                        demo as i64
                    ],
                )?;
                rules_written = true;
                report.rules = "The game rules were updated.".into();
            }
            (RowStatus::Conflict, _) => report.rules = "Your game rules were kept.".into(),
            _ => report.rules = "Your changes to the game rules were kept.".into(),
        }
        set_base(tx, &m.id, "rules", "rules", "1", &m.version, &copy)?;
    }

    // 4. Items.
    let mut templates_touched: Vec<(String, String)> = vec![];
    for (it, id, name, detached) in &inserts {
        let what = format!("{} \"{}\"", it.kind.label(), it.name);
        let copy = new_copy(it, &ids).map_err(|e| fail(what.clone(), e))?;
        let table = it.kind.table();
        let next: i64 = tx.query_row(
            &format!("SELECT coalesce(max(sort_order), -1) + 1 FROM {table}"),
            [],
            |r| r.get(0),
        )?;
        tx.execute(
            &format!("INSERT INTO {table}(id, name, sort_order, is_demo, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?6, ?4, ?5, ?5)"),
            params![id, name, next, copy.data.to_string(), now, demo as i64],
        )?;
        let stored = ItemCopy {
            name: name.clone(),
            data: copy.data,
        };
        set_base(
            tx,
            &m.id,
            &it.key,
            kind_code(it.kind),
            id,
            &m.version,
            &stored,
        )?;
        if it.kind == SetupKind::Template {
            templates_touched.push((id.clone(), name.clone()));
        }
        match detached {
            Some(_) => report.added.push(format!(
                "{} \"{name}\" (the new version, beside yours)",
                it.kind.label()
            )),
            None if name.trim() != it.name.trim() => {
                report
                    .added
                    .push(format!("{} \"{}\" as \"{name}\"", it.kind.label(), it.name))
            }
            None => report.added.push(format!("{} \"{name}\"", it.kind.label())),
        }
    }
    for r in &analysis.rows {
        let Some(kind) = kind_of(&r.kind) else {
            continue;
        };
        let Some(it) = by_key.get(r.key.as_str()) else {
            continue;
        };
        let Some(row) = rows.get(&r.key) else {
            continue;
        };
        let what = describe(&r.kind, &r.name);
        match (r.status, choice(r)) {
            (RowStatus::Updated, _) | (RowStatus::Conflict, Some(Choice::TakeTheirs)) => {
                let mut copy = new_copy(it, &ids).map_err(|e| fail(what.clone(), e))?;
                if !free_name(tx, kind, &copy.name, &row.item_id)? {
                    copy.name = get_item(tx, kind, &row.item_id)?
                        .map(|i| i.name)
                        .unwrap_or(copy.name);
                }
                tx.execute(
                    &format!("UPDATE {} SET name = ?2, data = ?3, is_demo = ?5, updated_at = ?4 WHERE id = ?1", kind.table()),
                    params![row.item_id, copy.name, copy.data.to_string(), now, demo as i64],
                )?;
                set_base(tx, &m.id, &r.key, &r.kind, &row.item_id, &m.version, &copy)?;
                if kind == SetupKind::Template {
                    templates_touched.push((row.item_id.clone(), copy.name.clone()));
                }
                report.updated.push(describe(&r.kind, &copy.name));
            }
            (RowStatus::Conflict, Some(Choice::KeepBoth)) => {
                // The addon's key now belongs to the copy; the person's item is theirs alone.
                report.detached.push(format!(
                    "{what}: kept as your own item, beside the new version"
                ));
            }
            (RowStatus::Conflict, _) => {
                // Keep mine: the new version becomes the base, so the item still counts as edited.
                let copy = new_copy(it, &ids).map_err(|e| fail(what.clone(), e))?;
                set_base(tx, &m.id, &r.key, &r.kind, &row.item_id, &m.version, &copy)?;
                report.kept.push(format!("{what} (your version)"));
            }
            (RowStatus::KeptMine, _) => report.kept.push(format!("{what} (your changes)")),
            (RowStatus::Missing, Some(Choice::Skip)) | (RowStatus::Missing, None) => {
                forget(tx, &m.id, &r.key)?;
                report.skipped.push(format!("{what} (you deleted it)"));
            }
            _ => {}
        }
    }
    for (id, name) in &templates_touched {
        let v = templates::publish_tx(tx, id, &format!("From {} {}", m.name, m.version))?;
        report
            .templates_published
            .push(format!("\"{name}\" version {v}"));
    }

    // 5. Items the new version no longer has.
    let mut to_remove: Vec<(SetupKind, String, String, String)> = vec![];
    for r in analysis
        .rows
        .iter()
        .filter(|r| r.status == RowStatus::Removed)
    {
        let Some(row) = rows.get(&r.key) else {
            continue;
        };
        match (kind_of(&r.kind), choice(r)) {
            (Some(kind), Some(Choice::Remove)) => {
                to_remove.push((kind, row.item_id.clone(), r.key.clone(), r.name.clone()))
            }
            (Some(_), _) => {
                forget(tx, &m.id, &r.key)?;
                report.detached.push(format!(
                    "{}: kept as your own item",
                    describe(&r.kind, &r.name)
                ));
            }
            (None, _) => {
                forget(tx, &m.id, &r.key)?;
                report
                    .detached
                    .push(format!("{}: kept", describe(&r.kind, &r.name)));
            }
        }
    }
    remove_items(
        tx,
        &m.id,
        to_remove,
        &mut report.removed,
        &mut report.detached,
    )?;

    // 6. Everything written must resolve.
    let state = State::load(tx)?;
    let touched: HashSet<String> = ids.values().cloned().collect();
    let broken: Vec<String> = refs::collect(&state)
        .into_iter()
        .filter(|r| {
            touched.contains(&r.from.source_id)
                || (rules_written
                    && (r.from.source_kind == "rules"
                        || matches!(r.target, Target::Zone(_) | Target::Phase(_))))
        })
        .filter(|r| !state.resolves(&r.target))
        .map(|r| {
            keyed(
                format!(
                    "{}: {}",
                    r.from.describe(),
                    state.describe_missing(&r.target)
                ),
                &reverse,
            )
        })
        .collect();
    if !broken.is_empty() {
        return Err(refuse(format!(
            "nothing was updated: {}",
            broken.join("; ")
        )));
    }

    // 7. Sample cards.
    let by_card: HashMap<&str, &content::ContentCard> = ctx
        .cards
        .cards
        .iter()
        .map(|c| (c.key.as_str(), c))
        .collect();
    for r in analysis.rows.iter().filter(|r| r.kind == "card") {
        let Some(c) = by_card.get(r.key.as_str()) else {
            if r.status == RowStatus::Removed {
                forget(tx, &m.id, &r.key)?;
            }
            continue;
        };
        let apply = matches!(
            (r.status, choice(r)),
            (RowStatus::Updated, _)
                | (RowStatus::Conflict, Some(Choice::TakeTheirs))
                | (RowStatus::Added, _)
        );
        let existing = rows.get(&r.key).map(|x| x.item_id.clone());
        if !apply {
            if r.status == RowStatus::Conflict {
                if let (Some(id), Some(copy)) =
                    (&existing, card_copy(tx, c, &ids, existing.as_deref())?)
                {
                    set_base(tx, &m.id, &r.key, "card", id, &m.version, &copy)?;
                }
                report
                    .kept
                    .push(format!("card \"{}\" (your version)", r.name));
            } else if r.status == RowStatus::KeptMine {
                report
                    .kept
                    .push(format!("card \"{}\" (your changes)", r.name));
            }
            continue;
        }
        if r.status == RowStatus::Added && !new_cards.contains(&c.key) {
            report.skipped.push(format!(
                "card \"{}\" (a card with this name is already in the project)",
                c.name
            ));
            continue;
        }
        let Some(card_type_id) = ids.get(&c.card_type).cloned() else {
            report.skipped.push(format!(
                "card \"{}\" (its card type is not in the project)",
                c.name
            ));
            continue;
        };
        let mut values = Value::Object(c.values.clone());
        Mapper::new(&ids).value(&mut values);
        let is_new = existing.is_none();
        let input = CardInput {
            id: existing.clone().or_else(|| ids.get(&c.key).cloned()),
            card_type_id,
            name: c.name.clone(),
            values: values.as_object().cloned().unwrap_or_default(),
            parked: None,
            template_id: c.template.as_ref().map(|t| ids.get(t).cloned()),
            layout: None,
        };
        tx.execute_batch("SAVEPOINT addon_card")?;
        let saved = if demo {
            // Demo cards stay demo cards.
            cards::save_tx(tx, input, true)
        } else if is_new {
            cards::insert_with_id_tx(tx, input)
        } else {
            cards::save_tx(tx, input, false)
        };
        match saved {
            Ok(card) => {
                tx.execute_batch("RELEASE addon_card")?;
                let copy = ItemCopy {
                    name: card.name.clone(),
                    data: serde_json::to_value(&card.values).unwrap_or_default(),
                };
                set_base(tx, &m.id, &r.key, "card", &card.id, &m.version, &copy)?;
                if existing.is_some() {
                    report.cards_updated += 1;
                } else {
                    report.cards_added += 1;
                }
            }
            Err(e) => {
                tx.execute_batch("ROLLBACK TO addon_card; RELEASE addon_card")?;
                report.skipped.push(keyed(
                    format!("card \"{}\" ({})", c.name, super::message(e)),
                    &reverse,
                ));
            }
        }
    }
    if !analysis.include_cards && ctx.cards.cards.iter().any(|c| !rows.contains_key(&c.key)) {
        report
            .warnings
            .push("the new version's new sample cards were not added".into());
    }

    // 8. Effects: stage the new folders; they are swapped in after the commit.
    let folders = ctx.pkg.effect_folders();
    for r in analysis.rows.iter().filter(|r| r.kind == "effect") {
        let folder = r.key.trim_start_matches("effect.");
        let Some(files) = folders.get(folder) else {
            continue;
        };
        let replace = matches!(
            (r.status, choice(r)),
            (RowStatus::Updated, _)
                | (RowStatus::Conflict, Some(Choice::TakeTheirs))
                | (RowStatus::Added, _)
        );
        let raw = ctx
            .pkg
            .text(&format!("effects/{folder}/{EFFECT_MANIFEST}"))
            .unwrap_or_default();
        if replace {
            if !ctx.preview {
                let staged =
                    unique_path(&ctx.root.join("effects").join(format!(".update-{folder}")));
                std::fs::create_dir_all(&staged).at(&staged)?;
                ctx.created.push(staged.clone());
                for f in files {
                    let EntryKind::EffectFile { file, .. } = &f.kind else {
                        continue;
                    };
                    atomic_write(&staged.join(file), &package::read_entry(ctx.pkg, f)?)?;
                }
                let target = if r.status == RowStatus::Added {
                    None
                } else {
                    effect_folder(ctx.root, &r.name)
                };
                ctx.swaps.push((staged, target));
            }
            if r.status == RowStatus::Added {
                report.effects_added.push(r.name.clone());
            } else {
                report.effects_updated.push(r.name.clone());
            }
        } else if r.status == RowStatus::Conflict {
            report
                .kept
                .push(format!("effect \"{}\" (your version)", r.name));
        }
        if r.status != RowStatus::KeptMine {
            forget(tx, &m.id, &r.key)?;
            record(
                tx,
                &m.id,
                &r.key,
                "effect",
                &r.name,
                &m.version,
                raw,
                &package::hash_bytes(raw.as_bytes()),
            )?;
        }
    }

    Database::audit(
        tx,
        "addon.update",
        &m.id,
        &json!({ "from": ctx.from_version, "to": m.version, "updated": report.updated.len(), "added": report.added.len(), "removed": report.removed.len() }),
    )?;
    Ok(report)
}

/// Delete items (in passes, because removing one can free another); items
/// that something still uses are kept and detached, with the reason.
fn remove_items(
    tx: &Transaction<'_>,
    addon: &str,
    mut items: Vec<(SetupKind, String, String, String)>,
    removed: &mut Vec<String>,
    kept: &mut Vec<String>,
) -> CoreResult<()> {
    let mut reasons: HashMap<String, String> = HashMap::new();
    loop {
        let mut progress = false;
        let mut left = vec![];
        for (kind, id, key, name) in items {
            tx.execute_batch("SAVEPOINT addon_remove")?;
            match delete_item_tx(tx, kind, &id) {
                Ok(_) => {
                    tx.execute_batch("RELEASE addon_remove")?;
                    forget(tx, addon, &key)?;
                    removed.push(format!("{} \"{name}\"", kind.label()));
                    progress = true;
                }
                Err(CoreError::Validation(msg)) => {
                    tx.execute_batch("ROLLBACK TO addon_remove; RELEASE addon_remove")?;
                    reasons.insert(key.clone(), msg);
                    left.push((kind, id, key, name));
                }
                Err(CoreError::NotFound(_)) => {
                    tx.execute_batch("ROLLBACK TO addon_remove; RELEASE addon_remove")?;
                    forget(tx, addon, &key)?;
                }
                Err(e) => return Err(e),
            }
        }
        items = left;
        if !progress || items.is_empty() {
            break;
        }
    }
    for (kind, _, key, name) in items {
        forget(tx, addon, &key)?;
        let why = reasons
            .get(&key)
            .map(|m| short_reason(m))
            .unwrap_or_else(|| "it is still in use".into());
        kept.push(format!("{} \"{name}\": {why}", kind.label()));
    }
    Ok(())
}

/// "X is still used by card "A" (field Element), card "B" (card type).
/// Remove those uses first" becomes "still used by card "A", card "B"".
fn short_reason(msg: &str) -> String {
    let m = msg.trim_end_matches('.');
    let m = m.strip_suffix(". Remove those uses first").unwrap_or(m);
    let Some(i) = m.find(" used by ") else {
        return m.to_string();
    };
    let mut users: Vec<String> = vec![];
    let mut depth = 0;
    let mut cur = String::new();
    for ch in m[i + " used by ".len()..].chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                let u = cur.trim().to_string();
                if !u.is_empty() && !users.contains(&u) {
                    users.push(u);
                }
                cur.clear();
            }
            _ if depth == 0 => cur.push(ch),
            _ => {}
        }
    }
    let u = cur.trim().to_string();
    if !u.is_empty() && !users.contains(&u) {
        users.push(u);
    }
    format!("still used by {}", users.join(", "))
}

// ------------------------------------------------------------------ removal

/// Remove an installed addon. Items the person edited, and items something
/// else still uses, are kept as ordinary project items; sample cards the
/// person edited are kept too. Needs `confirmed`.
pub fn remove(project: &mut Project, addon_id: &str, confirmed: bool) -> CoreResult<RemovalReport> {
    if !confirmed {
        return Err(CoreError::Cancelled(
            "removing an addon needs confirmation".into(),
        ));
    }
    if project.is_read_only() {
        return Err(refuse("project is open read-only"));
    }
    if addon_id == super::demo::DEMO_ADDON_ID {
        let r = crate::setup::demo::remove(project, true)?;
        project.sync_addons()?;
        return Ok(RemovalReport {
            addon_id: addon_id.into(),
            name: "Demo content".into(),
            removed: r.removed,
            kept: r.kept,
            rules_removed: r.rules_removed,
            ..Default::default()
        });
    }
    let backup = crate::backup::create_safety_backup(project, "addon-remove")?;
    let root = project.root().to_path_buf();
    let mut effects = vec![];
    let mut report = project
        .db()
        .with_transaction(|tx| remove_tx(tx, &root, addon_id, &mut effects))?;
    report.backup = Some(backup);
    // Files go last, once nothing refers to them any more.
    let trash = root.join("backups").join("trash");
    for (id, folder) in effects {
        std::fs::create_dir_all(&trash).at(&trash)?;
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let moved = unique_path(&trash.join(format!("{}-effect-{name}", now_stamp())));
        std::fs::rename(&folder, &moved).at(&folder)?;
        report.effects_removed.push(id);
    }
    let asset_ids: Vec<String> = std::mem::take(&mut report.unused_assets);
    for id in asset_ids {
        if crate::assets::remove(project, &id, true).is_ok() {
            report.assets_removed += 1;
        }
    }
    project.sync_addons()?;
    Ok(report)
}

/// What removing the addon would do, without changing anything.
pub fn removal_preview(project: &Project, addon_id: &str) -> CoreResult<RemovalReport> {
    if addon_id == super::demo::DEMO_ADDON_ID {
        return Err(refuse(
            "the demo content is removed from Game setup (Remove demo content)",
        ));
    }
    let root = project.root().to_path_buf();
    let mut out = None;
    let mut effects = vec![];
    let r = project.db().with_transaction(|tx| {
        out = Some(remove_tx(tx, &root, addon_id, &mut effects)?);
        Err::<(), _>(CoreError::Cancelled("preview".into()))
    });
    match (r, out) {
        (Err(CoreError::Cancelled(_)), Some(mut report)) => {
            report.preview = true;
            report.effects_removed = effects.into_iter().map(|(id, _)| id).collect();
            report.assets_removed = std::mem::take(&mut report.unused_assets).len();
            Ok(report)
        }
        (Err(e), _) => Err(e),
        (Ok(()), _) => Err(CoreError::Other("preview did not roll back".into())),
    }
}

fn remove_tx(
    tx: &Transaction<'_>,
    root: &Path,
    addon_id: &str,
    effects_out: &mut Vec<(String, PathBuf)>,
) -> CoreResult<RemovalReport> {
    let name: String = tx
        .query_row("SELECT name FROM addons WHERE id = ?1", [addon_id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| refuse(format!("the addon {addon_id} is not installed")))?;
    // Refused while another installed addon needs it.
    let needed_by: Vec<String> = {
        let mut st = tx.prepare("SELECT name, manifest FROM addons WHERE id <> ?1")?;
        let rows = st.query_map([addon_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = vec![];
        for row in rows {
            let (n, manifest) = row?;
            let v: Value = serde_json::from_str(&manifest).unwrap_or_default();
            if v["dependencies"].as_array().is_some_and(|a| {
                a.iter()
                    .any(|d| d["id"] == json!(addon_id) && d["optional"] != json!(true))
            }) {
                out.push(n);
            }
        }
        out
    };
    if !needed_by.is_empty() {
        return Err(refuse(format!(
            "{name} cannot be removed while {} need it; remove those first",
            needed_by.join(", ")
        )));
    }
    // A sample card is deleted only if nothing that stays names it (a kept
    // ability that creates it as a token, say). Whether something stays is
    // known only after the attempt, so a card found named afterwards is kept
    // and the attempt runs again.
    let mut keep: HashMap<String, String> = HashMap::new();
    loop {
        tx.execute_batch("SAVEPOINT addon_remove_all")?;
        let mut effects = vec![];
        let mut deleted = vec![];
        let report = remove_attempt(tx, root, addon_id, &name, &keep, &mut effects, &mut deleted)?;
        let named = cards_named_by_others(tx, &deleted)?;
        if named.is_empty() {
            tx.execute_batch("RELEASE addon_remove_all")?;
            effects_out.extend(effects);
            return Ok(report);
        }
        tx.execute_batch("ROLLBACK TO addon_remove_all; RELEASE addon_remove_all")?;
        let before = keep.len();
        keep.extend(named);
        if keep.len() == before {
            return Err(CoreError::Other("removal did not settle".into()));
        }
    }
}

/// Of `ids`, the cards that some item, the rules or another card still names,
/// with who names them.
fn cards_named_by_others(
    tx: &Transaction<'_>,
    ids: &[String],
) -> CoreResult<HashMap<String, String>> {
    let mut out: HashMap<String, String> = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let known: HashSet<String> = ids.iter().cloned().collect();
    let state = State::load(tx)?;
    let note = |v: &Value, who: String, out: &mut HashMap<String, String>| {
        let mut found = BTreeSet::new();
        content::named_in(v, &known, &mut found);
        for id in found {
            out.entry(id).or_insert_with(|| who.clone());
        }
    };
    for k in SetupKind::ALL {
        for it in crate::setup::list_items(tx, k)? {
            note(&it.data, format!("{} \"{}\"", k.label(), it.name), &mut out);
        }
    }
    note(
        &serde_json::to_value(&state.rules).unwrap_or_default(),
        "the game rules".into(),
        &mut out,
    );
    for c in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
        note(
            &Value::Object(c.values.clone()),
            format!("card \"{}\"", c.name),
            &mut out,
        );
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn remove_attempt(
    tx: &Transaction<'_>,
    root: &Path,
    addon_id: &str,
    name: &str,
    keep: &HashMap<String, String>,
    effects_out: &mut Vec<(String, PathBuf)>,
    deleted_cards: &mut Vec<String>,
) -> CoreResult<RemovalReport> {
    let mut report = RemovalReport {
        addon_id: addon_id.into(),
        name: name.to_string(),
        ..Default::default()
    };
    let rows = rows_of(tx, addon_id)?;
    // Judged before anything is deleted: deleting items tidies their soft
    // references out of the rules, which is not an edit by the person.
    let rules_edited = match (rows.get("rules"), load_rules_row(tx)?) {
        (Some(row), Some(cur)) => {
            let mine = ItemCopy {
                name: "Game rules".into(),
                data: serde_json::to_value(&cur).unwrap_or_default(),
            };
            Some(hash_of(&mine) != row.base_hash)
        }
        _ => None,
    };

    // Sample cards the person did not edit.
    for (key, row) in rows.iter().filter(|(_, r)| r.kind == "card") {
        if let Some(c) = current_card(tx, &row.item_id)? {
            if let Some(who) = keep.get(&row.item_id) {
                report
                    .kept
                    .push(format!("card \"{}\": still used by {who}", c.name));
            } else if hash_of(&c) == row.base_hash {
                tx.execute("DELETE FROM cards WHERE id = ?1", [&row.item_id])?;
                deleted_cards.push(row.item_id.clone());
                report.removed.push(format!("card \"{}\"", c.name));
            } else {
                report
                    .kept
                    .push(format!("card \"{}\": you changed it", c.name));
            }
        }
        forget(tx, addon_id, key)?;
    }

    // Setup items: untouched ones go unless something uses them.
    let mut candidates = vec![];
    for (key, row) in &rows {
        let Some(kind) = kind_of(&row.kind) else {
            continue;
        };
        let Some(c) = current_item(tx, kind, &row.item_id)? else {
            forget(tx, addon_id, key)?;
            continue;
        };
        if hash_of(&c) == row.base_hash {
            candidates.push((kind, row.item_id.clone(), key.clone(), c.name));
        } else {
            forget(tx, addon_id, key)?;
            report
                .kept
                .push(format!("{} \"{}\": you changed it", kind.label(), c.name));
        }
    }
    remove_items(
        tx,
        addon_id,
        candidates.clone(),
        &mut report.removed,
        &mut report.kept,
    )?;

    // Rules: removed if untouched and nothing left uses their zones or phases.
    if let Some(edited) = rules_edited {
        {
            if edited {
                report.kept.push("the game rules: you changed them".into());
            } else {
                let state = State::load(tx)?;
                let needed = refs::collect(&state).into_iter().any(|r| {
                    r.from.source_kind != "rules"
                        && matches!(r.target, Target::Zone(_) | Target::Phase(_))
                });
                if needed {
                    report.kept.push(
                        "the game rules: items you kept still use their zones or phases".into(),
                    );
                } else {
                    tx.execute("DELETE FROM game_rules WHERE id = 1", [])?;
                    report.rules_removed = true;
                    // Items that only the rules held on to can go now.
                    let mut again = vec![];
                    for (kind, id, key, n) in &candidates {
                        if get_item(tx, *kind, id)?.is_some()
                            && report
                                .kept
                                .iter()
                                .any(|k| k.starts_with(&format!("{} \"{n}\"", kind.label())))
                        {
                            again.push((*kind, id.clone(), key.clone(), n.clone()));
                        }
                    }
                    if !again.is_empty() {
                        let mut removed_now = vec![];
                        let mut kept_now = vec![];
                        remove_items(tx, addon_id, again.clone(), &mut removed_now, &mut kept_now)?;
                        for (kind, _, _, n) in &again {
                            let prefix = format!("{} \"{n}\"", kind.label());
                            if removed_now.iter().any(|r| r == &prefix) {
                                report.kept.retain(|k| !k.starts_with(&prefix));
                            }
                        }
                        report.removed.extend(removed_now);
                    }
                }
            }
        }
    }

    // Effects nothing uses any more, and only if the person did not change them.
    let state = State::load(tx)?;
    let used: BTreeSet<String> = crate::effects::usage::used_ids(&state)
        .into_iter()
        .collect();
    for row in rows.values().filter(|r| r.kind == "effect") {
        let Some(folder) = effect_folder(root, &row.item_id) else {
            continue;
        };
        let cur = std::fs::read(folder.join(EFFECT_MANIFEST))
            .map(|b| package::hash_bytes(&b))
            .unwrap_or_default();
        if used.contains(&row.item_id) {
            report
                .kept
                .push(format!("effect \"{}\": still used", row.item_id));
        } else if cur != row.base_hash {
            report
                .kept
                .push(format!("effect \"{}\": you changed it", row.item_id));
        } else {
            effects_out.push((row.item_id.clone(), folder));
        }
    }
    // Assets the addon added that nothing uses any more.
    for row in rows.values().filter(|r| r.kind == "asset") {
        if refs::usages_of(&state, &Target::Asset(row.item_id.clone())).is_empty() {
            report.unused_assets.push(row.item_id.clone());
        }
    }

    tx.execute("DELETE FROM addons WHERE id = ?1", [addon_id])?;
    Database::audit(
        tx,
        "addon.remove",
        addon_id,
        &json!({ "removed": report.removed.len(), "kept": report.kept.len() }),
    )?;
    Ok(report)
}
