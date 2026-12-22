//! `addon.json`: the manifest at the root of every `.cfaddon` package.

use crate::extensions::manifest::{valid_effect_id, RESERVED_NAMESPACE};
use crate::project::APP_VERSION;
use crate::scripting::API_VERSION;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

pub const MANIFEST_VERSION: u32 = 1;
/// Version of the files in `content/` that this CardForge reads.
pub const CONTENT_FORMAT: u32 = 1;

const MAX_NAME: usize = 120;
const MAX_AUTHOR: usize = 100;
const MAX_DESCRIPTION: usize = 2000;
const MAX_LICENSE: usize = 100;
const MAX_TAGS: usize = 20;
const MAX_TAG: usize = 30;
const MAX_DEPENDENCIES: usize = 50;

/// Keys allowed in `contents`, in the order they are shown.
pub const CONTENT_KEYS: [&str; 14] = [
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
    "scenarios",
    "assets",
    "effects",
    "cards",
];

/// `game`: a full game system that may bring rules, zones and phases.
/// `pack`: adds items to an existing game and brings no rules.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AddonType {
    Game,
    Pack,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Compatibility {
    pub min_app_version: String,
    #[serde(default = "content_one")]
    pub content_format: u32,
    /// Semver requirement on the Lua scripting API; only needed with effects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripting_api: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn content_one() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub id: String,
    /// Semver requirement, e.g. `^1.0`.
    pub version: String,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeclaredConflict {
    pub id: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AddonManifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(rename = "type")]
    pub kind: AddonType,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Path of a cover image inside `preview/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub compatibility: Compatibility,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub conflicts: Vec<DeclaredConflict>,
    /// How many of each kind of content the package holds; checked against the content.
    #[serde(default)]
    pub contents: BTreeMap<String, u64>,
    /// `"sha256:<hex>"` for every file in the package except `addon.json`.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// Fields from newer CardForge versions are kept untouched.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Result of checking a manifest on its own.
#[derive(Debug, Default)]
pub struct Check {
    pub errors: Vec<String>,
    /// Well-formed, but needs a newer CardForge or another scripting API.
    pub incompatible: Vec<String>,
}

impl AddonManifest {
    /// The namespace (first part of the id) that bundled effects must use.
    pub fn namespace(&self) -> &str {
        self.id.split('.').next().unwrap_or_default()
    }

    pub fn validate(&self) -> Check {
        self.validate_as(false)
    }

    /// `official`: built into CardForge, so the reserved namespace is allowed.
    pub fn validate_as(&self, official: bool) -> Check {
        let mut c = Check::default();
        let mut err = |m: String| c.errors.push(m);

        if !valid_effect_id(&self.id) {
            err(format!(
                "id \"{}\" must be namespaced like \"author.addon-name\" (lowercase letters, digits, hyphens)",
                self.id
            ));
        }
        if self.namespace() == RESERVED_NAMESPACE && !official {
            err(format!(
                "the \"{RESERVED_NAMESPACE}.\" namespace is reserved for official addons"
            ));
        }
        let name = self.name.trim();
        if name.is_empty() {
            err("name must not be empty".into());
        }
        if name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            err(format!(
                "name must be at most {MAX_NAME} characters with no control characters"
            ));
        }
        if semver::Version::parse(&self.version).is_err() {
            err(format!(
                "version \"{}\" is not a semantic version like 1.0.0",
                self.version
            ));
        }
        for (value, max, what) in [
            (&self.author, MAX_AUTHOR, "author"),
            (&self.description, MAX_DESCRIPTION, "description"),
            (&self.license, MAX_LICENSE, "license"),
        ] {
            if value.chars().count() > max {
                err(format!("{what} can be at most {max} characters"));
            }
        }
        if self.tags.len() > MAX_TAGS {
            err(format!("at most {MAX_TAGS} tags"));
        }
        for t in &self.tags {
            if t.trim().is_empty() || t.chars().count() > MAX_TAG || t.chars().any(char::is_control)
            {
                err(format!("tag \"{t}\" must be 1 to {MAX_TAG} characters"));
            }
        }
        if let Some(cover) = &self.cover {
            if !cover.starts_with("preview/") {
                err(format!("cover \"{cover}\" must be a file in preview/"));
            }
        }

        // Compatibility.
        match semver::Version::parse(&self.compatibility.min_app_version) {
            Err(_) => err(format!(
                "compatibility.minAppVersion \"{}\" is not a semantic version",
                self.compatibility.min_app_version
            )),
            Ok(min) => {
                let app = semver::Version::parse(APP_VERSION).expect("APP_VERSION is semver");
                if min > app {
                    c.incompatible.push(format!(
                        "needs Homebrew {min} or newer; this is {APP_VERSION}"
                    ));
                }
            }
        }
        if self.compatibility.content_format == 0 {
            c.errors
                .push("compatibility.contentFormat must be 1 or more".into());
        } else if self.compatibility.content_format > CONTENT_FORMAT {
            c.incompatible.push(format!(
                "uses content format {}; this Homebrew reads up to {CONTENT_FORMAT}",
                self.compatibility.content_format
            ));
        }
        if let Some(api) = &self.compatibility.scripting_api {
            match semver::VersionReq::parse(api) {
                Err(_) => c.errors.push(format!(
                    "compatibility.scriptingApi \"{api}\" is not a semver requirement like ^1.1"
                )),
                Ok(req) => {
                    let current =
                        semver::Version::parse(API_VERSION).expect("API_VERSION is semver");
                    if !req.matches(&current) {
                        c.incompatible.push(format!(
                            "needs scripting API {api}; this Homebrew provides {API_VERSION}"
                        ));
                    }
                }
            }
        }

        // Dependencies and conflicts.
        let mut err = |m: String| c.errors.push(m);
        if self.dependencies.len() > MAX_DEPENDENCIES {
            err(format!("at most {MAX_DEPENDENCIES} dependencies"));
        }
        let mut seen = HashSet::new();
        for d in &self.dependencies {
            if !valid_effect_id(&d.id) {
                err(format!("dependency \"{}\" is not a valid addon id", d.id));
            }
            if d.id == self.id {
                err("an addon cannot depend on itself".into());
            }
            if !seen.insert(d.id.as_str()) {
                err(format!("dependency \"{}\" is listed twice", d.id));
            }
            if semver::VersionReq::parse(&d.version).is_err() {
                err(format!(
                    "dependency \"{}\": version \"{}\" is not a semver requirement like ^1.0",
                    d.id, d.version
                ));
            }
        }
        for x in &self.conflicts {
            if !valid_effect_id(&x.id) {
                err(format!("conflict \"{}\" is not a valid addon id", x.id));
            }
            if x.id == self.id {
                err("an addon cannot conflict with itself".into());
            }
            if seen.contains(x.id.as_str()) {
                err(format!(
                    "\"{}\" is listed both as a dependency and as a conflict",
                    x.id
                ));
            }
        }
        for k in self.contents.keys() {
            if !CONTENT_KEYS.contains(&k.as_str()) {
                err(format!(
                    "contents: unknown kind \"{k}\" (known: {})",
                    CONTENT_KEYS.join(", ")
                ));
            }
        }
        for (path, hash) in &self.files {
            if !valid_hash(hash) {
                err(format!(
                    "files: \"{path}\" needs a hash like sha256:<64 hex digits>"
                ));
            }
        }
        c
    }
}

fn valid_hash(h: &str) -> bool {
    h.strip_prefix("sha256:").is_some_and(|x| {
        x.len() == 64
            && x.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    })
}

/// Parse `addon.json`. A newer `manifestVersion` is refused before the rest is read,
/// so a future shape gets a clear message instead of a list of field errors.
pub fn parse(bytes: &[u8]) -> Result<AddonManifest, String> {
    let raw: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("addon.json is not valid JSON: {e}"))?;
    match raw.get("manifestVersion").and_then(Value::as_u64) {
        None => return Err("addon.json has no manifestVersion".into()),
        Some(v) if v > MANIFEST_VERSION as u64 => {
            return Err(format!(
                "addon.json has manifestVersion {v}; this Homebrew reads version {MANIFEST_VERSION}. Update Homebrew to open it"
            ))
        }
        Some(v) if v < 1 => return Err("addon.json has an invalid manifestVersion".into()),
        _ => {}
    }
    serde_json::from_value(raw).map_err(|e| format!("addon.json: {e}"))
}
