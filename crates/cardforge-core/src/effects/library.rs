//! The effect library the editor shows: built-in effects and every usable
//! Lua effect, described in one shape so the editor can generate a form for
//! each without knowing where it came from.

use super::catalog::{builtins, ParamKind, Targets};
use crate::extensions::manifest::{EffectKind, ParamType};
use crate::extensions::{EffectSource, EffectStatus, Registry};
use serde::Serialize;
use serde_json::Value;

/// Where an effect in the library comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LibrarySource {
    /// Written in Rust and part of CardForge.
    Builtin,
    /// A Lua effect shipped with CardForge.
    Official,
    /// A Lua effect in the open project's own `effects` folder.
    Project,
    /// A Lua effect installed in the CustomEffects folder.
    Custom,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryParam {
    pub key: String,
    pub label: String,
    /// The built-in parameter kinds, plus `number` for Lua decimals.
    pub kind: String,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEffect {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub source: LibrarySource,
    /// `action`, `condition` or `payment`.
    pub kind: EffectKind,
    /// `cards`, `players`, `cardsOrPlayers` or `none`.
    pub targets: String,
    pub params: Vec<LibraryParam>,
    /// Creates a lasting change on a card, so ongoing abilities may use it.
    pub modifier: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

fn kind_word(k: ParamKind) -> String {
    serde_json::to_value(k)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn targets_word(t: Targets) -> &'static str {
    match t {
        Targets::Cards => "cards",
        Targets::Players => "players",
        Targets::CardsOrPlayers => "cardsOrPlayers",
        Targets::None => "none",
    }
}

/// Every effect the editor can offer: built-ins first, then the active,
/// valid Lua effects in name order. Broken, incompatible and shadowed
/// copies are left out; the Effects screen lists them from the registry.
pub fn build(registry: &Registry) -> Vec<LibraryEffect> {
    let mut out: Vec<LibraryEffect> = builtins()
        .iter()
        .map(|e| LibraryEffect {
            id: e.id.into(),
            name: e.name.into(),
            description: e.description.into(),
            version: e.version.into(),
            source: LibrarySource::Builtin,
            kind: EffectKind::Action,
            targets: targets_word(e.targets).into(),
            params: e
                .params
                .iter()
                .map(|p| LibraryParam {
                    key: p.key.into(),
                    label: p.label.into(),
                    kind: kind_word(p.kind),
                    required: p.required,
                    default: p.default.clone(),
                    min: p.min.map(|m| m as f64),
                    max: None,
                    options: p.options.iter().map(|s| s.to_string()).collect(),
                    description: String::new(),
                })
                .collect(),
            modifier: e.modifier,
            author: None,
        })
        .collect();

    let mut lua: Vec<LibraryEffect> = registry
        .available()
        .filter(|d| d.status == EffectStatus::Valid)
        .filter_map(|d| {
            let m = d.manifest.as_ref()?;
            let targets = match m.targeting.as_ref().map(|t| t.kind.as_str()) {
                Some("player") => "players",
                Some("card") => "cards",
                Some("entity") => "cardsOrPlayers",
                _ => "none",
            };
            Some(LibraryEffect {
                id: m.id.clone(),
                name: m.name.clone(),
                description: m.description.clone(),
                version: m.version.clone(),
                source: match d.source {
                    EffectSource::Official => LibrarySource::Official,
                    EffectSource::Project => LibrarySource::Project,
                    EffectSource::Custom => LibrarySource::Custom,
                },
                kind: m.kind,
                targets: targets.into(),
                params: m
                    .parameters
                    .iter()
                    .map(|p| LibraryParam {
                        key: p.key.clone(),
                        label: p.label.clone().unwrap_or_else(|| p.key.clone()),
                        kind: match p.kind {
                            ParamType::Integer => "integer",
                            ParamType::Number => "number",
                            ParamType::String => "text",
                            ParamType::Boolean => "boolean",
                            ParamType::Choice => "choice",
                        }
                        .into(),
                        required: p.required,
                        default: p.default.clone(),
                        min: p.min,
                        max: p.max,
                        options: p.choices.clone(),
                        description: p.description.clone().unwrap_or_default(),
                    })
                    .collect(),
                modifier: false,
                author: m.author.clone(),
            })
        })
        .collect();
    lua.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    out.extend(lua);
    out
}
