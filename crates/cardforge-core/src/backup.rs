//! Project backups, restore, and whole-project export/import (`.cfproj`).
//!
//! Automatic backups live in `<project>/backups/auto-<stamp>-<reason>/` and
//! contain a consistent copy of `game.db` plus `project.json`. Only `auto-*`
//! folders are ever pruned (by the user's "keep" setting); pre-migration,
//! pre-restore and manual backups are never deleted by CardForge.

use crate::db::Database;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{now_stamp, read_json, write_json_atomic};
use crate::project::{
    self, manifest, Project, ProjectManifest, ProjectSummary, DATABASE_FILE, MANIFEST_FILE,
};
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const PROJECT_EXPORT_EXT: &str = "cfproj";

/// Write a backup of an open project. Returns the backup folder.
pub fn create_backup(project: &Project, reason: &str) -> CoreResult<PathBuf> {
    let reason: String = reason
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let prefix = if reason == "manual" { "manual" } else { "auto" };
    let dir = project
        .root()
        .join("backups")
        .join(format!("{prefix}-{}-{reason}", now_stamp()));
    fs::create_dir_all(&dir).at(&dir)?;
    project.backup_database_to(&dir.join("game.db"))?;
    let src = project.root().join(MANIFEST_FILE);
    fs::copy(&src, dir.join(MANIFEST_FILE)).at(&src)?;
    Ok(dir)
}

/// Write a never-pruned safety backup before a risky change, named
/// `pre-<label>-<stamp>/` like the pre-restore backups.
pub fn create_safety_backup(project: &Project, label: &str) -> CoreResult<PathBuf> {
    let label: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let dir = crate::fsutil::unique_path(
        &project
            .root()
            .join("backups")
            .join(format!("pre-{label}-{}", now_stamp())),
    );
    fs::create_dir_all(&dir).at(&dir)?;
    project.backup_database_to(&dir.join("game.db"))?;
    let src = project.root().join(MANIFEST_FILE);
    fs::copy(&src, dir.join(MANIFEST_FILE)).at(&src)?;
    Ok(dir)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub name: String,
    pub path: PathBuf,
    pub kind: String,
}

/// List backup folders and pre-migration database copies, newest first.
pub fn list_backups(project_root: &Path) -> CoreResult<Vec<BackupEntry>> {
    let dir = project_root.join("backups");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for e in fs::read_dir(&dir).at(&dir)? {
        let e = e.at(&dir)?;
        let name = e.file_name().to_string_lossy().to_string();
        let kind = name.split('-').next().unwrap_or("").to_string();
        if matches!(kind.as_str(), "auto" | "manual" | "pre") {
            out.push(BackupEntry {
                kind,
                name,
                path: e.path(),
            });
        }
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(out)
}

/// Delete the oldest `auto-*` backups beyond `keep`.
pub fn prune_backups(project_root: &Path, keep: u32) -> CoreResult<usize> {
    let mut autos: Vec<BackupEntry> = list_backups(project_root)?
        .into_iter()
        .filter(|b| b.kind == "auto" && b.path.is_dir())
        .collect();
    autos.sort_by(|a, b| b.name.cmp(&a.name));
    let mut removed = 0;
    for b in autos.into_iter().skip(keep.max(1) as usize) {
        fs::remove_dir_all(&b.path).at(&b.path)?;
        removed += 1;
    }
    Ok(removed)
}

/// Restore a closed project from a backup folder. The current database and
/// manifest are first saved to `backups/pre-restore-<stamp>/`, so a restore
/// can itself be undone. `confirmed` must be true (explicit user confirmation).
pub fn restore_backup(
    project_root: &Path,
    backup_dir: &Path,
    confirmed: bool,
) -> CoreResult<PathBuf> {
    if !confirmed {
        return Err(CoreError::Cancelled(
            "restoring a backup replaces the current data and needs confirmation".into(),
        ));
    }
    let _lock = project::lock::ProjectLock::acquire(project_root)?;
    let b_db = backup_dir.join("game.db");
    let b_manifest = backup_dir.join(MANIFEST_FILE);
    if !b_db.exists() || !b_manifest.exists() {
        return Err(CoreError::Validation(
            "backup folder must contain game.db and project.json".into(),
        ));
    }
    // Validate the backup before touching anything.
    let m = manifest::parse_manifest(read_json(&b_manifest)?)?;
    Database::open_read_only(&b_db)?;

    let safety = project_root
        .join("backups")
        .join(format!("pre-restore-{}", now_stamp()));
    fs::create_dir_all(&safety).at(&safety)?;
    let cur_db = project_root.join(DATABASE_FILE);
    if cur_db.exists() {
        Database::open_read_only(&cur_db)?.backup_to(&safety.join("game.db"))?;
    }
    let cur_manifest = project_root.join(MANIFEST_FILE);
    if cur_manifest.exists() {
        fs::copy(&cur_manifest, safety.join(MANIFEST_FILE)).at(&cur_manifest)?;
    }
    // Remove WAL side files so the restored database is not mixed with stale pages.
    for ext in ["-wal", "-shm"] {
        let p = PathBuf::from(format!("{}{ext}", cur_db.display()));
        if p.exists() {
            fs::remove_file(&p).at(&p)?;
        }
    }
    let bytes = fs::read(&b_db).at(&b_db)?;
    crate::fsutil::atomic_write(&cur_db, &bytes)?;
    write_json_atomic(&cur_manifest, &m)?;
    tracing::info!(backup = %backup_dir.display(), "project restored from backup");
    Ok(safety)
}

/// Export an open project as a `.cfproj` zip into `dest_dir`. Excludes
/// `.cardforge/`, `backups/` and `exports/`. Returns the written file.
pub fn export_project(project: &Project, dest_file: &Path) -> CoreResult<PathBuf> {
    if dest_file.exists() {
        return Err(CoreError::AlreadyExists(dest_file.display().to_string()));
    }
    let tmp_db = project
        .root()
        .join(".cardforge")
        .join(format!("export-{}.db", now_stamp()));
    project.backup_database_to(&tmp_db)?;
    let result = (|| -> CoreResult<()> {
        if let Some(p) = dest_file.parent() {
            fs::create_dir_all(p).at(p)?;
        }
        let partial = dest_file.with_extension("partial");
        let file = fs::File::create(&partial).at(&partial)?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let root = project.root();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for e in fs::read_dir(&dir).at(&dir)? {
                let e = e.at(&dir)?;
                let path = e.path();
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                let first = rel
                    .components()
                    .next()
                    .map(|c| c.as_os_str().to_string_lossy().to_string());
                if matches!(
                    first.as_deref(),
                    Some(".cardforge" | "backups" | "exports" | "database")
                ) {
                    continue;
                }
                let ft = e.file_type().at(&path)?;
                if ft.is_symlink() {
                    continue;
                }
                let name = rel.to_string_lossy().replace('\\', "/");
                if ft.is_dir() {
                    zip.add_directory(format!("{name}/"), opts)
                        .map_err(zip_err)?;
                    stack.push(path);
                } else {
                    zip.start_file(name, opts).map_err(zip_err)?;
                    let mut f = fs::File::open(&path).at(&path)?;
                    std::io::copy(&mut f, &mut zip).at(&path)?;
                }
            }
        }
        zip.start_file(DATABASE_FILE, opts).map_err(zip_err)?;
        let mut f = fs::File::open(&tmp_db).at(&tmp_db)?;
        std::io::copy(&mut f, &mut zip).at(&tmp_db)?;
        let mut file = zip.finish().map_err(zip_err)?;
        file.flush().at(&partial)?;
        drop(file);
        fs::rename(&partial, dest_file).at(dest_file)?;
        Ok(())
    })();
    let _ = fs::remove_file(&tmp_db);
    result.map(|_| dest_file.to_path_buf())
}

/// Import a `.cfproj` into a new folder under `dest_parent`. If the project id
/// already exists in `existing_ids`, the imported copy gets a new id.
pub fn import_project(
    archive: &Path,
    dest_parent: &Path,
    existing_ids: &[String],
) -> CoreResult<ProjectSummary> {
    const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024; // zip-bomb guard: 8 GB
    let file = fs::File::open(archive).at(archive)?;
    let mut zip = zip::ZipArchive::new(file).map_err(zip_err)?;
    fs::create_dir_all(dest_parent).at(dest_parent)?;
    let staging = dest_parent.join(format!(".import-{}", now_stamp()));
    fs::create_dir(&staging).at(&staging)?;
    let result = (|| -> CoreResult<ProjectSummary> {
        let mut total: u64 = 0;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(zip_err)?;
            let Some(rel) = entry.enclosed_name() else {
                return Err(CoreError::Validation(format!(
                    "archive entry \"{}\" escapes the project folder",
                    entry.name().unwrap_or_default()
                )));
            };
            let out = staging.join(rel);
            if entry.is_dir() {
                fs::create_dir_all(&out).at(&out)?;
                continue;
            }
            if let Some(p) = out.parent() {
                fs::create_dir_all(p).at(p)?;
            }
            let mut f = fs::File::create(&out).at(&out)?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = entry.read(&mut buf).at(&out)?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                if total > MAX_TOTAL_BYTES {
                    return Err(CoreError::Validation(
                        "archive is larger than 8 GB when extracted".into(),
                    ));
                }
                f.write_all(&buf[..n]).at(&out)?;
            }
        }
        let mut m: ProjectManifest =
            manifest::parse_manifest(read_json(&staging.join(MANIFEST_FILE))?)?;
        if !staging.join(DATABASE_FILE).exists() {
            return Err(CoreError::Validation(
                "archive has no database/game.db".into(),
            ));
        }
        if existing_ids.contains(&m.id) {
            let old = m.id.clone();
            m.id = uuid::Uuid::new_v4().to_string();
            let (db, _) = Database::open(&staging.join(DATABASE_FILE), &staging.join("backups"))?;
            db.set_meta("project_id", &m.id)?;
            db.set_meta("imported_from", &old)?;
            write_json_atomic(&staging.join(MANIFEST_FILE), &m)?;
        }
        let report = project::validate(&staging);
        if !report.ok {
            let msgs: Vec<String> = report.findings.iter().map(|f| f.message.clone()).collect();
            return Err(CoreError::Validation(format!(
                "imported project is invalid: {}",
                msgs.join("; ")
            )));
        }
        let dest =
            crate::fsutil::unique_path(&dest_parent.join(crate::fsutil::safe_folder_name(&m.name)));
        fs::rename(&staging, &dest).at(&dest)?;
        for d in project::standard_dirs() {
            let p = dest.join(&d);
            fs::create_dir_all(&p).at(&p)?;
        }
        Ok(ProjectSummary::from((dest.as_path(), &m)))
    })();
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

fn zip_err(e: zip::result::ZipError) -> CoreError {
    CoreError::Other(format!("zip: {e}"))
}
