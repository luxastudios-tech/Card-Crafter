//! The built-in demo content as the official addon `cardforge.demo`.
//!
//! The demo stays one file (`demo/demo.json`, a rule set), so the UI tests
//! and the demo decks keep reading the same data. This module turns it into
//! an addon package in memory: item ids become item keys (the original ids
//! are kept as preferred ids, so demo decks still find their cards), and the
//! package goes through the same reader, checks and install as any addon.

use super::content::{CARDS_FORMAT, SETUP_FORMAT};
use super::install::{self, InstallOptions, InstallReport, NameChoice};
use super::package::{self, Package};
use super::update;
use crate::error::{CoreError, CoreResult};
use crate::project::{Project, APP_VERSION};
use crate::scripting::Sandbox;
use crate::setup::demo::DEMO_JSON;
use crate::setup::model::SetupKind;
use crate::setup::refs::kind_code;
use rusqlite::{params, OptionalExtension, Transaction};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;

pub const DEMO_ADDON_ID: &str = "cardforge.demo";

/// Simple default icons for the demo elements, by element name. They ship in
/// the demo addon as `assets/icons/<name>.svg`, so they install like any
/// addon asset and can be replaced or removed like the person's own icons.
const ELEMENT_ICONS: &[(&str, &str)] = &[
    ("Fire", include_str!("../../demo/icons/fire.svg")),
    ("Water", include_str!("../../demo/icons/water.svg")),
    ("Earth", include_str!("../../demo/icons/earth.svg")),
    ("Air", include_str!("../../demo/icons/air.svg")),
    ("Shadow", include_str!("../../demo/icons/shadow.svg")),
    ("Light", include_str!("../../demo/icons/light.svg")),
    ("Arcane", include_str!("../../demo/icons/arcane.svg")),
];

/// Paintings for some of the demo cards, by card name, and scenery. They ship as
/// `assets/artwork/<name>.webp`, like the icons.
macro_rules! art {
    ($($name:literal => $file:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../../art/demo/cards/", $file, ".webp")))),*]
    };
}
const CARD_ART: &[(&str, &[u8])] = art![
    "Solaron, Dawnstorm Herald" => "solara",
    "Malzeth, the Veiled Lich" => "malzeth",
    "Archmage Velor" => "velira",
    "Pyros, the Undying Flame" => "pyra",
    "Nereus, Tide King" => "nerissa",
    "Zephyr, King of Storms" => "zephyra",
    "Morvane, the Bone King" => "morvane",
    "Aurelius, Dawn Paladin" => "aurelia",
    "Moss Golem" => "moss-golem",
    "Searing Bolt" => "searing-bolt",
    "Flame Wave" => "flame-wave",
    "Frost Bolt" => "frost-bolt",
    "Arcane Barrage" => "arcane-barrage",
    "Sunlance" => "sunlance",
    "Dark Pact" => "dark-pact",
    "Gust" => "gust",
    "Ember Crag" => "ember-crag",
    "Tidepool Grotto" => "tidepool-grotto",
    "Mossy Hollow" => "mossy-hollow",
    "Windswept Peak" => "windswept-peak",
    "Gloomfen" => "gloomfen",
    "Sunlit river" => "sunlit-river",
    "Violet river" => "violet-river",
    "Grey peaks" => "grey-peaks",
];
/// The scenery a card shows until it gets a painting of its own, by the last
/// digit of its first element's id. Without an element: the last one.
const SCENERY: [&str; 8] = [
    "Ember Crag",
    "Tidepool Grotto",
    "Mossy Hollow",
    "Windswept Peak",
    "Gloomfen",
    "Sunlit river",
    "Violet river",
    "Grey peaks",
];

fn scenery(values: &Value) -> &'static str {
    let nth = values["element"][0]
        .as_str()
        .and_then(|id| id.chars().last()?.to_digit(10))
        .and_then(|n| (n as usize).checked_sub(1));
    SCENERY[nth.unwrap_or(7).min(7)]
}

fn art_path(card: &str) -> String {
    format!("assets/artwork/{}.webp", slug(card))
}

/// Every asset the demo addon ships: path in the addon, and the file.
fn asset_files() -> impl Iterator<Item = (String, &'static [u8])> {
    let icons = ELEMENT_ICONS
        .iter()
        .map(|(name, svg)| (icon_path(name), svg.as_bytes()));
    icons.chain(CARD_ART.iter().map(|(name, art)| (art_path(name), *art)))
}

fn icon_path(element: &str) -> String {
    format!("assets/icons/{}.svg", slug(element))
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Item keys come from item names, but an addon key must never change, or
/// projects would see a renamed item as one removed and another added. Demo
/// items renamed after release keep their first key here.
const FIRST_KEYS: &[(&str, &str)] = &[
    // "Equipment" became "Artifact".
    ("cf0de006-0000-4000-8000-000000000003", "cardtype.equipment"),
    // "Equipment frame" became "Artifact frame".
    (
        "cf0de008-0000-4000-8000-000000000003",
        "template.equipment-frame",
    ),
    // "Aurelia, Dawn Paladin" became "Aurelius, Dawn Paladin".
    (
        "cf0de007-0000-4000-8000-000000000098",
        "card.aurelia-dawn-paladin",
    ),
    // Pyra became Pyros, Nerissa Nereus, Zephyra Zephyr, Solara Solaron and
    // Velira Velor.
    (
        "cf0de007-0000-4000-8000-000000000070",
        "card.solara-dawnstorm-herald",
    ),
    (
        "cf0de007-0000-4000-8000-000000000013",
        "card.pyra-the-undying-flame",
    ),
    (
        "cf0de007-0000-4000-8000-000000000019",
        "card.nerissa-tide-queen",
    ),
    (
        "cf0de007-0000-4000-8000-000000000103",
        "card.archmage-velira",
    ),
    (
        "cf0de007-0000-4000-8000-000000000030",
        "card.zephyra-queen-of-storms",
    ),
];

/// The addon key of a demo item or card: its first one, or one from its name.
fn key_of(id: &str, kind: &str, name: &str) -> String {
    match FIRST_KEYS.iter().find(|(i, _)| *i == id) {
        Some((_, k)) => k.to_string(),
        None => format!("{kind}.{}", slug(name)),
    }
}

fn kind_of(code: &str) -> Option<SetupKind> {
    SetupKind::ALL.into_iter().find(|k| kind_code(*k) == code)
}

/// The demo content in addon form: (setup.json, cards.json).
pub fn content() -> CoreResult<(Value, Value)> {
    content_from(DEMO_JSON)
}

fn content_from(demo_json: &str) -> CoreResult<(Value, Value)> {
    let d: Value =
        serde_json::from_str(demo_json).map_err(|e| CoreError::Other(format!("demo.json: {e}")))?;
    let mut keys: HashMap<String, String> = HashMap::new();
    for it in d["items"].as_array().into_iter().flatten() {
        let kind = it["kind"].as_str().unwrap_or_default();
        let id = it["id"].as_str().unwrap_or_default();
        let key = key_of(
            id,
            &kind.to_lowercase(),
            it["name"].as_str().unwrap_or_default(),
        );
        keys.insert(id.to_string(), key);
    }
    let mut text = serde_json::to_string(&d).unwrap_or_default();
    for (id, key) in &keys {
        text = text.replace(&format!("\"{id}\""), &format!("\"{key}\""));
    }
    let keyed: Value = serde_json::from_str(&text).map_err(|e| CoreError::Other(e.to_string()))?;
    let original: Vec<&Value> = d["items"].as_array().into_iter().flatten().collect();
    let items: Vec<Value> = keyed["items"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(original)
        .map(|(it, orig)| {
            let mut data = it["data"].clone();
            let name = it["name"].as_str().unwrap_or_default();
            if it["kind"] == "element"
                && data["iconAssetId"].is_null()
                && ELEMENT_ICONS.iter().any(|(n, _)| *n == name)
            {
                data["iconAssetId"] = json!(icon_path(name));
            }
            json!({ "key": it["id"], "id": orig["id"], "kind": it["kind"], "name": it["name"], "data": data })
        })
        .collect();
    let original_cards: Vec<&Value> = d["cards"].as_array().into_iter().flatten().collect();
    let cards: Vec<Value> = keyed["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(original_cards)
        .map(|(c, orig)| {
            let mut card = json!({
                "key": key_of(
                    orig["id"].as_str().unwrap_or_default(),
                    "card",
                    c["name"].as_str().unwrap_or_default(),
                ),
                "id": orig["id"],
                "cardType": c["cardTypeId"],
                "name": c["name"],
                "values": c["values"],
            });
            let name = c["name"].as_str().unwrap_or_default();
            if card["values"]["art"].is_null() {
                let own = CARD_ART.iter().any(|(n, _)| *n == name);
                card["values"]["art"] =
                    json!(art_path(if own { name } else { scenery(&orig["values"]) }));
            }
            if let Some(t) = c.get("templateId").filter(|t| t.is_string()) {
                card["template"] = t.clone();
            }
            card
        })
        .collect();
    let setup = json!({ "format": SETUP_FORMAT, "formatVersion": 1, "items": items, "rules": keyed["rules"] });
    let cards = json!({ "format": CARDS_FORMAT, "formatVersion": 1, "cards": cards });
    Ok((setup, cards))
}

/// Build the demo addon as a zip in memory and read it with the normal reader.
pub fn package() -> CoreResult<Package> {
    package_with(DEMO_JSON, APP_VERSION)
}

/// The demo addon built from other demo content, at another version. The
/// app ships [`package`]; this lets tests stand in for a later release.
pub fn package_with(demo_json: &str, version: &str) -> CoreResult<Package> {
    let (setup, cards) = content_from(demo_json)?;
    let setup_bytes = serde_json::to_vec_pretty(&setup).unwrap_or_default();
    let cards_bytes = serde_json::to_vec_pretty(&cards).unwrap_or_default();
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for it in setup["items"].as_array().into_iter().flatten() {
        if let Some(kind) = kind_of(it["kind"].as_str().unwrap_or_default()) {
            *counts
                .entry(super::content::content_key(kind).to_string())
                .or_default() += 1;
        }
    }
    counts.insert(
        "cards".into(),
        cards["cards"]
            .as_array()
            .map(|a| a.len() as u64)
            .unwrap_or(0),
    );
    counts.insert("assets".into(), asset_files().count() as u64);
    let mut files = serde_json::Map::new();
    files.insert(
        "content/setup.json".into(),
        json!(package::hash_bytes(&setup_bytes)),
    );
    files.insert(
        "content/cards.json".into(),
        json!(package::hash_bytes(&cards_bytes)),
    );
    for (path, bytes) in asset_files() {
        files.insert(path, json!(package::hash_bytes(bytes)));
    }
    let manifest = json!({
        "manifestVersion": 1,
        "id": DEMO_ADDON_ID,
        "name": "Demo content",
        "version": version,
        "type": "game",
        "author": "CardForge",
        "description": "Example elements, resources, keywords, card types, templates, rules and cards to copy from.",
        "compatibility": { "minAppVersion": APP_VERSION, "contentFormat": 1 },
        "contents": counts,
        "files": files
    });
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let zerr = |e: zip::result::ZipError| CoreError::Other(format!("zip: {e}"));
        let ioerr = |e: std::io::Error| CoreError::Other(format!("zip: {e}"));
        z.start_file("addon.json", opts).map_err(zerr)?;
        z.write_all(&serde_json::to_vec_pretty(&manifest).unwrap_or_default())
            .map_err(ioerr)?;
        z.start_file("content/setup.json", opts).map_err(zerr)?;
        z.write_all(&setup_bytes).map_err(ioerr)?;
        z.start_file("content/cards.json", opts).map_err(zerr)?;
        z.write_all(&cards_bytes).map_err(ioerr)?;
        for (path, bytes) in asset_files() {
            z.start_file(path, opts).map_err(zerr)?;
            z.write_all(bytes).map_err(ioerr)?;
        }
        z.finish().map_err(zerr)?;
    }
    package::read_official(buf.into_inner(), "demo.cfaddon")
}

/// Install the demo into a project. Items already in the project with the
/// same name are used as they are, the project's own rules are kept, and
/// adding the demo twice adds nothing the second time.
pub fn add(project: &Project) -> CoreResult<InstallReport> {
    let pkg = package()?;
    let (setup, _) = super::content::parse(&pkg).map_err(|e| CoreError::Other(e.join("; ")))?;
    let opts = InstallOptions {
        include_cards: true,
        rules: install::RulesChoice::Keep,
        names: setup
            .items
            .iter()
            .map(|i| (i.key.clone(), NameChoice::UseExisting))
            .collect(),
        confirmed: false,
    };
    install::install_demo(project, &pkg, &opts)
}

/// Link demo items of a project made before addons existed to the demo
/// addon, by name, so they stay removable and updatable. Only items still
/// flagged as demo (never edited) are linked. Does nothing once linked.
pub fn link_existing(tx: &Transaction<'_>) -> CoreResult<bool> {
    let linked: Option<String> = tx
        .query_row(
            "SELECT id FROM addons WHERE id = ?1",
            [DEMO_ADDON_ID],
            |r| r.get(0),
        )
        .optional()?;
    if linked.is_some() {
        return Ok(false);
    }
    let any_demo: i64 = SetupKind::ALL
        .into_iter()
        .map(|k| {
            tx.query_row(
                &format!("SELECT count(*) FROM {} WHERE is_demo = 1", k.table()),
                [],
                |r| r.get::<_, i64>(0),
            )
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .sum();
    if any_demo == 0 {
        return Ok(false);
    }
    let pkg = package()?;
    let (setup, cards) = super::content::parse(&pkg).map_err(|e| CoreError::Other(e.join("; ")))?;
    let version = &pkg.manifest.version;
    // The addons row comes first: addon_items refers to it.
    install::insert_addon_row(tx, &pkg)?;
    let mut n = 0;
    for it in &setup.items {
        let row: Option<(String, String, String)> = tx
            .query_row(
                &format!(
                    "SELECT id, name, data FROM {} WHERE name = ?1 COLLATE NOCASE AND is_demo = 1",
                    it.kind.table()
                ),
                [it.name.trim()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((id, name, data)) = row {
            let data: Value = serde_json::from_str(&data).unwrap_or_default();
            install::record_current(
                tx,
                DEMO_ADDON_ID,
                &it.key,
                kind_code(it.kind),
                &id,
                version,
                &name,
                &data,
            )?;
            n += 1;
        }
    }
    for c in &cards.cards {
        let row: Option<(String, String, String)> = tx
            .query_row(
                "SELECT id, name, data FROM cards WHERE name = ?1 COLLATE NOCASE AND is_demo = 1 AND deleted_at IS NULL",
                [c.name.trim()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((id, name, data)) = row {
            let data: Value = serde_json::from_str(&data).unwrap_or_default();
            install::record_current(
                tx,
                DEMO_ADDON_ID,
                &c.key,
                "card",
                &id,
                version,
                &name,
                &data,
            )?;
        }
    }
    if n == 0 {
        tx.execute("DELETE FROM addons WHERE id = ?1", [DEMO_ADDON_ID])?;
        return Ok(false);
    }
    Ok(true)
}

/// After demo items were removed: forget the ones that are gone, and the
/// addon itself once nothing of it is left.
pub fn forget_removed(tx: &Transaction<'_>) -> CoreResult<()> {
    install::forget_missing(tx, DEMO_ADDON_ID)?;
    let left: i64 = tx.query_row(
        "SELECT count(*) FROM addon_items WHERE addon_id = ?1",
        [DEMO_ADDON_ID],
        |r| r.get(0),
    )?;
    if left == 0 {
        tx.execute("DELETE FROM addons WHERE id = ?1", params![DEMO_ADDON_ID])?;
    }
    Ok(())
}

/// Whether this version of CardForge has newer demo content for a project.
/// Nothing is ever updated without the person asking: this only checks.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DemoUpdateCheck {
    /// True when the project has demo content and this version of CardForge
    /// would change some of it.
    pub available: bool,
    /// The demo version the project has; none when it has no demo content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    pub app_version: String,
    /// Rows the update would list (updated, added, kept, removed, ...).
    pub changes: usize,
}

/// Check for a demo update. Offered only when the project has demo content
/// from an older version and the newer demo actually changes something.
pub fn update_check(project: &Project, sandbox: &Sandbox) -> CoreResult<DemoUpdateCheck> {
    check_with(project, sandbox, &package()?)
}

pub fn check_with(
    project: &Project,
    sandbox: &Sandbox,
    pkg: &Package,
) -> CoreResult<DemoUpdateCheck> {
    let installed: Option<String> = project
        .db()
        .conn()
        .query_row(
            "SELECT version FROM addons WHERE id = ?1",
            [DEMO_ADDON_ID],
            |r| r.get(0),
        )
        .optional()?;
    let mut out = DemoUpdateCheck {
        available: false,
        installed_version: installed.clone(),
        app_version: pkg.manifest.version.clone(),
        changes: 0,
    };
    let newer = match (
        installed
            .as_deref()
            .and_then(|v| semver::Version::parse(v).ok()),
        semver::Version::parse(&pkg.manifest.version).ok(),
    ) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    };
    if !newer {
        return Ok(out);
    }
    let plan = update::plan(project, pkg, sandbox)?;
    out.changes = plan
        .rows
        .iter()
        .filter(|r| r.status != update::RowStatus::KeptMine)
        .count();
    out.available = plan.blockers.is_empty() && out.changes > 0;
    Ok(out)
}

/// The demo update's rows, as for any addon update.
pub fn plan_update(project: &Project, sandbox: &Sandbox) -> CoreResult<update::UpdatePlan> {
    update::plan(project, &package()?, sandbox)
}

/// The demo update run and rolled back.
pub fn preview_update(
    project: &Project,
    sandbox: &Sandbox,
    opts: &update::UpdateOptions,
) -> CoreResult<update::UpdateReport> {
    update::preview(project, &package()?, sandbox, opts)
}

/// Update the demo content to this version of CardForge's. Only demo items
/// the person has not changed are touched; a backup is written first.
pub fn apply_update(
    project: &mut Project,
    sandbox: &Sandbox,
    opts: &update::UpdateOptions,
) -> CoreResult<update::UpdateReport> {
    update::update(project, &package()?, sandbox, opts)
}
