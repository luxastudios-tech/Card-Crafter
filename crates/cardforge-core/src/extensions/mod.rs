//! Extension (custom effect) discovery and manifest validation.
//!
//! An effect is a folder containing `effect.json` and a Lua entry file.
//! Effects are discovered from three sources, in priority order:
//! official (inside the install, read-only), project-bundled
//! (`<project>/effects/`), and global custom (`Documents/CardForge/CustomEffects/`).
//!
//! The registry built here is what the editor offers and what matches
//! load their custom effects from (`engine::GameDef::with_scripts`).

pub mod deps;
pub mod manifest;

use crate::scripting::Sandbox;
pub use manifest::{EffectKind, EffectManifest, ParamType, ParameterSpec, TargetingSpec};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const MANIFEST_FILE: &str = "effect.json";
pub const MAX_ENTRY_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum EffectSource {
    Official,
    Project,
    Custom,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EffectStatus {
    /// Passed every check and can be used.
    Valid,
    /// Well-formed but targets a scripting API this CardForge does not provide.
    Incompatible,
    /// Broken: unreadable manifest, missing entry file, syntax error, ...
    Invalid,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredEffect {
    pub source: EffectSource,
    pub folder: PathBuf,
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub status: EffectStatus,
    pub errors: Vec<String>,
    /// True for the one copy of each id that the registry exposes.
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<EffectManifest>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub id: String,
    pub folders: Vec<PathBuf>,
    pub chosen: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    pub effects: Vec<DiscoveredEffect>,
    pub conflicts: Vec<Conflict>,
}

impl Registry {
    /// Active, valid effects (what the editor would offer).
    pub fn available(&self) -> impl Iterator<Item = &DiscoveredEffect> {
        self.effects.iter().filter(|e| e.active)
    }

    /// Look up an effect by id, following `replaces` aliases so that cards made
    /// with a custom effect keep working after it is adopted as official.
    pub fn resolve(&self, id: &str) -> Option<&DiscoveredEffect> {
        self.available()
            .find(|e| e.id.as_deref() == Some(id))
            .or_else(|| {
                self.available().find(|e| {
                    e.manifest
                        .as_ref()
                        .is_some_and(|m| m.replaces.iter().any(|r| r == id))
                })
            })
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let c = |s| self.effects.iter().filter(|e| e.status == s).count();
        (
            c(EffectStatus::Valid),
            c(EffectStatus::Incompatible),
            c(EffectStatus::Invalid),
        )
    }
}

/// Scan every source and build the registry.
pub fn discover(sources: &[(EffectSource, PathBuf)], sandbox: &Sandbox) -> Registry {
    let mut effects = Vec::new();
    for (source, dir) in sources {
        effects.extend(scan_source(*source, dir, sandbox));
    }
    resolve_active(effects)
}

fn scan_source(source: EffectSource, dir: &Path, sandbox: &Sandbox) -> Vec<DiscoveredEffect> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out; // a missing source folder is simply empty
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_type()
                .map(|t| t.is_dir() && !t.is_symlink())
                .unwrap_or(false)
        })
        .map(|e| e.path())
        .filter(|p| {
            !p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .starts_with('.')
        })
        .collect();
    folders.sort();
    for folder in folders {
        out.push(inspect_folder(source, &folder, sandbox));
    }
    out
}

/// Validate one effect folder.
pub fn inspect_folder(source: EffectSource, folder: &Path, sandbox: &Sandbox) -> DiscoveredEffect {
    let mut d = DiscoveredEffect {
        source,
        folder: folder.to_path_buf(),
        id: None,
        name: None,
        version: None,
        status: EffectStatus::Invalid,
        errors: Vec::new(),
        active: false,
        manifest: None,
    };
    let mpath = folder.join(MANIFEST_FILE);
    let raw = match fs::read(&mpath) {
        Ok(b) => b,
        Err(_) => {
            d.errors
                .push(format!("{MANIFEST_FILE} not found in this folder"));
            return d;
        }
    };
    let m: EffectManifest = match serde_json::from_slice(&raw) {
        Ok(m) => m,
        Err(e) => {
            d.errors.push(format!("{MANIFEST_FILE}: {e}"));
            return d;
        }
    };
    d.id = Some(m.id.clone());
    d.name = Some(m.name.clone());
    d.version = Some(m.version.clone());

    let check = m.validate(source);
    d.errors.extend(check.errors);
    let incompatible = check.incompatible;

    if d.errors.is_empty() {
        match manifest::safe_entry_path(folder, &m.entry) {
            Err(e) => d.errors.push(e),
            Ok(entry) => match fs::metadata(&entry) {
                Err(_) => d.errors.push(format!("entry file {} not found", m.entry)),
                Ok(meta) if meta.len() > MAX_ENTRY_BYTES => d.errors.push(format!(
                    "entry file is larger than {} KB",
                    MAX_ENTRY_BYTES / 1024
                )),
                Ok(_) => match fs::read(&entry) {
                    Err(e) => d.errors.push(format!("entry file unreadable: {e}")),
                    Ok(bytes) => match String::from_utf8(bytes) {
                        Err(_) => d
                            .errors
                            .push("entry file is not UTF-8 text (bytecode is not allowed)".into()),
                        Ok(src) => {
                            let chunk = format!("{}/{}", m.id, m.entry);
                            if let Err(e) = sandbox.check_syntax(&chunk, &src) {
                                d.errors.push(e.to_string());
                            } else if let Some(e) = missing_functions(sandbox, &chunk, &src, m.kind)
                            {
                                d.errors.push(e);
                            }
                        }
                    },
                },
            },
        }
    }

    d.status = if !d.errors.is_empty() {
        EffectStatus::Invalid
    } else if let Some(reason) = incompatible {
        d.errors.push(reason);
        EffectStatus::Incompatible
    } else {
        EffectStatus::Valid
    };
    d.manifest = Some(m);
    d
}

/// Run the script's top level once, with an API table that only holds the
/// API version, and check it returns the functions its kind needs
/// (`execute`; `check`; `check` and `pay`). Only a missing function or a
/// script that returns no table is reported: a top level that fails because
/// it calls the API is left for the real run to report.
fn missing_functions(
    sandbox: &Sandbox,
    chunk: &str,
    src: &str,
    kind: manifest::EffectKind,
) -> Option<String> {
    use crate::scripting::ScriptError;
    let functions: &[&str] = match kind {
        manifest::EffectKind::Action => &["execute"],
        manifest::EffectKind::Condition => &["check"],
        manifest::EffectKind::Payment => &["check", "pay"],
    };
    let api = sandbox.lua().create_table().ok()?;
    api.raw_set("apiVersion", crate::scripting::API_VERSION)
        .ok()?;
    match sandbox.load_module(chunk, src, api, functions) {
        Err(e @ (ScriptError::InvalidEffect { .. } | ScriptError::Syntax { .. })) => {
            Some(e.to_string())
        }
        _ => None,
    }
}

/// Pick one active copy per id: highest-priority source, then highest version.
fn resolve_active(mut effects: Vec<DiscoveredEffect>) -> Registry {
    let mut by_id: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, e) in effects.iter().enumerate() {
        if e.status == EffectStatus::Valid {
            if let Some(id) = &e.id {
                by_id.entry(id.clone()).or_default().push(i);
            }
        }
    }
    let mut conflicts = Vec::new();
    for (id, idxs) in by_id {
        let best = *idxs
            .iter()
            .max_by(|&&a, &&b| {
                let (ea, eb) = (&effects[a], &effects[b]);
                eb.source
                    .cmp(&ea.source)
                    .then_with(|| version_of(ea).cmp(&version_of(eb)))
            })
            .expect("non-empty");
        effects[best].active = true;
        if idxs.len() > 1 {
            let sources: std::collections::BTreeSet<_> =
                idxs.iter().map(|&i| effects[i].source).collect();
            conflicts.push(Conflict {
                id,
                folders: idxs.iter().map(|&i| effects[i].folder.clone()).collect(),
                chosen: effects[best].folder.clone(),
                reason: if sources.len() > 1 {
                    "same id in more than one source; official > project > custom".into()
                } else {
                    "same id more than once in one source; highest version used".into()
                },
            });
        }
    }
    Registry { effects, conflicts }
}

fn version_of(e: &DiscoveredEffect) -> semver::Version {
    e.version
        .as_deref()
        .and_then(|v| semver::Version::parse(v).ok())
        .unwrap_or(semver::Version::new(0, 0, 0))
}
