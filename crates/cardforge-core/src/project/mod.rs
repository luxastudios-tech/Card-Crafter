//! Game projects: create, open, save, duplicate, list and validate.
//!
//! A project is a self-contained folder:
//!
//! ```text
//! <Project>/
//!   project.json            manifest (identity is its UUID, not the folder name)
//!   project.json.bak        previous manifest
//!   database/game.db        this project's own SQLite database
//!   assets/{artwork,icons,backgrounds,fonts,other}/
//!   templates/ effects/ scripts/ decks/ exports/ backups/
//!   .cardforge/             lock + temp files; safe to delete while closed
//! ```

pub mod lock;
pub mod manifest;

use crate::db::{self, Database, OpenReport};
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{
    self, now_iso, now_stamp, read_json, safe_folder_name, unique_path, write_json_atomic,
};
use lock::ProjectLock;
pub use manifest::{ProjectManifest, APP_VERSION, FORMAT_VERSION};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const MANIFEST_FILE: &str = "project.json";
pub const MANIFEST_BACKUP_FILE: &str = "project.json.bak";
pub const DATABASE_FILE: &str = "database/game.db";
pub const ASSET_KINDS: [&str; 6] = [
    "artwork",
    "icons",
    "backgrounds",
    "fonts",
    "sounds",
    "other",
];

/// Directories every project has. Missing ones are recreated on open.
pub fn standard_dirs() -> Vec<String> {
    let mut v: Vec<String> = [
        "database",
        "templates",
        "effects",
        "scripts",
        "decks",
        "exports",
        "backups",
        ".cardforge",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.extend(ASSET_KINDS.iter().map(|k| format!("assets/{k}")));
    v
}

#[derive(Debug, Clone, Copy)]
pub struct OpenOptions {
    pub backup_on_open: bool,
    pub keep_backups: u32,
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self {
            backup_on_open: true,
            keep_backups: 10,
        }
    }
}

/// An open project. Holds the single-writer lock until dropped.
#[derive(Debug)]
pub struct Project {
    root: PathBuf,
    manifest: ProjectManifest,
    db: Database,
    read_only: bool,
    _lock: Option<ProjectLock>,
    pub open_report: ProjectOpenReport,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOpenReport {
    pub database: OpenReport,
    pub recreated_dirs: Vec<String>,
    pub manifest_restored_from_backup: bool,
    pub read_only_reason: Option<String>,
    pub backup: Option<PathBuf>,
    pub warnings: Vec<String>,
}

/// Lightweight description of a project folder for lists and recent projects.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub modified_at: String,
}

impl From<(&Path, &ProjectManifest)> for ProjectSummary {
    fn from((path, m): (&Path, &ProjectManifest)) -> Self {
        Self {
            id: m.id.clone(),
            name: m.name.clone(),
            description: m.description.clone(),
            path: path.to_path_buf(),
            modified_at: m.modified_at.clone(),
        }
    }
}

impl Project {
    /// Create a new project in a new folder under `parent_dir`.
    /// The folder name is derived from `name`; a numeric suffix is added if needed.
    pub fn create(parent_dir: &Path, name: &str, description: &str) -> CoreResult<Project> {
        manifest::validate_name(name)?;
        fs::create_dir_all(parent_dir).at(parent_dir)?;
        let root = unique_path(&parent_dir.join(safe_folder_name(name)));
        fs::create_dir(&root).at(&root)?;
        match Self::initialize(&root, name, description) {
            Ok(p) => Ok(p),
            Err(e) => {
                // We created this folder moments ago; nothing of the user's is in it.
                let _ = fs::remove_dir_all(&root);
                Err(e)
            }
        }
    }

    fn initialize(root: &Path, name: &str, description: &str) -> CoreResult<Project> {
        for d in standard_dirs() {
            let p = root.join(&d);
            fs::create_dir_all(&p).at(&p)?;
        }
        let lock = ProjectLock::acquire(root)?;
        let (db, report) = Database::open(&root.join(DATABASE_FILE), &root.join("backups"))?;
        let manifest = ProjectManifest::new(name, description, db::latest_version());
        db.set_meta("project_id", &manifest.id)?;
        db.set_meta("created_with", APP_VERSION)?;
        write_json_atomic(&root.join(MANIFEST_FILE), &manifest)?;
        tracing::info!(id = %manifest.id, root = %root.display(), "project created");
        Ok(Project {
            root: root.into(),
            manifest,
            db,
            read_only: false,
            _lock: Some(lock),
            open_report: ProjectOpenReport {
                database: report,
                ..Default::default()
            },
        })
    }

    /// Open an existing project folder.
    pub fn open(root: &Path, opts: OpenOptions) -> CoreResult<Project> {
        // dunce avoids Windows verbatim paths (\\?\C:\...) that would leak into the UI and recent list.
        let root = dunce::canonicalize(root).at(root)?;
        let mut report = ProjectOpenReport::default();

        let (manifest, restored) = read_manifest_with_fallback(&root)?;
        report.manifest_restored_from_backup = restored;
        let mut read_only_reason = match manifest.validate() {
            Ok(()) => None,
            Err(CoreError::TooNew { required, current }) => Some(format!(
                "saved by a newer CardForge ({required}; this is {current})"
            )),
            Err(e) => return Err(e),
        };

        let lock = if read_only_reason.is_none() {
            Some(ProjectLock::acquire(&root)?)
        } else {
            None
        };

        if read_only_reason.is_none() {
            for d in standard_dirs() {
                let p = root.join(&d);
                if !p.exists() {
                    fs::create_dir_all(&p).at(&p)?;
                    report.recreated_dirs.push(d);
                }
            }
        }

        let db_path = root.join(DATABASE_FILE);
        if !db_path.exists() {
            return Err(CoreError::Validation(format!(
                "the project database is missing ({}); restore it from backups/ or a copy of the project",
                db_path.display()
            )));
        }

        let db = if read_only_reason.is_some() {
            Database::open_read_only(&db_path)?
        } else {
            match Database::open(&db_path, &root.join("backups")) {
                Ok((db, r)) => {
                    report.database = r;
                    db
                }
                Err(CoreError::TooNew { required, current }) => {
                    read_only_reason = Some(format!(
                        "saved by a newer CardForge ({required}; this is {current})"
                    ));
                    Database::open_read_only(&db_path)?
                }
                Err(e) => return Err(e),
            }
        };

        let problems = db.integrity_problems()?;
        if !problems.is_empty() {
            return Err(CoreError::Validation(format!(
                "database integrity check failed: {}",
                problems.join("; ")
            )));
        }
        match db.get_meta("project_id")? {
            Some(id) if id == manifest.id => {}
            Some(id) => {
                return Err(CoreError::Validation(format!(
                    "project.json id {} does not match the database's project id {id}",
                    manifest.id
                )))
            }
            None => report
                .warnings
                .push("database has no project id recorded".into()),
        }

        let mut project = Project {
            root: root.clone(),
            manifest,
            db,
            read_only: read_only_reason.is_some(),
            _lock: lock,
            open_report: ProjectOpenReport::default(),
        };
        report.read_only_reason = read_only_reason;

        if !project.read_only {
            if restored {
                project.write_manifest()?;
            }
            // Demo items of projects made before addons belong to the demo addon.
            match project
                .db
                .with_transaction(crate::addons::demo::link_existing)
            {
                Ok(_) => {}
                Err(e) => report
                    .warnings
                    .push(format!("could not link the demo content to its addon: {e}")),
            }
            if let Err(e) = project.sync_addons() {
                report.warnings.push(format!(
                    "could not update the addon list in project.json: {e}"
                ));
            }
            if opts.backup_on_open {
                match crate::backup::create_backup(&project, "open") {
                    Ok(dir) => {
                        report.backup = Some(dir);
                        if let Err(e) =
                            crate::backup::prune_backups(&project.root, opts.keep_backups)
                        {
                            report
                                .warnings
                                .push(format!("could not prune old backups: {e}"));
                        }
                    }
                    Err(e) => report
                        .warnings
                        .push(format!("automatic backup failed: {e}")),
                }
            }
        }
        project.open_report = report;
        tracing::info!(id = %project.manifest.id, read_only = project.read_only, "project opened");
        Ok(project)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest(&self) -> &ProjectManifest {
        &self.manifest
    }

    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn db(&self) -> &Database {
        &self.db
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn summary(&self) -> ProjectSummary {
        ProjectSummary::from((self.root.as_path(), &self.manifest))
    }

    pub fn ensure_writable(&self) -> CoreResult<()> {
        if self.read_only {
            Err(CoreError::Validation("project is open read-only".into()))
        } else {
            Ok(())
        }
    }

    /// Update name and/or description, then save.
    pub fn update_details(
        &mut self,
        name: Option<&str>,
        description: Option<&str>,
    ) -> CoreResult<()> {
        self.ensure_writable()?;
        if let Some(n) = name {
            manifest::validate_name(n)?;
            self.manifest.name = n.trim().into();
        }
        if let Some(d) = description {
            self.manifest.description = d.trim().into();
        }
        self.save()
    }

    /// Record the custom effects the project depends on, then save.
    pub fn set_extensions(&mut self, deps: Vec<manifest::ExtensionDependency>) -> CoreResult<()> {
        self.ensure_writable()?;
        self.manifest.extensions = deps;
        self.save()
    }

    /// Make the `addons` list in project.json match the addons in the database.
    pub fn sync_addons(&mut self) -> CoreResult<()> {
        let addons: Vec<manifest::InstalledAddon> = {
            let conn = self.db.conn();
            let mut stmt =
                conn.prepare("SELECT id, version, package_hash FROM addons ORDER BY id")?;
            let rows = stmt.query_map([], |r| {
                Ok(manifest::InstalledAddon {
                    id: r.get(0)?,
                    version: r.get(1)?,
                    package_hash: r.get(2)?,
                })
            })?;
            rows.collect::<Result<_, _>>()?
        };
        if addons != self.manifest.addons {
            self.set_addons(addons)?;
        }
        Ok(())
    }

    pub fn set_addons(&mut self, addons: Vec<manifest::InstalledAddon>) -> CoreResult<()> {
        self.ensure_writable()?;
        self.manifest.addons = addons;
        self.save()
    }

    /// Persist the manifest (database writes are already durable per transaction).
    pub fn save(&mut self) -> CoreResult<()> {
        self.ensure_writable()?;
        self.manifest.modified_at = now_iso();
        self.manifest.compatibility.last_saved_with = APP_VERSION.into();
        self.manifest.compatibility.database_schema_version = self.db.schema_version()?;
        self.write_manifest()
    }

    fn write_manifest(&self) -> CoreResult<()> {
        let path = self.root.join(MANIFEST_FILE);
        if path.exists() {
            let bak = self.root.join(MANIFEST_BACKUP_FILE);
            // Keep the previous good version; copy then atomic-replace.
            if read_json::<serde_json::Value>(&path).is_ok() {
                let bytes = fs::read(&path).at(&path)?;
                fsutil::atomic_write(&bak, &bytes)?;
            }
        }
        write_json_atomic(&path, &self.manifest)
    }

    /// Copy this project's database consistently to `dest`.
    pub fn backup_database_to(&self, dest: &Path) -> CoreResult<()> {
        self.db.backup_to(dest)
    }
}

/// Read `project.json`; if it is missing or unreadable, fall back to `project.json.bak`.
fn read_manifest_with_fallback(root: &Path) -> CoreResult<(ProjectManifest, bool)> {
    let main = root.join(MANIFEST_FILE);
    let primary_err = match read_json::<serde_json::Value>(&main).and_then(manifest::parse_manifest)
    {
        Ok(m) => return Ok((m, false)),
        Err(e @ CoreError::TooNew { .. }) => {
            // Parseable but newer: still load it (read-only decided by caller).
            let v = read_json::<serde_json::Value>(&main)?;
            let m: ProjectManifest = serde_json::from_value(v).map_err(|_| e)?;
            return Ok((m, false));
        }
        Err(e) => e,
    };
    let bak = root.join(MANIFEST_BACKUP_FILE);
    if bak.exists() {
        if let Ok(m) = read_json::<serde_json::Value>(&bak).and_then(manifest::parse_manifest) {
            tracing::warn!(error = %primary_err, "project.json invalid; using project.json.bak");
            return Ok((m, true));
        }
    }
    if !main.exists() {
        return Err(CoreError::NotFound(format!(
            "{} is not a CardForge project (no project.json)",
            root.display()
        )));
    }
    Err(primary_err)
}

/// Duplicate a project into a new folder under `dest_parent` with a new id.
/// The source may be open in this process; its database is copied with
/// `VACUUM INTO` so uncommitted WAL content is included consistently.
pub fn duplicate(
    src_root: &Path,
    dest_parent: &Path,
    new_name: &str,
) -> CoreResult<ProjectSummary> {
    manifest::validate_name(new_name)?;
    let (src_manifest, _) = read_manifest_with_fallback(src_root)?;
    src_manifest.validate()?;
    let src_db_path = src_root.join(DATABASE_FILE);
    let src_db = Database::open_read_only(&src_db_path)?;

    fs::create_dir_all(dest_parent).at(dest_parent)?;
    let dest = unique_path(&dest_parent.join(safe_folder_name(new_name)));
    let result = (|| -> CoreResult<ProjectSummary> {
        fsutil::copy_dir_filtered(src_root, &dest, &|rel| {
            let first = rel
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().to_string());
            matches!(
                first.as_deref(),
                Some(".cardforge" | "backups" | "database" | "exports")
            ) || rel == Path::new(MANIFEST_FILE)
                || rel == Path::new(MANIFEST_BACKUP_FILE)
        })?;
        for d in standard_dirs() {
            let p = dest.join(&d);
            fs::create_dir_all(&p).at(&p)?;
        }
        src_db.backup_to(&dest.join(DATABASE_FILE))?;
        drop(src_db);

        let mut m = src_manifest.clone();
        m.id = uuid::Uuid::new_v4().to_string();
        m.name = new_name.trim().into();
        let now = now_iso();
        m.created_at = now.clone();
        m.modified_at = now;
        m.compatibility.created_with = APP_VERSION.into();
        m.compatibility.last_saved_with = APP_VERSION.into();

        let (db, _) = Database::open(&dest.join(DATABASE_FILE), &dest.join("backups"))?;
        db.set_meta("project_id", &m.id)?;
        db.set_meta("duplicated_from", &src_manifest.id)?;
        m.compatibility.database_schema_version = db.schema_version()?;
        drop(db);
        write_json_atomic(&dest.join(MANIFEST_FILE), &m)?;
        Ok(ProjectSummary::from((dest.as_path(), &m)))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&dest);
    }
    result
}

/// Severity of a validation finding.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    pub path: PathBuf,
    pub ok: bool,
    pub summary: Option<ProjectSummary>,
    pub findings: Vec<Finding>,
}

/// Check a project folder without modifying it.
pub fn validate(root: &Path) -> ValidationReport {
    let mut findings = Vec::new();
    let mut summary = None;
    let mut err = |m: String| {
        findings.push(Finding {
            severity: Severity::Error,
            message: m,
        })
    };

    let manifest = match read_json::<serde_json::Value>(&root.join(MANIFEST_FILE))
        .and_then(manifest::parse_manifest)
    {
        Ok(m) => Some(m),
        Err(CoreError::Io { .. }) if !root.join(MANIFEST_FILE).exists() => {
            err("project.json is missing".into());
            None
        }
        Err(e) => {
            err(format!("project.json: {e}"));
            None
        }
    };
    let db_path = root.join(DATABASE_FILE);
    if !db_path.exists() {
        err("database/game.db is missing".into());
    } else {
        match Database::open_read_only(&db_path) {
            Ok(db) => {
                match db.integrity_problems() {
                    Ok(p) if p.is_empty() => {}
                    Ok(p) => err(format!("database integrity: {}", p.join("; "))),
                    Err(e) => err(format!("database could not be checked: {e}")),
                }
                match db.schema_version() {
                    Ok(v) if v > db::latest_version() => err(format!(
                        "database schema {v} is newer than this CardForge supports ({})",
                        db::latest_version()
                    )),
                    Ok(_) => {}
                    Err(e) => err(format!("database schema version unreadable: {e}")),
                }
                if let (Some(m), Ok(Some(id))) = (&manifest, db.get_meta("project_id")) {
                    if id != m.id {
                        err(format!(
                            "database project id {id} does not match project.json id {}",
                            m.id
                        ));
                    }
                }
            }
            Err(e) => err(format!("database could not be opened: {e}")),
        }
    }
    if let Some(m) = &manifest {
        summary = Some(ProjectSummary::from((root, m)));
    }
    for d in standard_dirs() {
        if !root.join(&d).is_dir() {
            findings.push(Finding {
                severity: Severity::Warning,
                message: format!("folder {d}/ is missing (it will be recreated when opened)"),
            });
        }
    }
    let ok = !findings.iter().any(|f| f.severity == Severity::Error);
    ValidationReport {
        path: root.into(),
        ok,
        summary,
        findings,
    }
}

/// One entry of a projects-directory scan.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedProject {
    pub path: PathBuf,
    pub summary: Option<ProjectSummary>,
    pub error: Option<String>,
}

/// List immediate subfolders of `dir` that contain a `project.json`.
pub fn list(dir: &Path) -> CoreResult<Vec<ListedProject>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).at(dir)? {
        let entry = entry.at(dir)?;
        let path = entry.path();
        if !path.is_dir() || !path.join(MANIFEST_FILE).exists() {
            continue;
        }
        let item = match read_json::<serde_json::Value>(&path.join(MANIFEST_FILE))
            .and_then(manifest::parse_manifest)
        {
            Ok(m) => ListedProject {
                summary: Some(ProjectSummary::from((path.as_path(), &m))),
                path,
                error: None,
            },
            Err(e) => ListedProject {
                path,
                summary: None,
                error: Some(e.to_string()),
            },
        };
        out.push(item);
    }
    out.sort_by(|a, b| {
        let ka = a
            .summary
            .as_ref()
            .map(|s| s.modified_at.clone())
            .unwrap_or_default();
        let kb = b
            .summary
            .as_ref()
            .map(|s| s.modified_at.clone())
            .unwrap_or_default();
        kb.cmp(&ka)
    });
    Ok(out)
}

/// Unique, timestamped name helper used by exports and backups.
pub fn stamped(prefix: &str, ext: &str) -> String {
    format!("{prefix}-{}.{ext}", now_stamp())
}
