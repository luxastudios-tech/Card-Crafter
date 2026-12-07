//! A project's custom effect dependencies: which effects it uses, at which
//! version, and whether they travel with the project. Recorded in the
//! `extension_refs` table and in `project.json`, so a shared project says
//! what it needs before it is opened.

use super::{DiscoveredEffect, EffectSource, Registry};
use crate::effects::usage::{self, EffectWarning};
use crate::error::{CoreError, CoreResult};
use crate::fsutil;
use crate::project::manifest::ExtensionDependency;
use crate::project::Project;
use crate::setup::refs::State;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Most files and bytes copied into a project for one effect.
const MAX_COPY_FILES: usize = 200;
const MAX_COPY_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectReport {
    pub dependencies: Vec<ExtensionDependency>,
    pub warnings: Vec<EffectWarning>,
}

/// The dependencies a project has now. A recorded effect keeps its
/// recorded version until the user accepts a new one.
pub fn dependencies(
    state: &State,
    registry: &Registry,
    previous: &[ExtensionDependency],
) -> Vec<ExtensionDependency> {
    usage::used_ids(state)
        .into_iter()
        .map(|id| {
            let found = registry.resolve(&id);
            let bundled = found.is_some_and(|e| e.source == EffectSource::Project);
            match previous.iter().find(|p| p.id == id) {
                Some(p) => ExtensionDependency {
                    id,
                    version: p.version.clone(),
                    bundled,
                },
                None => ExtensionDependency {
                    id,
                    version: found
                        .and_then(|e| e.version.clone())
                        .unwrap_or_else(|| "unknown".into()),
                    bundled,
                },
            }
        })
        .collect()
}

fn write(project: &mut Project, deps: &[ExtensionDependency]) -> CoreResult<()> {
    let now = fsutil::now_iso();
    project.db().with_transaction(|tx| {
        let keep: Vec<&str> = deps.iter().map(|d| d.id.as_str()).collect();
        let existing: Vec<String> = {
            let mut st = tx.prepare("SELECT effect_id FROM extension_refs")?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for id in existing.iter().filter(|e| !keep.contains(&e.as_str())) {
            tx.execute("DELETE FROM extension_refs WHERE effect_id = ?1", [id])?;
        }
        for d in deps {
            tx.execute(
                "INSERT INTO extension_refs (effect_id, version, bundled, added_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(effect_id) DO UPDATE SET version = excluded.version, bundled = excluded.bundled",
                rusqlite::params![d.id, d.version, d.bundled as i64, now],
            )?;
        }
        Ok(())
    })?;
    if project.manifest().extensions != deps {
        project.set_extensions(deps.to_vec())?;
    }
    Ok(())
}

/// Check the project's custom effects against the installed ones and
/// record its dependencies. Warnings use the versions recorded before.
pub fn report(project: &mut Project, registry: &Registry) -> CoreResult<EffectReport> {
    let state = State::load(&project.db().conn())?;
    let previous = project.manifest().extensions.clone();
    let warnings = usage::check(&state, registry, &previous);
    let deps = dependencies(&state, registry, &previous);
    if !project.is_read_only() {
        write(project, &deps)?;
    }
    Ok(EffectReport {
        dependencies: deps,
        warnings,
    })
}

/// Record the installed version of these effects as the project's
/// version (after the user checked a version change).
pub fn accept_versions(
    project: &mut Project,
    registry: &Registry,
    ids: &[String],
) -> CoreResult<EffectReport> {
    let state = State::load(&project.db().conn())?;
    let mut deps = dependencies(&state, registry, &project.manifest().extensions);
    for d in deps.iter_mut().filter(|d| ids.contains(&d.id)) {
        if let Some(v) = registry.resolve(&d.id).and_then(|e| e.version.clone()) {
            d.version = v;
        }
    }
    write(project, &deps)?;
    let warnings = usage::check(&state, registry, &deps);
    Ok(EffectReport {
        dependencies: deps,
        warnings,
    })
}

/// Copy a custom effect's folder into `<project>/effects/` so the project
/// carries it when shared. Never overwrites: a folder with the same name
/// is refused.
pub fn copy_into_project(project_root: &Path, effect: &DiscoveredEffect) -> CoreResult<PathBuf> {
    if effect.source == EffectSource::Project {
        return Err(CoreError::Validation(
            "this effect is already part of the project".into(),
        ));
    }
    if effect.source == EffectSource::Official {
        return Err(CoreError::Validation(
            "official effects come with CardForge and do not need copying".into(),
        ));
    }
    let name = effect
        .folder
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let safe = fsutil::safe_folder_name(&name);
    if safe.is_empty() {
        return Err(CoreError::Validation(
            "the effect folder has no usable name".into(),
        ));
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![effect.folder.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)
            .map_err(|e| CoreError::Other(format!("{}: {e}", dir.display())))?
        {
            let entry = entry.map_err(|e| CoreError::Other(e.to_string()))?;
            let ft = entry
                .file_type()
                .map_err(|e| CoreError::Other(e.to_string()))?;
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                files += 1;
                bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    if files > MAX_COPY_FILES || bytes > MAX_COPY_BYTES {
        return Err(CoreError::Validation(format!(
            "the effect folder is too large to copy (at most {MAX_COPY_FILES} files and {} MB)",
            MAX_COPY_BYTES / 1024 / 1024
        )));
    }
    let dest = project_root.join("effects").join(&safe);
    if dest.exists() {
        return Err(CoreError::AlreadyExists(format!(
            "the project already has an effect folder called \"{safe}\""
        )));
    }
    fsutil::copy_dir_filtered(&effect.folder, &dest, &|rel| {
        rel.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
    })?;
    Ok(dest)
}
