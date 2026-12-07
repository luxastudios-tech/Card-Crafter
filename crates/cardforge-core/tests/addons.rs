//! Addon packages (milestone 1): manifest, safe reader, effects and content checks.
//!
//! Packages are built in the test from the demo content, converted to item
//! keys, so the valid fixture is a real game. Each hostile package changes
//! one thing and must be refused with the expected reason.

use cardforge_core::addons::{self, package, AddonStatus, Limits};
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::demo::DEMO_JSON;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

const PNG: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

const ECHO_LUA: &str = r#"
return {
  execute = function(params, ctx)
    cardforge.log("echo", params.times or 1)
  end
}
"#;

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// The demo rule set rewritten as addon content: item keys instead of ids.
struct Demo {
    setup: Value,
    cards: Value,
    keys: HashMap<String, String>,
}

fn demo() -> Demo {
    let d: Value = serde_json::from_str(DEMO_JSON).unwrap();
    let mut keys = HashMap::new();
    for it in d["items"].as_array().unwrap() {
        let key = format!(
            "{}.{}",
            it["kind"].as_str().unwrap().to_lowercase(),
            slug(it["name"].as_str().unwrap())
        );
        keys.insert(it["id"].as_str().unwrap().to_string(), key);
    }
    let mut text = serde_json::to_string(&d).unwrap();
    for (id, key) in &keys {
        text = text.replace(&format!("\"{id}\""), &format!("\"{key}\""));
    }
    let d: Value = serde_json::from_str(&text).unwrap();
    let items: Vec<Value> = d["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| json!({ "key": it["id"], "kind": it["kind"], "name": it["name"], "data": it["data"] }))
        .collect();
    let cards: Vec<Value> = d["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            json!({ "key": format!("card.{}", slug(c["name"].as_str().unwrap())), "cardType": c["cardTypeId"], "name": c["name"], "values": c["values"] })
        })
        .collect();
    Demo {
        setup: json!({ "format": "cardforge.addon.setup", "formatVersion": 1, "items": items, "rules": d["rules"] }),
        cards: json!({ "format": "cardforge.addon.cards", "formatVersion": 1, "cards": cards }),
        keys,
    }
}

fn counts(setup: &Value, cards: &Value, assets: u64, effects: u64) -> Value {
    let mut c: BTreeMap<&str, u64> = BTreeMap::new();
    for k in [
        "cardTypes",
        "elements",
        "resources",
        "keywords",
        "requirements",
        "rarities",
        "templates",
    ] {
        c.insert(k, 0);
    }
    for it in setup["items"].as_array().unwrap() {
        let k = match it["kind"].as_str().unwrap() {
            "cardType" => "cardTypes",
            "element" => "elements",
            "resource" => "resources",
            "keyword" => "keywords",
            "requirement" => "requirements",
            "rarity" => "rarities",
            "template" => "templates",
            other => panic!("{other}"),
        };
        *c.get_mut(k).unwrap() += 1;
    }
    c.insert("assets", assets);
    c.insert("effects", effects);
    c.insert("cards", cards["cards"].as_array().unwrap().len() as u64);
    serde_json::to_value(c).unwrap()
}

/// A package under construction. `files` are listed in addon.json with their
/// hashes; `unlisted` are written to the zip without being listed.
struct Builder {
    manifest: Value,
    files: Vec<(String, Vec<u8>)>,
    unlisted: Vec<(String, Vec<u8>)>,
    symlinks: Vec<(String, String)>,
    raw_manifest: Option<Vec<u8>>,
    fix_counts: bool,
}

impl Builder {
    /// A valid game addon: the demo content, an icon used by Fire, and one Lua
    /// effect used by a new "Echo" keyword.
    fn game() -> Self {
        let mut d = demo();
        let items = d.setup["items"].as_array_mut().unwrap();
        for it in items.iter_mut() {
            if it["key"] == "element.fire" {
                it["data"]["iconAssetId"] = json!("assets/icons/fire.png");
            }
        }
        let rally = items.iter().find(|i| i["name"] == "Rally").unwrap().clone();
        let mut echo = rally.clone();
        echo["key"] = json!("keyword.echo");
        echo["name"] = json!("Echo");
        echo["data"]["parameters"] = json!([]);
        echo["data"]["behavior"] = json!([{
            "abilityVersion": 1, "id": "echo", "name": "Echo",
            "trigger": {"event": "played", "source": {"who": "this"}},
            "steps": [{"do": "effect", "effect": "tester.echo", "params": {"times": 2}}]
        }]);
        items.push(echo);
        let manifest = json!({
            "manifestVersion": 1,
            "id": "tester.five-realms",
            "name": "Five Realms (test)",
            "version": "1.0.0",
            "type": "game",
            "author": "Tester",
            "description": "The demo game as an addon.",
            "license": "CC0-1.0",
            "tags": ["test"],
            "cover": "preview/cover.png",
            "compatibility": { "minAppVersion": "0.1.0", "contentFormat": 1, "scriptingApi": "^1.1" }
        });
        let effect = json!({
            "manifestVersion": 1, "id": "tester.echo", "name": "Echo", "version": "1.0.0", "apiVersion": "^1.1",
            "entry": "main.lua", "kind": "action",
            "parameters": [{ "key": "times", "type": "integer", "default": 1, "min": 1, "max": 5 }],
            "permissions": ["game.read"]
        });
        Builder {
            manifest,
            files: vec![
                (
                    "content/setup.json".into(),
                    serde_json::to_vec_pretty(&d.setup).unwrap(),
                ),
                (
                    "content/cards.json".into(),
                    serde_json::to_vec_pretty(&d.cards).unwrap(),
                ),
                ("assets/icons/fire.png".into(), PNG.to_vec()),
                (
                    "effects/echo/effect.json".into(),
                    serde_json::to_vec_pretty(&effect).unwrap(),
                ),
                ("effects/echo/main.lua".into(), ECHO_LUA.as_bytes().to_vec()),
                ("preview/cover.png".into(), PNG.to_vec()),
                ("README.md".into(), b"# Five Realms\nA test addon.".to_vec()),
            ],
            unlisted: vec![],
            symlinks: vec![],
            raw_manifest: None,
            fix_counts: true,
        }
    }

    fn json(&self, path: &str) -> Value {
        let bytes = &self.files.iter().find(|(p, _)| p == path).unwrap().1;
        serde_json::from_slice(bytes).unwrap()
    }

    fn set_json(&mut self, path: &str, v: &Value) {
        self.set(path, serde_json::to_vec_pretty(v).unwrap());
    }

    fn set(&mut self, path: &str, bytes: Vec<u8>) {
        match self.files.iter_mut().find(|(p, _)| p == path) {
            Some(f) => f.1 = bytes,
            None => self.files.push((path.into(), bytes)),
        }
    }

    fn remove(&mut self, path: &str) {
        self.files.retain(|(p, _)| p != path);
    }

    fn edit_setup(&mut self, f: impl FnOnce(&mut Value)) {
        let mut s = self.json("content/setup.json");
        f(&mut s);
        self.set_json("content/setup.json", &s);
    }

    fn manifest_json(&self) -> Value {
        let mut m = self.manifest.clone();
        if self.fix_counts {
            let setup = self
                .files
                .iter()
                .find(|(p, _)| p == "content/setup.json")
                .map(|_| self.json("content/setup.json"));
            let cards = self
                .files
                .iter()
                .find(|(p, _)| p == "content/cards.json")
                .map(|_| self.json("content/cards.json"));
            let empty_setup = json!({"items": []});
            let empty_cards = json!({"cards": []});
            let assets = self
                .files
                .iter()
                .filter(|(p, _)| p.starts_with("assets/"))
                .count() as u64;
            let mut folders: Vec<&str> = self
                .files
                .iter()
                .filter_map(|(p, _)| p.strip_prefix("effects/"))
                .filter_map(|p| p.split('/').next())
                .collect();
            folders.sort();
            folders.dedup();
            m["contents"] = counts(
                setup.as_ref().unwrap_or(&empty_setup),
                cards.as_ref().unwrap_or(&empty_cards),
                assets,
                folders.len() as u64,
            );
        }
        let files: BTreeMap<&str, String> = self
            .files
            .iter()
            .map(|(p, b)| (p.as_str(), package::hash_bytes(b)))
            .collect();
        m["files"] = serde_json::to_value(files).unwrap();
        m
    }

    fn write(&self, dir: &Path) -> PathBuf {
        let path = dir.join(format!("test-{}.cfaddon", uuid::Uuid::new_v4()));
        let f = std::fs::File::create(&path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let manifest = self
            .raw_manifest
            .clone()
            .unwrap_or_else(|| serde_json::to_vec_pretty(&self.manifest_json()).unwrap());
        z.start_file("addon.json", opts).unwrap();
        z.write_all(&manifest).unwrap();
        for (p, b) in self.files.iter().chain(self.unlisted.iter()) {
            z.start_file(p.as_str(), opts).unwrap();
            z.write_all(b).unwrap();
        }
        for (p, target) in &self.symlinks {
            z.add_symlink(p.as_str(), target.as_str(), opts).unwrap();
        }
        z.finish().unwrap();
        path
    }
}

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn inspect(b: &Builder) -> (addons::AddonReport, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = b.write(dir.path());
    (addons::inspect(&path, &sandbox()), dir)
}

fn inspect_limits(b: &Builder, limits: Limits) -> addons::AddonReport {
    let dir = tempfile::tempdir().unwrap();
    let path = b.write(dir.path());
    addons::inspect_with(&path, &sandbox(), limits)
}

#[track_caller]
fn refused(b: &Builder, expect: &str) {
    let (r, _d) = inspect(b);
    assert_eq!(
        r.status,
        AddonStatus::Invalid,
        "expected refusal containing {expect:?}, got {:?}",
        r
    );
    let all = r.errors.join(" | ");
    assert!(all.contains(expect), "expected {expect:?} in: {all}");
}

// ------------------------------------------------------------------ valid

#[test]
fn valid_game_addon_passes_every_check() {
    let (r, _d) = inspect(&Builder::game());
    assert_eq!(r.status, AddonStatus::Valid, "{:#?}", r.errors);
    assert!(
        r.fully_checked,
        "content was not installed into the in-memory project"
    );
    assert!(r.has_rules);
    assert_eq!(r.counts["cardTypes"], 3);
    assert_eq!(r.counts["keywords"], 7);
    assert_eq!(r.counts["templates"], 3);
    assert_eq!(r.counts["assets"], 1);
    assert_eq!(r.counts["effects"], 1);
    assert!(r.counts["cards"] >= 30, "{}", r.counts["cards"]);
    assert_eq!(r.effects.len(), 1);
    assert!(r.effects[0].errors.is_empty(), "{:?}", r.effects[0].errors);
    assert!(
        r.scripts.contains("1 script") && r.scripts.contains("read the match but not change it"),
        "{}",
        r.scripts
    );
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(r.manifest.unwrap().id, "tester.five-realms");
}

#[test]
fn unknown_manifest_fields_are_kept() {
    let mut b = Builder::game();
    b.manifest["futureField"] = json!({"x": 1});
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Valid, "{:?}", r.errors);
    assert_eq!(r.manifest.unwrap().extra["futureField"], json!({"x": 1}));
}

#[test]
fn pack_reports_the_zones_it_expects() {
    let mut b = Builder::game();
    b.manifest["type"] = json!("pack");
    b.edit_setup(|s| {
        s.as_object_mut().unwrap().remove("rules");
    });
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Valid, "{:#?}", r.errors);
    assert!(!r.has_rules);
    assert!(r.requires_zones.contains("field"), "{:?}", r.requires_zones);
}

#[test]
fn game_addon_without_rules_gets_a_warning() {
    let mut b = Builder::game();
    b.edit_setup(|s| {
        s.as_object_mut().unwrap().remove("rules");
    });
    b.remove("content/cards.json");
    let (r, _d) = inspect(&b);
    // Without rules, card types point at zones that do not exist.
    assert_eq!(r.status, AddonStatus::Invalid);
    assert!(
        r.warnings.iter().any(|w| w.contains("no game rules")),
        "{:?}",
        r.warnings
    );
    assert!(r.errors.join(" ").contains("zone"), "{:?}", r.errors);
}

#[test]
fn effects_only_pack_is_valid() {
    let mut b = Builder::game();
    b.manifest["type"] = json!("pack");
    b.remove("content/setup.json");
    b.remove("content/cards.json");
    b.remove("assets/icons/fire.png");
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Valid, "{:#?}", r.errors);
    assert_eq!(r.counts["effects"], 1);
}

// ------------------------------------------------------- package security

#[test]
fn zip_slip_is_refused() {
    let mut b = Builder::game();
    b.unlisted.push(("../evil.txt".into(), b"x".to_vec()));
    refused(&b, "leave the addon folder");
}

#[test]
fn nested_parent_path_is_refused() {
    let mut b = Builder::game();
    b.unlisted
        .push(("assets/icons/../../evil.png".into(), PNG.to_vec()));
    refused(&b, "leave the addon folder");
}

#[test]
fn absolute_path_is_refused() {
    let mut b = Builder::game();
    b.unlisted.push(("/etc/evil.txt".into(), b"x".to_vec()));
    refused(&b, "absolute path");
}

#[test]
fn windows_paths_are_refused() {
    let mut b = Builder::game();
    b.unlisted
        .push(("assets\\icons\\x.png".into(), PNG.to_vec()));
    refused(&b, "backslashes");
    let mut b = Builder::game();
    b.unlisted.push(("C:/evil.txt".into(), b"x".to_vec()));
    refused(&b, "drive");
}

#[test]
fn symlink_is_refused() {
    let mut b = Builder::game();
    b.symlinks
        .push(("assets/icons/link.png".into(), "/etc/passwd".into()));
    refused(&b, "symbolic link");
}

#[test]
fn hidden_file_is_refused() {
    let mut b = Builder::game();
    b.set("assets/icons/.hidden.png", PNG.to_vec());
    refused(&b, "hidden file");
}

#[test]
fn renamed_executable_is_refused() {
    let mut b = Builder::game();
    let mut exe = b"MZ\x90\x00\x03\x00\x00\x00\x04\x00\x00\x00\xff\xff".to_vec();
    exe.extend_from_slice(&[0u8; 64]);
    b.set("assets/icons/tool.png", exe);
    refused(&b, "checked from its contents");
}

#[test]
fn image_in_fonts_folder_is_refused() {
    let mut b = Builder::game();
    b.set("assets/fonts/title.ttf", PNG.to_vec());
    refused(&b, "does not belong in assets/fonts");
}

#[test]
fn file_outside_the_layout_is_refused() {
    let mut b = Builder::game();
    b.set("install.bat", b"del C:".to_vec());
    refused(&b, "not part of the addon format");
    let mut b = Builder::game();
    b.set("effects/echo/helper.js", b"x".to_vec());
    refused(&b, "only hold effect.json and .lua");
    let mut b = Builder::game();
    b.set("assets/sounds/x.png", PNG.to_vec());
    refused(&b, "asset folders are");
}

#[test]
fn decks_are_reserved() {
    let mut b = Builder::game();
    b.set("content/decks.json", b"{}".to_vec());
    refused(&b, "Deck Builder");
}

#[test]
fn changed_file_is_refused() {
    let mut b = Builder::game();
    let good = b.manifest_json();
    b.set(
        "effects/echo/main.lua",
        b"return { execute = function() end } -- changed".to_vec(),
    );
    b.raw_manifest = Some(serde_json::to_vec(&good).unwrap());
    refused(&b, "does not match its hash");
}

#[test]
fn unlisted_file_is_refused() {
    let mut b = Builder::game();
    b.unlisted
        .push(("effects/echo/extra.lua".into(), b"return {}".to_vec()));
    refused(&b, "not listed in addon.json");
}

#[test]
fn listed_but_missing_file_is_refused() {
    let mut b = Builder::game();
    let mut m = b.manifest_json();
    m["files"]["assets/icons/ghost.png"] = json!(package::hash_bytes(PNG));
    b.raw_manifest = Some(serde_json::to_vec(&m).unwrap());
    refused(&b, "missing from the file");
}

#[test]
fn same_name_in_different_case_is_refused() {
    let mut b = Builder::game();
    b.set("assets/icons/Fire.png", PNG.to_vec());
    refused(&b, "appears twice");
}

#[test]
fn not_a_zip_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.cfaddon");
    std::fs::write(&p, b"this is not a zip").unwrap();
    let r = addons::inspect(&p, &sandbox());
    assert_eq!(r.status, AddonStatus::Invalid);
    assert!(r.errors[0].contains("not a zip"), "{:?}", r.errors);
}

#[test]
fn missing_manifest_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.cfaddon");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
    z.start_file("README.md", SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"hi").unwrap();
    z.finish().unwrap();
    let r = addons::inspect(&p, &sandbox());
    assert!(r.errors[0].contains("no addon.json"), "{:?}", r.errors);
}

#[test]
fn zip_bomb_is_refused() {
    let mut b = Builder::game();
    b.set(
        "assets/backgrounds/huge.png",
        [PNG.to_vec(), vec![0u8; 8 * 1024 * 1024]].concat(),
    );
    refused(&b, "possible zip bomb");
}

#[test]
fn too_many_files_is_refused() {
    let r = inspect_limits(
        &Builder::game(),
        Limits {
            max_files: 4,
            ..Limits::default()
        },
    );
    assert!(r.errors[0].contains("the limit is 4"), "{:?}", r.errors);
}

#[test]
fn oversized_file_is_refused() {
    let r = inspect_limits(
        &Builder::game(),
        Limits {
            max_text_bytes: 1024,
            ..Limits::default()
        },
    );
    assert!(r.errors[0].contains("is larger than"), "{:?}", r.errors);
}

#[test]
fn total_size_limit_is_enforced() {
    let r = inspect_limits(
        &Builder::game(),
        Limits {
            max_total_bytes: 4096,
            ..Limits::default()
        },
    );
    assert!(r.errors[0].contains("when unpacked"), "{:?}", r.errors);
}

#[test]
fn deeply_nested_json_is_refused() {
    let mut b = Builder::game();
    let deep = format!(
        r#"{{"format":"cardforge.addon.setup","formatVersion":1,"items":[],"x":{}{}}}"#,
        "[".repeat(100),
        "]".repeat(100)
    );
    b.set("content/setup.json", deep.into_bytes());
    b.fix_counts = false;
    b.manifest["contents"] = json!({"assets": 1, "effects": 1, "cards": 0});
    b.remove("content/cards.json");
    refused(&b, "nested more than");
}

// --------------------------------------------------------------- manifest

#[test]
fn newer_manifest_version_asks_for_an_update() {
    let mut b = Builder::game();
    let mut m = b.manifest_json();
    m["manifestVersion"] = json!(2);
    b.raw_manifest = Some(serde_json::to_vec(&m).unwrap());
    refused(&b, "Update CardForge");
}

#[test]
fn newer_app_version_is_incompatible() {
    let mut b = Builder::game();
    b.manifest["compatibility"]["minAppVersion"] = json!("99.0.0");
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Incompatible, "{:?}", r.errors);
    assert!(r.incompatible[0].contains("99.0.0"));
}

#[test]
fn newer_content_format_is_incompatible() {
    let mut b = Builder::game();
    b.manifest["compatibility"]["contentFormat"] = json!(2);
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Incompatible);
}

#[test]
fn newer_scripting_api_is_incompatible() {
    let mut b = Builder::game();
    b.manifest["compatibility"]["scriptingApi"] = json!("^9.0");
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Incompatible);
}

#[test]
fn manifest_field_rules() {
    let cases: Vec<(&str, Value, &str)> = vec![
        ("id", json!("NoNamespace"), "must be namespaced"),
        (
            "id",
            json!("cardforge.official"),
            "reserved for official addons",
        ),
        ("name", json!("  "), "name must not be empty"),
        ("version", json!("1.0"), "not a semantic version"),
        (
            "cover",
            json!("assets/icons/fire.png"),
            "must be a file in preview/",
        ),
        (
            "dependencies",
            json!([{"id": "tester.five-realms", "version": "^1"}]),
            "cannot depend on itself",
        ),
        (
            "dependencies",
            json!([{"id": "a.b", "version": "nope"}]),
            "not a semver requirement",
        ),
        (
            "conflicts",
            json!([{"id": "bad id"}]),
            "not a valid addon id",
        ),
    ];
    for (field, value, expect) in cases {
        let mut b = Builder::game();
        b.manifest[field] = value;
        refused(&b, expect);
    }
    let mut b = Builder::game();
    b.manifest["type"] = json!("plugin");
    refused(&b, "addon.json");
}

#[test]
fn contents_must_match() {
    let mut b = Builder::game();
    b.fix_counts = false;
    b.manifest["contents"] = json!({"cardTypes": 1});
    refused(&b, "says it holds 1 cardTypes, but the content has 3");
}

// ---------------------------------------------------------------- effects

#[test]
fn effect_must_use_the_addon_namespace() {
    let mut b = Builder::game();
    let mut e = b.json("effects/echo/effect.json");
    e["id"] = json!("someone.echo");
    b.set_json("effects/echo/effect.json", &e);
    refused(&b, "must start with \"tester.\"");
}

#[test]
fn effect_syntax_error_is_refused() {
    let mut b = Builder::game();
    b.set(
        "effects/echo/main.lua",
        b"return { execute = function( }".to_vec(),
    );
    refused(&b, "effect folder \"echo\"");
}

#[test]
fn effect_bytecode_is_refused() {
    let mut b = Builder::game();
    b.set("effects/echo/main.lua", b"\x1bLuaT\x00".to_vec());
    refused(&b, "bytecode");
}

#[test]
fn condition_effect_cannot_modify() {
    let mut b = Builder::game();
    let mut e = b.json("effects/echo/effect.json");
    e["kind"] = json!("condition");
    e["permissions"] = json!(["game.read", "game.modify"]);
    b.set_json("effects/echo/effect.json", &e);
    refused(&b, "condition effects only read the game");
}

#[test]
fn effect_used_as_the_wrong_kind_is_refused() {
    let mut b = Builder::game();
    let mut e = b.json("effects/echo/effect.json");
    e["kind"] = json!("condition");
    b.set_json("effects/echo/effect.json", &e);
    b.set(
        "effects/echo/main.lua",
        b"return { check = function() return true end }".to_vec(),
    );
    refused(&b, "as a action effect, but it is a condition effect");
}

#[test]
fn effect_not_bundled_is_a_warning() {
    let mut b = Builder::game();
    b.remove("effects/echo/effect.json");
    b.remove("effects/echo/main.lua");
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Valid, "{:?}", r.errors);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("tester.echo") && w.contains("installed separately")),
        "{:?}",
        r.warnings
    );
    assert_eq!(r.scripts, "This addon contains no scripts.");
}

#[test]
fn effect_with_missing_manifest_is_refused() {
    let mut b = Builder::game();
    b.remove("effects/echo/effect.json");
    refused(&b, "effect.json not found");
}

// ---------------------------------------------------------------- content

#[test]
fn broken_reference_names_the_key() {
    let mut b = Builder::game();
    b.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["key"] == "element.fire" {
                it["data"]["relations"] = json!({ "element.wind": "strong" });
            }
        }
    });
    refused(&b, "element.wind");
}

#[test]
fn invalid_item_data_names_the_item() {
    let mut b = Builder::game();
    b.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["key"] == "element.fire" {
                it["data"]["color"] = json!("red");
            }
        }
    });
    refused(&b, "element \"Fire\" (element.fire)");
}

#[test]
fn bad_and_duplicate_keys_are_refused() {
    let mut b = Builder::game();
    b.edit_setup(|s| s["items"][0]["key"] = json!("Common"));
    refused(&b, "key \"Common\"");
    let mut b = Builder::game();
    b.edit_setup(|s| {
        let k = s["items"][1]["key"].clone();
        s["items"][0]["key"] = k;
    });
    refused(&b, "is used twice");
}

#[test]
fn duplicate_names_are_refused() {
    let mut b = Builder::game();
    b.edit_setup(|s| {
        s["items"][1]["name"] = s["items"][0]["name"].clone();
    });
    refused(&b, "two rarities are named");
}

#[test]
fn pack_cannot_bring_rules() {
    let mut b = Builder::game();
    b.manifest["type"] = json!("pack");
    refused(&b, "a pack addon cannot bring game rules");
}

#[test]
fn missing_asset_reference_is_refused() {
    let mut b = Builder::game();
    b.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["key"] == "element.water" {
                it["data"]["iconAssetId"] = json!("assets/icons/water.png");
            }
        }
    });
    refused(&b, "\"assets/icons/water.png\", which is not in the addon");
}

#[test]
fn unused_asset_is_a_warning() {
    let mut b = Builder::game();
    b.set("assets/artwork/spare.png", PNG.to_vec());
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Valid, "{:?}", r.errors);
    assert!(
        r.warnings.iter().any(|w| w.contains("spare.png")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn card_that_does_not_fit_its_type_is_refused() {
    let mut b = Builder::game();
    let mut c = b.json("content/cards.json");
    c["cards"][0]["values"]["attack"] = json!("lots");
    b.set_json("content/cards.json", &c);
    refused(&b, "card \"Ember Scout\"");
}

#[test]
fn card_with_unknown_type_is_refused() {
    let mut b = Builder::game();
    let mut c = b.json("content/cards.json");
    c["cards"][0]["cardType"] = json!("cardtype.dragon");
    b.set_json("content/cards.json", &c);
    refused(&b, "card type \"cardtype.dragon\" is not in the addon");
}

#[test]
fn dependency_references_need_a_declared_dependency() {
    let mut b = Builder::game();
    b.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["key"] == "element.fire" {
                it["data"]["relations"] = json!({ "other.realms:element.storm": "weak" });
            }
        }
    });
    refused(&b, "\"other.realms\" is not listed as a dependency");

    b.manifest["dependencies"] = json!([{ "id": "other.realms", "version": "^1.0" }]);
    let (r, _d) = inspect(&b);
    assert_eq!(r.status, AddonStatus::Valid, "{:?}", r.errors);
    assert!(!r.fully_checked);
    assert!(r.dependency_refs.contains("other.realms:element.storm"));
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("installed next to them")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn wrong_content_format_is_refused() {
    let mut b = Builder::game();
    b.edit_setup(|s| s["format"] = json!("cardforge.ruleset"));
    refused(&b, "must have format \"cardforge.addon.setup\"");
    let mut b = Builder::game();
    b.edit_setup(|s| s["formatVersion"] = json!(7));
    refused(&b, "content format 7");
}

#[test]
fn demo_conversion_covers_every_item() {
    // Guards the fixture itself: every demo id became a key.
    let d = demo();
    let text = serde_json::to_string(&d.setup).unwrap() + &serde_json::to_string(&d.cards).unwrap();
    for id in d.keys.keys() {
        assert!(!text.contains(id.as_str()), "{id} was not converted");
    }
}
