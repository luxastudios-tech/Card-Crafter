//! Shared test helpers: build `.cfaddon` packages from the demo content.
#![allow(dead_code)]

use cardforge_core::addons::package;
use cardforge_core::setup::demo::DEMO_JSON;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

pub const PNG: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

const ECHO_LUA: &str = r#"
return {
  execute = function(params, ctx)
    cardforge.log("echo", params.times or 1)
  end
}
"#;

pub fn slug(s: &str) -> String {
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
pub struct Demo {
    pub setup: Value,
    pub cards: Value,
    pub keys: HashMap<String, String>,
}

pub fn demo() -> Demo {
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
    // Cards can name cards (a "create a token" ability names its token).
    for c in d["cards"].as_array().unwrap() {
        keys.insert(
            c["id"].as_str().unwrap().to_string(),
            format!("card.{}", slug(c["name"].as_str().unwrap())),
        );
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

pub fn counts(setup: &Value, cards: &Value, assets: u64, effects: u64) -> Value {
    let mut c: BTreeMap<&str, u64> = BTreeMap::new();
    for k in [
        "cardTypes",
        "elements",
        "resources",
        "keywords",
        "requirements",
        "rarities",
        "templates",
        "visualEffects",
        "aiOpponents",
        "cardSets",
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
            "visualEffect" => "visualEffects",
            "aiOpponent" => "aiOpponents",
            "cardSet" => "cardSets",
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
pub struct Builder {
    pub manifest: Value,
    pub files: Vec<(String, Vec<u8>)>,
    pub unlisted: Vec<(String, Vec<u8>)>,
    pub symlinks: Vec<(String, String)>,
    pub raw_manifest: Option<Vec<u8>>,
    pub fix_counts: bool,
}

impl Builder {
    /// A valid game addon: the demo content, an icon used by Fire, and one Lua
    /// effect used by a new "Echo" keyword.
    pub fn game() -> Self {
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

    pub fn json(&self, path: &str) -> Value {
        let bytes = &self.files.iter().find(|(p, _)| p == path).unwrap().1;
        serde_json::from_slice(bytes).unwrap()
    }

    pub fn set_json(&mut self, path: &str, v: &Value) {
        self.set(path, serde_json::to_vec_pretty(v).unwrap());
    }

    pub fn set(&mut self, path: &str, bytes: Vec<u8>) {
        match self.files.iter_mut().find(|(p, _)| p == path) {
            Some(f) => f.1 = bytes,
            None => self.files.push((path.into(), bytes)),
        }
    }

    pub fn remove(&mut self, path: &str) {
        self.files.retain(|(p, _)| p != path);
    }

    pub fn edit_setup(&mut self, f: impl FnOnce(&mut Value)) {
        let mut s = self.json("content/setup.json");
        f(&mut s);
        self.set_json("content/setup.json", &s);
    }

    pub fn manifest_json(&self) -> Value {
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

    pub fn write(&self, dir: &Path) -> PathBuf {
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
