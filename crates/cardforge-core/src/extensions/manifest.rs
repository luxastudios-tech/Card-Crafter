//! `effect.json`: the manifest every effect folder must contain.

use super::EffectSource;
use crate::scripting::{API_VERSION, KNOWN_PERMISSIONS};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Component, Path, PathBuf};

pub const MANIFEST_VERSION: u32 = 1;
pub const RESERVED_NAMESPACE: &str = "cardforge";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ParamType {
    Integer,
    Number,
    String,
    Boolean,
    Choice,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParameterSpec {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: ParamType,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CountRange {
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TargetingSpec {
    /// `none`, `player`, `card` or `entity` in API v1.
    pub kind: String,
    #[serde(default = "one")]
    pub count: CountRange,
}

fn one() -> CountRange {
    CountRange { min: 1, max: 1 }
}

/// What an effect script is for.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    /// A step in an ability: `execute(params, ctx)` queues actions.
    #[default]
    Action,
    /// A custom condition or summoning requirement: `check(params, ctx)`
    /// returns true or false (and optionally a reason). Read-only.
    Condition,
    /// A custom way to pay element costs: `check(cost, ctx)` says whether
    /// it can be paid, `pay(cost, ctx)` queues the actions that pay it.
    Payment,
}

impl EffectKind {
    pub fn word(self) -> &'static str {
        match self {
            EffectKind::Action => "action",
            EffectKind::Condition => "condition",
            EffectKind::Payment => "payment",
        }
    }

    /// Functions the entry file's table must have.
    pub fn functions(self) -> &'static [&'static str] {
        match self {
            EffectKind::Action => &["execute"],
            EffectKind::Condition => &["check"],
            EffectKind::Payment => &["check", "pay"],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EffectManifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    #[serde(default)]
    pub author: Option<String>,
    /// Semver requirement on the scripting API, e.g. `^1.0`.
    pub api_version: String,
    pub entry: String,
    /// Added in API 1.1; missing means `action`.
    #[serde(default)]
    pub kind: EffectKind,
    #[serde(default)]
    pub parameters: Vec<ParameterSpec>,
    #[serde(default)]
    pub targeting: Option<TargetingSpec>,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Ids of earlier effects this one supersedes (for promotion to official).
    #[serde(default)]
    pub replaces: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Default)]
pub struct Check {
    pub errors: Vec<String>,
    pub incompatible: Option<String>,
}

pub fn valid_effect_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    id.len() <= 100
        && parts.len() >= 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && p.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        })
}

fn valid_param_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 64
        && k.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl EffectManifest {
    pub fn validate(&self, source: EffectSource) -> Check {
        let mut c = Check::default();
        let mut err = |m: String| c.errors.push(m);

        if self.manifest_version != MANIFEST_VERSION {
            err(format!(
                "manifestVersion {} is not supported (expected {MANIFEST_VERSION})",
                self.manifest_version
            ));
        }
        if !valid_effect_id(&self.id) {
            err(format!(
                "id \"{}\" must be namespaced like \"author.effect-name\" (lowercase letters, digits, hyphens)",
                self.id
            ));
        }
        let reserved = self.id.split('.').next() == Some(RESERVED_NAMESPACE);
        match source {
            EffectSource::Official if !reserved => err(format!(
                "official effect ids must start with \"{RESERVED_NAMESPACE}.\""
            )),
            EffectSource::Project | EffectSource::Custom if reserved => err(format!(
                "the \"{RESERVED_NAMESPACE}.\" namespace is reserved for official effects"
            )),
            _ => {}
        }
        if self.name.trim().is_empty() {
            err("name must not be empty".into());
        }
        if semver::Version::parse(&self.version).is_err() {
            err(format!(
                "version \"{}\" is not a semantic version like 1.0.0",
                self.version
            ));
        }
        if !self.entry.ends_with(".lua") {
            err(format!("entry \"{}\" must be a .lua file", self.entry));
        }
        if let Err(e) = safe_entry_path(Path::new("."), &self.entry) {
            err(e);
        }
        for p in &self.permissions {
            if !KNOWN_PERMISSIONS.contains(&p.as_str()) {
                err(format!(
                    "unknown permission \"{p}\" (known: {})",
                    KNOWN_PERMISSIONS.join(", ")
                ));
            }
        }
        if self.kind == EffectKind::Condition && self.permissions.iter().any(|p| p == "game.modify")
        {
            err(
                "condition effects only read the game; remove the \"game.modify\" permission"
                    .into(),
            );
        }
        for r in &self.replaces {
            if !valid_effect_id(r) {
                err(format!("replaces: \"{r}\" is not a valid effect id"));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for p in &self.parameters {
            if !valid_param_key(&p.key) {
                err(format!(
                    "parameter key \"{}\" must be an identifier (letters, digits, underscore)",
                    p.key
                ));
            }
            if !seen.insert(p.key.clone()) {
                err(format!("parameter \"{}\" is declared twice", p.key));
            }
            if let (Some(lo), Some(hi)) = (p.min, p.max) {
                if lo > hi {
                    err(format!("parameter \"{}\": min is greater than max", p.key));
                }
            }
            if p.kind == ParamType::Choice && p.choices.is_empty() {
                err(format!(
                    "parameter \"{}\": choice parameters need a non-empty choices list",
                    p.key
                ));
            }
            if let Some(d) = &p.default {
                if let Err(e) = check_value(p, d) {
                    err(format!("parameter \"{}\": default {e}", p.key));
                }
            }
        }
        if let Some(t) = &self.targeting {
            if !["none", "player", "card", "entity"].contains(&t.kind.as_str()) {
                err(format!(
                    "targeting.kind \"{}\" is not one of none, player, card, entity",
                    t.kind
                ));
            }
            if t.count.min > t.count.max {
                err("targeting.count.min is greater than max".into());
            }
        }
        match semver::VersionReq::parse(&self.api_version) {
            Err(_) => err(format!(
                "apiVersion \"{}\" is not a semver requirement like ^1.0",
                self.api_version
            )),
            Ok(req) => {
                let current = semver::Version::parse(API_VERSION).expect("API_VERSION is semver");
                if !req.matches(&current) {
                    c.incompatible = Some(format!(
                        "needs scripting API {}, this CardForge provides {API_VERSION}",
                        self.api_version
                    ));
                }
            }
        }
        c
    }
}

/// Check a parameter value against its spec.
pub fn check_value(p: &ParameterSpec, v: &Value) -> Result<(), String> {
    let num = |n: f64| -> Result<(), String> {
        if p.min.is_some_and(|m| n < m) || p.max.is_some_and(|m| n > m) {
            Err(format!("{n} is outside the allowed range"))
        } else {
            Ok(())
        }
    };
    match p.kind {
        ParamType::Integer => match v.as_i64() {
            Some(i) => num(i as f64),
            None => Err("must be an integer".into()),
        },
        ParamType::Number => match v.as_f64() {
            Some(n) => num(n),
            None => Err("must be a number".into()),
        },
        ParamType::String => v
            .as_str()
            .map(|_| ())
            .ok_or_else(|| "must be a string".into()),
        ParamType::Boolean => v
            .as_bool()
            .map(|_| ())
            .ok_or_else(|| "must be true or false".into()),
        ParamType::Choice => match v.as_str() {
            Some(s) if p.choices.iter().any(|c| c == s) => Ok(()),
            _ => Err(format!("must be one of {}", p.choices.join(", "))),
        },
    }
}

/// Resolve `entry` inside `folder`, refusing absolute paths and `..`.
pub fn safe_entry_path(folder: &Path, entry: &str) -> Result<PathBuf, String> {
    let p = Path::new(entry);
    if entry.is_empty()
        || p.is_absolute()
        || p.components().any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(format!(
            "entry \"{entry}\" must be a relative path inside the effect folder"
        ));
    }
    Ok(folder.join(p))
}
