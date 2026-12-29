//! `plugin.json`: what a plugin is, where it runs and what it asks for.

use super::HOST_API;
use crate::extensions::manifest::valid_effect_id;
use crate::project::APP_VERSION;
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

pub const MANIFEST_VERSION: u32 = 1;
const OFFICIAL_NAMESPACE: &str = "cardforge.";

/// The programs a plugin can work in.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RunsIn {
    Studio,
    Player,
}

/// What a plugin may be sent. The app only hands over what is listed here.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum Access {
    /// The open project's card types, elements, keywords, zones and rules.
    #[serde(rename = "project.setup")]
    Setup,
    /// The open project's cards.
    #[serde(rename = "project.cards")]
    Cards,
}

/// A large file the plugin needs that is not in its package, such as a
/// language model. Its hash is in the signed manifest, so it can come from
/// anywhere: the address below or a file the user already has.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub size: u64,
    /// `sha256:<hex>`
    pub hash: String,
    pub url: String,
    #[serde(default)]
    pub license: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub min_app_version: String,
    /// The range of [`HOST_API`] it was made for, such as `^1.0`.
    pub host_api: String,
    pub runs_in: Vec<RunsIn>,
    /// Whether a published game may carry this plugin.
    #[serde(default)]
    pub in_games: bool,
    /// The program for each system: `windows-x86_64` to its path.
    pub programs: BTreeMap<String, String>,
    /// The features it adds, by name (`text.toAbilities`). The app shows a
    /// feature's buttons only while a plugin that offers it is on.
    #[serde(default)]
    pub offers: Vec<String>,
    #[serde(default)]
    pub access: Vec<Access>,
    /// Internet hosts it uses. Shown before installing.
    #[serde(default)]
    pub hosts: Vec<String>,
    #[serde(default)]
    pub downloads: Vec<Download>,
    /// `sha256:<hex>` of every other file in the package.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

pub fn valid_hash(h: &str) -> bool {
    h.strip_prefix("sha256:")
        .is_some_and(|x| x.len() == 64 && x.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn word(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

/// A key used in file names: lowercase letters, digits, `-` and `_`.
fn key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 60
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// A plain host name, without scheme, port or path.
fn host_name(s: &str) -> bool {
    s.len() <= 253
        && s.contains('.')
        && s.split('.').all(|p| {
            !p.is_empty()
                && !p.starts_with('-')
                && !p.ends_with('-')
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// The host of an `https` address.
pub fn url_host(url: &str) -> Option<&str> {
    let host = url
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    host_name(host).then_some(host)
}

impl PluginManifest {
    pub fn semver(&self) -> Version {
        Version::parse(&self.version).unwrap_or(Version::new(0, 0, 0))
    }

    /// Whether the manifest makes sense, whatever system reads it.
    pub fn check(&self) -> Result<(), String> {
        if self.manifest_version != MANIFEST_VERSION {
            return Err("this plugin needs a newer Homebrew".into());
        }
        if !valid_effect_id(&self.id) || !self.id.starts_with(OFFICIAL_NAMESPACE) {
            return Err(format!("\"{}\" is not an official plugin id", self.id));
        }
        if !word(&self.name, 120)
            || self.author.chars().count() > 100
            || self.description.chars().count() > 2000
        {
            return Err("its name, author or description is missing or too long".into());
        }
        let v = Version::parse(&self.version)
            .map_err(|_| format!("version \"{}\" is not like 1.0.0", self.version))?;
        if !v.build.is_empty() {
            return Err("its version may not have a build part".into());
        }
        Version::parse(&self.min_app_version)
            .map_err(|_| "minAppVersion is not a version".to_string())?;
        VersionReq::parse(&self.host_api)
            .map_err(|_| "hostApi is not a version range".to_string())?;
        if self.runs_in.is_empty() {
            return Err("it does not say where it runs".into());
        }
        if self.programs.is_empty() {
            return Err("it has no program".into());
        }
        for (system, path) in &self.programs {
            if !path.starts_with(&format!("bin/{system}/")) || !self.files.contains_key(path) {
                return Err(format!("its program for {system} is not in bin/{system}"));
            }
        }
        if self.offers.len() > 50 || self.offers.iter().any(|o| !word(o, 60)) {
            return Err("its list of features is not valid".into());
        }
        if let Some(h) = self.hosts.iter().find(|h| !host_name(h)) {
            return Err(format!("\"{h}\" is not an internet host name"));
        }
        let mut ids = HashSet::new();
        for d in &self.downloads {
            if !key(&d.id) || !ids.insert(&d.id) || !word(&d.name, 120) {
                return Err("a download has a missing, repeated or invalid id or name".into());
            }
            if !valid_hash(&d.hash) || d.size == 0 || url_host(&d.url).is_none() {
                return Err(format!(
                    "the download \"{}\" is not described fully",
                    d.name
                ));
            }
        }
        if let Some(p) = self
            .files
            .iter()
            .find(|(_, h)| !valid_hash(h))
            .map(|(p, _)| p)
        {
            return Err(format!("the hash of \"{p}\" is not valid"));
        }
        Ok(())
    }

    /// Whether this Homebrew, on this system, can run it.
    pub fn check_fits(&self, runs_in: RunsIn, system: &str) -> Result<(), String> {
        let have = Version::parse(APP_VERSION).expect("app version is semver");
        if Version::parse(&self.min_app_version).is_ok_and(|need| need > have) {
            return Err(format!(
                "it needs Homebrew {} or newer; this is {APP_VERSION}",
                self.min_app_version
            ));
        }
        let api = Version::parse(HOST_API).expect("host api is semver");
        if !VersionReq::parse(&self.host_api).is_ok_and(|r| r.matches(&api)) {
            return Err(format!(
                "it was made for another version of Homebrew's plugin system ({})",
                self.host_api
            ));
        }
        if !self.runs_in.contains(&runs_in) {
            return Err(match runs_in {
                RunsIn::Studio => "it works only in Homebrew Player".into(),
                RunsIn::Player => "it works only in Homebrew".into(),
            });
        }
        if !self.programs.contains_key(system) {
            return Err(format!("it has no program for this system ({system})"));
        }
        Ok(())
    }
}
