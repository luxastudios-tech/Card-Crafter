//! External application configuration (`config.json`).
//!
//! Stored in the per-user config directory, never in the install directory.
//! Loading never fails: missing, unreadable or invalid configuration is
//! recovered field by field, and every recovery is reported as a notice.

use crate::error::CoreResult;
use crate::fsutil::{now_iso, now_stamp, write_json_atomic};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_VERSION: u32 = 1;
pub const MAX_RECENT: usize = 15;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub opened_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 800,
            maximized: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
    /// Earthy plant colours: sage paper, forest green and wheat gold.
    Homebrew,
}

/// Where the user is with the getting started guide.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum GuideStatus {
    /// Never started or skipped: Home offers the guide.
    #[default]
    New,
    /// Open, showing `step`.
    Active,
    /// The user chose not to follow it. It can be restarted from Home or Settings.
    Skipped,
    /// The user went through every step.
    Finished,
}

/// The getting started guide's progress. The guide's steps live in the UI;
/// this only remembers whether it is open and which step it shows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GuideSettings {
    #[serde(default)]
    pub status: GuideStatus,
    #[serde(default)]
    pub step: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct UiSettings {
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub window: WindowState,
    #[serde(default)]
    pub guide: GuideSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupSettings {
    /// Back up a project's database and manifest each time it is opened.
    pub on_open: bool,
    /// How many automatic backups to keep per project.
    pub keep: u32,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            on_open: true,
            keep: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub config_version: u32,
    pub projects_directory: PathBuf,
    pub custom_effects_directory: PathBuf,
    /// The addon library: `.cfaddon` files the user keeps to install from.
    pub addon_library_directory: PathBuf,
    /// The creator's own starting frames: `.cfframe` files, for any project.
    pub frames_directory: PathBuf,
    pub recent_projects: Vec<RecentProject>,
    pub ui: UiSettings,
    pub backups: BackupSettings,
    /// By project id: the folder of the web site its live updates go to.
    /// Kept here because it differs on every computer.
    #[serde(default)]
    pub live_sites: BTreeMap<String, PathBuf>,
}

impl AppConfig {
    /// Defaults derived from the user's documents directory.
    pub fn defaults(documents_dir: &Path) -> Self {
        let root = documents_dir.join("CardForge");
        Self {
            config_version: CONFIG_VERSION,
            projects_directory: root.join("Projects"),
            custom_effects_directory: root.join("CustomEffects"),
            addon_library_directory: root.join("Addons"),
            frames_directory: root.join("Frames"),
            recent_projects: Vec::new(),
            ui: UiSettings::default(),
            backups: BackupSettings::default(),
            live_sites: BTreeMap::new(),
        }
    }

    /// Record that a project was opened: moves it to the top, de-duplicated by id.
    pub fn touch_recent(&mut self, id: &str, path: &Path, name: &str) {
        self.recent_projects
            .retain(|r| r.id != id && r.path != path);
        self.recent_projects.insert(
            0,
            RecentProject {
                id: id.into(),
                path: path.into(),
                name: name.into(),
                opened_at: now_iso(),
            },
        );
        self.recent_projects.truncate(MAX_RECENT);
    }

    pub fn remove_recent(&mut self, id: &str) {
        self.recent_projects.retain(|r| r.id != id);
    }
}

/// Something that happened while loading configuration that the user should know about.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigNotice {
    pub kind: ConfigNoticeKind,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigNoticeKind {
    CreatedDefaults,
    RestoredFromBackup,
    InvalidFileQuarantined,
    FieldReset,
}

/// Loads and saves `config.json` in a directory, keeping `config.backup.json`
/// as the last known-good copy.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    dir: PathBuf,
    documents_dir: PathBuf,
}

impl ConfigStore {
    pub fn new(config_dir: impl Into<PathBuf>, documents_dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: config_dir.into(),
            documents_dir: documents_dir.into(),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    pub fn backup_path(&self) -> PathBuf {
        self.dir.join("config.backup.json")
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Load configuration. Never fails; problems are reported as notices and
    /// the recovered configuration is written back.
    pub fn load(&self) -> (AppConfig, Vec<ConfigNotice>) {
        let defaults = AppConfig::defaults(&self.documents_dir);
        let mut notices = Vec::new();
        let path = self.path();

        let primary = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(map)) => Some(map),
                Ok(_) | Err(_) => {
                    let quarantined = self
                        .dir
                        .join(format!("config.invalid-{}.json", now_stamp()));
                    let _ = fs::rename(&path, &quarantined);
                    tracing::warn!(?quarantined, "config.json was not valid JSON; quarantined");
                    notices.push(ConfigNotice {
                        kind: ConfigNoticeKind::InvalidFileQuarantined,
                        message: format!(
                            "Your settings file could not be read and was renamed to {}.",
                            quarantined
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                        ),
                    });
                    None
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                tracing::warn!(error = %e, "config.json unreadable");
                None
            }
        };

        let source = match primary {
            Some(map) => Some(map),
            None => {
                let backup = fs::read(self.backup_path())
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                    .and_then(|v| v.as_object().cloned());
                if backup.is_some() {
                    notices.push(ConfigNotice {
                        kind: ConfigNoticeKind::RestoredFromBackup,
                        message: "Settings were restored from the last good backup.".into(),
                    });
                } else if notices.is_empty() {
                    notices.push(ConfigNotice {
                        kind: ConfigNoticeKind::CreatedDefaults,
                        message: "Created default settings.".into(),
                    });
                }
                backup
            }
        };

        let config = match source {
            Some(map) => merge_fields(map, &defaults, &mut notices),
            None => defaults,
        };

        if let Err(e) = self.save(&config) {
            tracing::error!(error = %e, "could not write recovered config");
        }
        (config, notices)
    }

    /// Save atomically and refresh the backup copy.
    pub fn save(&self, config: &AppConfig) -> CoreResult<()> {
        write_json_atomic(&self.path(), config)?;
        write_json_atomic(&self.backup_path(), config)?;
        Ok(())
    }
}

/// Take each top-level field from `map` if it deserializes, otherwise the default.
fn merge_fields(
    map: Map<String, Value>,
    defaults: &AppConfig,
    notices: &mut Vec<ConfigNotice>,
) -> AppConfig {
    let default_map = match serde_json::to_value(defaults) {
        Ok(Value::Object(m)) => m,
        _ => unreachable!("AppConfig serializes to an object"),
    };
    let mut out = Map::new();
    for (key, default_value) in default_map {
        let chosen = match map.get(&key) {
            None => default_value,
            Some(Value::Array(items)) if key == "recentProjects" => {
                // Keep each valid entry; drop only the broken ones.
                let valid: Vec<Value> = items
                    .iter()
                    .filter(|i| serde_json::from_value::<RecentProject>((*i).clone()).is_ok())
                    .cloned()
                    .collect();
                if valid.len() != items.len() {
                    notices.push(ConfigNotice {
                        kind: ConfigNoticeKind::FieldReset,
                        message: format!(
                            "{} invalid recent-project entr{} removed.",
                            items.len() - valid.len(),
                            if items.len() - valid.len() == 1 {
                                "y was"
                            } else {
                                "ies were"
                            }
                        ),
                    });
                }
                Value::Array(valid)
            }
            Some(candidate) => {
                if field_valid(&key, candidate) {
                    candidate.clone()
                } else {
                    notices.push(ConfigNotice {
                        kind: ConfigNoticeKind::FieldReset,
                        message: format!(
                            "Setting \"{key}\" was invalid and was reset to its default."
                        ),
                    });
                    default_value
                }
            }
        };
        out.insert(key, chosen);
    }
    // config_version is always the current one after migration (none needed yet).
    out.insert("configVersion".into(), Value::from(CONFIG_VERSION));
    serde_json::from_value(Value::Object(out)).unwrap_or_else(|_| defaults.clone())
}

fn field_valid(key: &str, v: &Value) -> bool {
    use serde_json::from_value as fv;
    match key {
        "configVersion" => v.as_u64().is_some(),
        "projectsDirectory"
        | "customEffectsDirectory"
        | "addonLibraryDirectory"
        | "framesDirectory" => v.as_str().is_some_and(|s| !s.trim().is_empty()),
        "recentProjects" => fv::<Vec<RecentProject>>(v.clone()).is_ok(),
        "ui" => fv::<UiSettings>(v.clone()).is_ok(),
        "backups" => fv::<BackupSettings>(v.clone()).is_ok_and(|b| b.keep >= 1 && b.keep <= 1000),
        "liveSites" => fv::<BTreeMap<String, PathBuf>>(v.clone()).is_ok(),
        _ => true,
    }
}
