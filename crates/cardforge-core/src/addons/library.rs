//! The addon library (addons milestone 5): a folder of `.cfaddon` files the
//! user keeps, `Documents\CardForge\Addons\` by default. It is a shelf to
//! install from; projects never depend on it, because installing copies
//! everything in.
//!
//! Each file is checked like any addon ([`super::inspect`]) and gets the same
//! three statuses as effects: valid, incompatible or invalid (with reasons).
//! Installs use the library to find missing dependencies.

use super::{inspect, AddonManifest, AddonStatus};
use crate::scripting::Sandbox;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The file extension of addon packages.
pub const EXTENSION: &str = "cfaddon";

/// One file in the library.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    pub path: PathBuf,
    pub file_name: String,
    pub status: AddonStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<AddonManifest>,
    /// Why the file is invalid or incompatible.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub directory: PathBuf,
    pub entries: Vec<LibraryEntry>,
}

impl Library {
    /// An empty library (installs from a file without a library folder).
    pub fn none() -> Self {
        Library::default()
    }

    /// Check every `.cfaddon` file directly in `dir`. A missing folder is an
    /// empty library. Never fails: a broken file is listed as invalid.
    pub fn scan(dir: &Path, sandbox: &Sandbox) -> Self {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && p.extension().is_some_and(|x| {
                                x.to_string_lossy().eq_ignore_ascii_case(EXTENSION)
                            })
                    })
                    .collect()
            })
            .unwrap_or_default();
        paths.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        let entries = paths
            .into_iter()
            .map(|path| {
                let r = inspect(&path, sandbox);
                let mut problems = r.errors;
                problems.extend(r.incompatible);
                LibraryEntry {
                    file_name: path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    path,
                    status: r.status,
                    manifest: r.manifest,
                    problems,
                }
            })
            .collect();
        Library {
            directory: dir.to_path_buf(),
            entries,
        }
    }

    /// The valid file of addon `id` with the highest version that `range`
    /// accepts (any version when `range` is `None`).
    pub fn best(&self, id: &str, range: Option<&semver::VersionReq>) -> Option<&LibraryEntry> {
        self.entries
            .iter()
            .filter(|e| e.status == AddonStatus::Valid)
            .filter_map(|e| {
                let m = e.manifest.as_ref()?;
                let v = semver::Version::parse(&m.version).ok()?;
                (m.id == id && range.is_none_or(|r| r.matches(&v))).then_some((v, e))
            })
            .max_by(|a, b| a.0.cmp(&b.0))
            .map(|(_, e)| e)
    }

    /// Every valid version of addon `id` in the library.
    pub fn versions_of(&self, id: &str) -> Vec<&LibraryEntry> {
        self.entries
            .iter()
            .filter(|e| {
                e.status == AddonStatus::Valid && e.manifest.as_ref().is_some_and(|m| m.id == id)
            })
            .collect()
    }
}
