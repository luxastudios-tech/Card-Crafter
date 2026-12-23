//! Writing custom effects inside Homebrew: opening, checking and saving the
//! effect folders a user made themselves.
//!
//! Rules that keep other people's work safe: only folders directly inside
//! the custom effects folder or the open project's `effects` folder can be
//! saved to; an effect that was not made here has to be taken over on
//! purpose; a file that changed since it was opened is never replaced; and
//! every save keeps the files it replaces in a `.backups` folder beside the
//! effects (folders starting with a dot are not effects).

use super::manifest::{self, EffectManifest};
use super::{check_code, EffectSource, Registry, MANIFEST_FILE, MAX_ENTRY_BYTES};
use crate::engine::tryout::ScriptProblem;
use crate::error::{CoreError, CoreResult};
use crate::fsutil;
use crate::scripting::Sandbox;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// Marks a folder as made in this editor (or taken over by its user).
const MADE_HERE: &str = ".made-here";
const BACKUPS: &str = ".backups";
/// Earlier versions kept for each effect.
const KEEP_BACKUPS: usize = 20;
const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// Where effects a user can change live.
#[derive(Debug, Clone)]
pub struct Places {
    pub custom: PathBuf,
    /// The open project's `effects` folder.
    pub project: Option<PathBuf>,
}

impl Places {
    fn dir(&self, place: EffectSource) -> CoreResult<&Path> {
        match place {
            EffectSource::Custom => Ok(&self.custom),
            EffectSource::Project => self
                .project
                .as_deref()
                .ok_or_else(|| CoreError::Validation("no project is open".into())),
            EffectSource::Official => Err(CoreError::Validation(
                "effects that come with Homebrew cannot be changed; make a copy instead".into(),
            )),
        }
    }

    /// The place an existing effect folder is in. Refuses anything that is
    /// not a real folder directly inside one of the places.
    fn holding(&self, folder: &Path) -> CoreResult<EffectSource> {
        let refuse = || {
            CoreError::Validation(format!(
                "{} is not an effect folder that can be changed here",
                folder.display()
            ))
        };
        let meta = fs::symlink_metadata(folder).map_err(|_| refuse())?;
        if !meta.is_dir() || hidden(folder) {
            return Err(refuse());
        }
        let real = folder.canonicalize().map_err(|_| refuse())?;
        let inside = |dir: &Path| {
            dir.canonicalize()
                .is_ok_and(|d| real.parent() == Some(d.as_path()))
        };
        if self.project.as_deref().is_some_and(inside) {
            Ok(EffectSource::Project)
        } else if inside(&self.custom) {
            Ok(EffectSource::Custom)
        } else {
            Err(refuse())
        }
    }
}

fn hidden(p: &Path) -> bool {
    p.file_name()
        .is_none_or(|n| n.to_string_lossy().starts_with('.'))
}

/// An effect as the editor shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectDraft {
    pub folder: PathBuf,
    pub place: EffectSource,
    /// `effect.json` as it is, including anything this version ignores.
    pub manifest: Value,
    pub code: String,
    /// Changes when either file does. Sent back when saving.
    pub stamp: String,
    /// Made in this editor, or taken over since.
    pub mine: bool,
    pub earlier: Vec<EarlierVersion>,
    pub problems: Vec<ScriptProblem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EarlierVersion {
    /// The backup's folder name.
    pub id: String,
    pub version: String,
    /// When it was replaced.
    pub saved_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveEffect {
    /// Empty: a new effect.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// Where a new effect goes.
    #[serde(default)]
    pub in_project: bool,
    pub manifest: Value,
    pub code: String,
    #[serde(default)]
    pub stamp: String,
    /// The user says an effect that was not made here is theirs to change.
    #[serde(default)]
    pub take_over: bool,
    /// Save although the code does not work yet.
    #[serde(default)]
    pub unfinished: bool,
}

/// Check unsaved work the way installed effects are checked.
pub fn check(
    manifest: &Value,
    code: &str,
    place: EffectSource,
    sandbox: &Sandbox,
) -> Vec<ScriptProblem> {
    let (details, m) = check_details(manifest, place);
    let mut out: Vec<ScriptProblem> = details;
    if let Some(m) = m {
        if code.len() as u64 > MAX_ENTRY_BYTES {
            out.push(plain(format!(
                "the code is larger than {} KB",
                MAX_ENTRY_BYTES / 1024
            )));
        } else if let Some(e) = check_code(sandbox, &m, code) {
            out.push(ScriptProblem::new(e, &format!("{}/{}", m.id, m.entry)));
        }
    }
    out
}

fn plain(message: String) -> ScriptProblem {
    ScriptProblem {
        message,
        line: None,
    }
}

/// Problems with the details (everything but the code), and the manifest
/// when it could be read.
fn check_details(
    manifest: &Value,
    place: EffectSource,
) -> (Vec<ScriptProblem>, Option<EffectManifest>) {
    match serde_json::from_value::<EffectManifest>(manifest.clone()) {
        Err(e) => (vec![plain(format!("details: {e}"))], None),
        Ok(m) => {
            let c = m.validate(place);
            let problems = c
                .errors
                .into_iter()
                .chain(c.incompatible)
                .map(plain)
                .collect();
            (problems, Some(m))
        }
    }
}

fn stamp(manifest: &[u8], code: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update((manifest.len() as u64).to_le_bytes());
    h.update(manifest);
    h.update(code);
    hex::encode(h.finalize())
}

fn io(path: &Path, e: std::io::Error) -> CoreError {
    CoreError::Other(format!("{}: {e}", path.display()))
}

/// The entry file, refusing one that a link takes outside the folder.
fn entry_path(folder: &Path, entry: &str) -> CoreResult<PathBuf> {
    let path = manifest::safe_entry_path(folder, entry).map_err(CoreError::Validation)?;
    if let (Ok(root), Ok(real)) = (folder.canonicalize(), path.canonicalize()) {
        if !real.starts_with(&root) {
            return Err(CoreError::Validation(format!(
                "{entry} is a link to a file outside the effect's folder"
            )));
        }
    }
    Ok(path)
}

struct Files {
    manifest_raw: Vec<u8>,
    manifest: Value,
    entry: PathBuf,
    code: Vec<u8>,
}

fn read_files(folder: &Path) -> CoreResult<Files> {
    let mpath = folder.join(MANIFEST_FILE);
    let len = fs::metadata(&mpath).map_err(|e| io(&mpath, e))?.len();
    if len > MAX_MANIFEST_BYTES as u64 {
        return Err(CoreError::Validation(format!(
            "{MANIFEST_FILE} is too large"
        )));
    }
    let manifest_raw = fs::read(&mpath).map_err(|e| io(&mpath, e))?;
    let manifest: Value = serde_json::from_slice(&manifest_raw).map_err(|e| {
        CoreError::Validation(format!("{MANIFEST_FILE} cannot be read as JSON: {e}"))
    })?;
    let entry = entry_path(
        folder,
        manifest["entry"]
            .as_str()
            .filter(|e| e.ends_with(".lua"))
            .ok_or_else(|| {
                CoreError::Validation(format!("{MANIFEST_FILE} names no .lua entry file"))
            })?,
    )?;
    // A missing code file opens empty, so it can be written again.
    let code = match fs::metadata(&entry) {
        Err(_) => vec![],
        Ok(m) if m.len() > MAX_ENTRY_BYTES => {
            return Err(CoreError::Validation(format!(
                "the code is larger than {} KB",
                MAX_ENTRY_BYTES / 1024
            )))
        }
        Ok(_) => fs::read(&entry).map_err(|e| io(&entry, e))?,
    };
    Ok(Files {
        manifest_raw,
        manifest,
        entry,
        code,
    })
}

fn text(code: Vec<u8>) -> CoreResult<String> {
    String::from_utf8(code)
        .map_err(|_| CoreError::Validation("the code file is not plain text".into()))
}

/// Open an effect in the editor. Effects that come with Homebrew open too,
/// to be read and copied.
pub fn open(
    places: &Places,
    registry: &Registry,
    folder: &Path,
    sandbox: &Sandbox,
) -> CoreResult<EffectDraft> {
    let known = registry
        .effects
        .iter()
        .find(|e| e.folder == folder)
        .ok_or_else(|| CoreError::NotFound(format!("no effect folder {}", folder.display())))?;
    let f = read_files(folder)?;
    let stamp = stamp(&f.manifest_raw, &f.code);
    let code = text(f.code)?;
    let place = known.source;
    Ok(EffectDraft {
        problems: check(&f.manifest, &code, place, sandbox),
        mine: place != EffectSource::Official && folder.join(MADE_HERE).is_file(),
        earlier: if place == EffectSource::Official {
            vec![]
        } else {
            earlier(places.dir(place)?, folder)
        },
        folder: folder.to_path_buf(),
        place,
        manifest: f.manifest,
        code,
        stamp,
    })
}

fn backups_of(dir: &Path, folder: &Path) -> PathBuf {
    dir.join(BACKUPS)
        .join(folder.file_name().unwrap_or_default())
}

fn backup_names(dir: &Path, folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(backups_of(dir, folder))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.reverse();
    names
}

/// Earlier versions, newest first.
fn earlier(dir: &Path, folder: &Path) -> Vec<EarlierVersion> {
    let at = backups_of(dir, folder);
    backup_names(dir, folder)
        .into_iter()
        .map(|id| {
            let m: Value = fsutil::read_json(&at.join(&id).join(MANIFEST_FILE)).unwrap_or_default();
            EarlierVersion {
                version: m["version"].as_str().unwrap_or("?").to_string(),
                saved_at: m[REPLACED_AT].as_str().unwrap_or_default().to_string(),
                id,
            }
        })
        .collect()
}

/// Kept in a backup's manifest only: when it was replaced.
const REPLACED_AT: &str = "x-replacedAt";

/// Read an earlier version: its details and code. Saving nothing.
pub fn read_earlier(places: &Places, folder: &Path, id: &str) -> CoreResult<(Value, String)> {
    let dir = places.dir(places.holding(folder)?)?;
    if !backup_names(dir, folder).iter().any(|n| n == id) {
        return Err(CoreError::NotFound(
            "that earlier version is no longer there".into(),
        ));
    }
    let mut f = read_files(&backups_of(dir, folder).join(id))?;
    if let Some(o) = f.manifest.as_object_mut() {
        o.remove(REPLACED_AT);
    }
    Ok((f.manifest, text(f.code)?))
}

/// Save a new effect, or replace the files of one that was opened.
pub fn save(
    places: &Places,
    registry: &Registry,
    ask: &SaveEffect,
    sandbox: &Sandbox,
) -> CoreResult<PathBuf> {
    let place = match &ask.folder {
        Some(f) => places.holding(f)?,
        None if ask.in_project => EffectSource::Project,
        None => EffectSource::Custom,
    };
    let (details, m) = check_details(&ask.manifest, place);
    let Some(m) = m.filter(|_| details.is_empty()) else {
        return Err(CoreError::Validation(
            details
                .into_iter()
                .map(|p| p.message)
                .collect::<Vec<_>>()
                .join("; "),
        ));
    };
    if ask.code.len() as u64 > MAX_ENTRY_BYTES {
        return Err(CoreError::Validation("the code is too large".into()));
    }
    if !ask.unfinished {
        if let Some(e) = check_code(sandbox, &m, &ask.code) {
            return Err(CoreError::Validation(e));
        }
    }
    let raw =
        serde_json::to_vec_pretty(&ask.manifest).map_err(|e| CoreError::Other(e.to_string()))?;
    if raw.len() > MAX_MANIFEST_BYTES {
        return Err(CoreError::Validation("the details are too large".into()));
    }
    let taken = |other_than: Option<&Path>| {
        registry
            .effects
            .iter()
            .find(|e| {
                e.id.as_deref() == Some(m.id.as_str()) && Some(e.folder.as_path()) != other_than
            })
            .map(|e| e.folder.clone())
    };
    let dir = places.dir(place)?;

    let Some(folder) = &ask.folder else {
        if let Some(f) = taken(None) {
            return Err(CoreError::AlreadyExists(format!(
                "an effect with the id {} is already installed in {}",
                m.id,
                f.display()
            )));
        }
        let dest = dir.join(fsutil::safe_folder_name(&m.id));
        if dest.exists() {
            return Err(CoreError::AlreadyExists(format!(
                "there is already a folder called {}",
                dest.display()
            )));
        }
        // Written beside its place first, so a half-written effect never
        // shows up.
        let tmp = dir.join(format!(".new-{}", uuid::Uuid::new_v4()));
        let made = (|| -> CoreResult<()> {
            fs::create_dir_all(&tmp).map_err(|e| io(&tmp, e))?;
            let entry = entry_path(&tmp, &m.entry)?;
            if let Some(p) = entry.parent() {
                fs::create_dir_all(p).map_err(|e| io(p, e))?;
            }
            fsutil::atomic_write(&entry, ask.code.as_bytes())?;
            fsutil::atomic_write(&tmp.join(MANIFEST_FILE), &raw)?;
            fsutil::atomic_write(&tmp.join(MADE_HERE), b"")?;
            fs::rename(&tmp, &dest).map_err(|e| io(&dest, e))
        })();
        if made.is_err() {
            let _ = fs::remove_dir_all(&tmp);
        }
        return made.map(|_| dest);
    };

    if !folder.join(MADE_HERE).is_file() && !ask.take_over {
        return Err(CoreError::Validation(
            "this effect was not made here; copy it, or say that it is yours to change".into(),
        ));
    }
    let old = read_files(folder)?;
    if stamp(&old.manifest_raw, &old.code) != ask.stamp {
        return Err(CoreError::Validation(
            "these files were changed outside this editor since you opened them; open the effect again to see the changes"
                .into(),
        ));
    }
    if old.manifest["id"].as_str() != Some(m.id.as_str()) {
        return Err(CoreError::Validation(
            "an effect keeps its id, because cards find it by that id; save a copy to use another one"
                .into(),
        ));
    }
    if taken(Some(folder)).is_some_and(|f| f.parent() == folder.parent()) {
        return Err(CoreError::AlreadyExists(format!(
            "another installed effect has the id {}",
            m.id
        )));
    }
    if old.manifest["entry"].as_str() != Some(m.entry.as_str()) {
        return Err(CoreError::Validation(
            "the name of the code file cannot be changed here".into(),
        ));
    }
    if !(old.manifest_raw == raw && old.code == ask.code.as_bytes()) {
        back_up(dir, folder, &old)?;
        fsutil::atomic_write(&old.entry, ask.code.as_bytes())?;
        fsutil::atomic_write(&folder.join(MANIFEST_FILE), &raw)?;
    }
    if ask.take_over {
        fsutil::atomic_write(&folder.join(MADE_HERE), b"")?;
    }
    Ok(folder.clone())
}

fn back_up(dir: &Path, folder: &Path, old: &Files) -> CoreResult<()> {
    let at = backups_of(dir, folder);
    // Numbered after the time, so quick saves stay in order.
    let base = fsutil::now_stamp();
    let mut n = 0;
    let dest = loop {
        let d = at.join(format!("{base}-{n:03}"));
        if !d.exists() {
            break d;
        }
        n += 1;
    };
    let mut m = old.manifest.clone();
    if let Some(o) = m.as_object_mut() {
        o.insert(REPLACED_AT.into(), fsutil::now_iso().into());
    }
    let entry = entry_path(&dest, m["entry"].as_str().unwrap_or("main.lua"))?;
    if let Some(p) = entry.parent() {
        fs::create_dir_all(p).map_err(|e| io(p, e))?;
    }
    fsutil::atomic_write(&entry, &old.code)?;
    fsutil::write_json_atomic(&dest.join(MANIFEST_FILE), &m)?;
    for name in backup_names(dir, folder).iter().skip(KEEP_BACKUPS) {
        let _ = fs::remove_dir_all(at.join(name));
    }
    Ok(())
}
