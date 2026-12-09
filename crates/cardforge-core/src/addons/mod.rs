//! Addons: shareable `.cfaddon` packages that set up a game in a project
//! (card types, elements, resources, keywords, requirements, rarities,
//! templates, rules, assets, Lua effects and sample cards).
//!
//! Milestone 1 reads and checks packages: [`inspect`] opens a file with the
//! safe reader ([`package`]), checks the manifest ([`manifest`]), validates
//! every bundled effect with the same rules and sandbox as installed effects,
//! and validates the content by installing it into a throwaway in-memory
//! database ([`content`]). Installing into a real project is milestone 2.
//!
//! An addon carries data and sandboxed Lua only. Nothing in a package can run
//! outside the Lua sandbox, and checking a package never runs its scripts.

pub mod content;
pub mod demo;
pub mod deps;
pub mod export;
pub mod install;
pub mod library;
pub mod manifest;
pub mod package;
pub mod update;

pub use manifest::{AddonManifest, AddonType};
pub use package::{Limits, Package};

use crate::extensions::manifest::{EffectKind, EffectManifest};
use crate::extensions::{EffectSource, MANIFEST_FILE as EFFECT_MANIFEST, MAX_ENTRY_BYTES};
use crate::scripting::Sandbox;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AddonStatus {
    /// Passed every check.
    Valid,
    /// Well-formed, but needs a newer CardForge or another scripting API.
    Incompatible,
    /// Refused; `errors` says why.
    Invalid,
}

/// One effect bundled in the package.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundledEffect {
    pub folder: String,
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub kind: Option<EffectKind>,
    pub permissions: Vec<String>,
    pub errors: Vec<String>,
    pub incompatible: Option<String>,
}

/// What a person sees before installing: identity, contents, scripts and problems.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonReport {
    pub path: PathBuf,
    pub status: AddonStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<AddonManifest>,
    pub errors: Vec<String>,
    pub incompatible: Vec<String>,
    pub warnings: Vec<String>,
    pub counts: BTreeMap<String, u64>,
    pub has_rules: bool,
    pub effects: Vec<BundledEffect>,
    /// Plain-language summary of what the bundled scripts may do.
    pub scripts: String,
    pub dependency_refs: BTreeSet<String>,
    pub requires_zones: BTreeSet<String>,
    pub requires_phases: BTreeSet<String>,
    /// The content was installed into an empty in-memory project without errors.
    pub fully_checked: bool,
}

impl AddonReport {
    fn refused(path: &Path, message: String) -> Self {
        AddonReport {
            path: path.to_path_buf(),
            status: AddonStatus::Invalid,
            manifest: None,
            errors: vec![message],
            incompatible: vec![],
            warnings: vec![],
            counts: BTreeMap::new(),
            has_rules: false,
            effects: vec![],
            scripts: String::new(),
            dependency_refs: BTreeSet::new(),
            requires_zones: BTreeSet::new(),
            requires_phases: BTreeSet::new(),
            fully_checked: false,
        }
    }
}

/// Check a `.cfaddon` file without changing anything. Never fails: problems
/// are reported in the result. Scripts are compiled, never run.
pub fn inspect(path: &Path, sandbox: &Sandbox) -> AddonReport {
    inspect_with(path, sandbox, Limits::default())
}

pub fn inspect_with(path: &Path, sandbox: &Sandbox, limits: Limits) -> AddonReport {
    match package::read(path, limits) {
        Ok(p) => inspect_package(&p, sandbox),
        Err(e) => AddonReport::refused(path, message(e)),
    }
}

/// The message of a refusal, without the "validation failed:" prefix.
pub(crate) fn message(e: crate::CoreError) -> String {
    match e {
        crate::CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

/// Check a package that was already read safely.
pub fn inspect_package(pkg: &Package, sandbox: &Sandbox) -> AddonReport {
    let path = pkg.source.as_path();
    let mcheck = pkg.manifest.validate_as(pkg.official);
    let mut report = AddonReport::refused(path, String::new());
    report.errors = mcheck
        .errors
        .into_iter()
        .map(|e| format!("addon.json: {e}"))
        .collect();
    report.incompatible = mcheck.incompatible;
    report.manifest = Some(pkg.manifest.clone());

    report.effects = check_effects(pkg, sandbox);
    for e in &report.effects {
        for msg in &e.errors {
            report
                .errors
                .push(format!("effect folder \"{}\": {msg}", e.folder));
        }
        if let Some(i) = &e.incompatible {
            report.incompatible.push(format!(
                "effect \"{}\": {i}",
                e.id.clone().unwrap_or_else(|| e.folder.clone())
            ));
        }
    }
    report.scripts = script_summary(&report.effects);

    if report.errors.is_empty() {
        let c = content::check(pkg);
        report.errors.extend(c.errors);
        report.warnings.extend(c.warnings);
        report.counts = c.counts;
        report.has_rules = c.has_rules;
        report.dependency_refs = c.dependency_refs;
        report.requires_zones = c.requires_zones;
        report.requires_phases = c.requires_phases;
        report.fully_checked = c.fully_checked;
        let (errors, warnings) = check_effect_uses(&c.effect_uses, &report.effects);
        report.errors.extend(errors);
        report.warnings.extend(warnings);
    }

    report.status = if !report.errors.is_empty() {
        report.fully_checked = false;
        AddonStatus::Invalid
    } else if !report.incompatible.is_empty() {
        AddonStatus::Incompatible
    } else {
        AddonStatus::Valid
    };
    report
}

/// Validate every effect folder in memory, with the rules installed effects
/// follow, plus: the id must use the addon author's namespace, ids are unique.
pub fn check_effects(pkg: &Package, sandbox: &Sandbox) -> Vec<BundledEffect> {
    let namespace = pkg.manifest.namespace().to_string();
    let mut out: Vec<BundledEffect> = vec![];
    for (folder, files) in pkg.effect_folders() {
        let mut b = BundledEffect {
            folder: folder.to_string(),
            id: None,
            name: None,
            version: None,
            kind: None,
            permissions: vec![],
            errors: vec![],
            incompatible: None,
        };
        let mpath = format!("effects/{folder}/{EFFECT_MANIFEST}");
        let Some(raw) = pkg.text(&mpath) else {
            b.errors
                .push(format!("{EFFECT_MANIFEST} not found in this folder"));
            out.push(b);
            continue;
        };
        let m: EffectManifest = match serde_json::from_str(raw) {
            Ok(m) => m,
            Err(e) => {
                b.errors.push(format!("{EFFECT_MANIFEST}: {e}"));
                out.push(b);
                continue;
            }
        };
        b.id = Some(m.id.clone());
        b.name = Some(m.name.clone());
        b.version = Some(m.version.clone());
        b.kind = Some(m.kind);
        b.permissions = m.permissions.clone();
        let check = m.validate(if pkg.official {
            EffectSource::Official
        } else {
            EffectSource::Project
        });
        b.errors.extend(check.errors);
        b.incompatible = check.incompatible;
        if m.id.split('.').next() != Some(namespace.as_str()) {
            b.errors.push(format!(
                "effect id \"{}\" must start with \"{namespace}.\", the namespace of this addon's id",
                m.id
            ));
        }
        if out.iter().any(|o| o.id.as_deref() == Some(m.id.as_str())) {
            b.errors
                .push(format!("effect id \"{}\" is used by two folders", m.id));
        }
        if b.errors.is_empty() {
            let entry_path = format!("effects/{folder}/{}", m.entry);
            match files.iter().find(|f| f.path == entry_path) {
                None => b.errors.push(format!("entry file {} not found", m.entry)),
                Some(f) if f.size > MAX_ENTRY_BYTES => b.errors.push(format!(
                    "entry file is larger than {} KB",
                    MAX_ENTRY_BYTES / 1024
                )),
                Some(_) => {
                    let src = pkg.text(&entry_path).unwrap_or_default();
                    if let Err(e) = sandbox.check_syntax(&format!("{}/{}", m.id, m.entry), src) {
                        b.errors.push(e.to_string());
                    }
                }
            }
        }
        out.push(b);
    }
    out
}

fn script_summary(effects: &[BundledEffect]) -> String {
    if effects.is_empty() {
        return "This addon contains no scripts.".into();
    }
    let n = effects.len();
    let modify = effects
        .iter()
        .any(|e| e.permissions.iter().any(|p| p == "game.modify"));
    let read = effects
        .iter()
        .any(|e| e.permissions.iter().any(|p| p == "game.read"));
    let what = match (read, modify) {
        (_, true) => {
            "They can read the match and change it (for example damage, draw or move cards)."
        }
        (true, false) => "They can read the match but not change it.",
        (false, false) => "They can only write to the match log.",
    };
    format!(
        "This addon contains {n} script{}. {what} Scripts cannot read files, use the network or run programs.",
        if n == 1 { "" } else { "s" }
    )
}

/// A use of a bundled effect must be the right kind; a use of an effect
/// that is not bundled is a warning (it has to be installed separately).
fn check_effect_uses(
    uses: &[content::EffectUse],
    effects: &[BundledEffect],
) -> (Vec<String>, Vec<String>) {
    let (mut errors, mut warnings) = (vec![], vec![]);
    let mut missing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for u in uses {
        match effects
            .iter()
            .find(|e| e.id.as_deref() == Some(u.effect_id.as_str()))
        {
            Some(e) if e.kind.is_some_and(|k| k != u.kind) => errors.push(format!(
                "{} uses effect \"{}\" as a {} effect, but it is a {} effect",
                u.place,
                u.effect_id,
                u.kind.word(),
                e.kind.map(|k| k.word()).unwrap_or_default()
            )),
            Some(_) => {}
            None => missing
                .entry(u.effect_id.as_str())
                .or_default()
                .push(u.place.as_str()),
        }
    }
    for (id, places) in missing {
        warnings.push(format!(
            "effect \"{id}\" is used by {} but is not included in this addon; it must be installed separately",
            places.join(", ")
        ));
    }
    (errors, warnings)
}
