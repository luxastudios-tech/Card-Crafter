//! Ready-made effects to start from in the Lua editor, filled in with the
//! open project's own fields, zones and resources.

use crate::engine::GameDef;
use crate::scripting::API_VERSION;
use crate::setup::model::FieldKind;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub struct Starter {
    pub id: &'static str,
    pub manifest: Value,
    pub code: String,
}

macro_rules! starter {
    ($id:literal) => {
        (
            $id,
            include_str!(concat!("starters/", $id, ".json")),
            include_str!(concat!("starters/", $id, ".lua")),
        )
    };
}

const STARTERS: [(&str, &str, &str); 7] = [
    starter!("blank"),
    starter!("growing-damage"),
    starter!("hit-everyone"),
    starter!("coin-flip"),
    starter!("stronger-each-time"),
    starter!("behind"),
    starter!("pay-with-resource"),
];

/// The number field cards of this project are most likely damaged on: the
/// one a state check watches, else the one most card types have.
fn damage_field(def: &GameDef) -> Option<String> {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, t) in def.card_types.values() {
        for f in t.fields.iter().filter(|f| f.kind == FieldKind::Number) {
            *seen.entry(f.id.as_str()).or_default() += 1;
        }
    }
    let watched = def
        .rules
        .state_checks
        .iter()
        .map(|c| c.field.as_str())
        .find(|f| seen.contains_key(f));
    watched
        .or_else(|| {
            let most = seen.values().max()?;
            seen.iter().find(|(_, n)| *n == most).map(|(f, _)| *f)
        })
        .map(str::to_string)
}

/// Every starter. Without a project that can run a match, common names
/// stand in for its fields and resources.
pub fn starters(def: Option<&GameDef>) -> Vec<Starter> {
    let field = def
        .and_then(damage_field)
        .unwrap_or_else(|| "health".into());
    let hand = def.map_or("hand".into(), |d| d.hand_zone.clone());
    let resource = def
        .and_then(|d| d.resources.first().map(|r| r.id.clone()))
        .unwrap_or_else(|| "resource id".into());
    let v: Vec<&str> = API_VERSION.split('.').take(2).collect();
    STARTERS
        .iter()
        .map(|(id, manifest, code)| {
            let mut m: Value = serde_json::from_str(manifest).expect("starter details are valid");
            m["manifestVersion"] = json!(super::manifest::MANIFEST_VERSION);
            m["version"] = json!("1.0.0");
            m["apiVersion"] = json!(format!("^{}", v.join(".")));
            m["entry"] = json!("main.lua");
            Starter {
                id,
                manifest: m,
                code: code
                    .replace("{{field}}", &field)
                    .replace("{{hand}}", &hand)
                    .replace("{{resource}}", &resource),
            }
        })
        .collect()
}
