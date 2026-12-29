//! Tauri commands: the only interface between the UI and the core.
//! Every command returns `Result<T, CoreError>`; errors reach the UI as
//! `{ code, message }`.

use crate::state::AppState;
use cardforge_core::addons::demo::{self as demo_addon, DemoUpdateCheck};
use cardforge_core::addons::export::{
    self as addon_export, ExportDefaults, ExportPlan, ExportRequest, ExportResult,
};
use cardforge_core::addons::library::Library;
use cardforge_core::addons::update::{
    self as addon_update, RemovalReport, UpdateOptions, UpdatePlan, UpdateReport,
};
use cardforge_core::addons::{
    self,
    install::{self as addon_install, InstallOptions, InstallPlan, InstallReport, InstalledInfo},
    manifest::AddonType,
    package, AddonReport,
};
use cardforge_core::agreements::Agreement;
use cardforge_core::assets::{self, AssetKind, ConflictPolicy, ImportOptions, ImportOutcome};
use cardforge_core::backup;
use cardforge_core::config::{AppConfig, ConfigNotice, GuideSettings, Theme};
use cardforge_core::decks::{self, Deck, DeckImport, DeckInput, DeckReport};
use cardforge_core::extensions::deps::{self, EffectReport};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::limited;
use cardforge_core::packs;
use cardforge_core::project::{
    self, OpenOptions, Project, ProjectOpenReport, ProjectSummary, ValidationReport,
};
use cardforge_core::publish::{self, player_terms};
use cardforge_core::scripting::{Limits, Sandbox, API_VERSION};
use cardforge_core::setup::{
    self, cards,
    model::{Card, GameRules, SetupItem, SetupKind},
    refs::Usage,
    ruleset, ItemInput, SetupSnapshot,
};
use cardforge_core::terms::Terms;
use cardforge_core::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::State;

pub(crate) type Cmd<T> = Result<T, CoreError>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    scripting_api_version: &'static str,
    database_schema_version: u32,
    project_format_version: u32,
    config_path: PathBuf,
    log_dir: PathBuf,
    official_effects_dir: PathBuf,
    startup_notices: Vec<ConfigNotice>,
    /// Whether the terms of use in force were agreed to on this computer.
    terms_accepted: bool,
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        scripting_api_version: API_VERSION,
        database_schema_version: cardforge_core::db::latest_version(),
        project_format_version: project::FORMAT_VERSION,
        config_path: state.config_path(),
        log_dir: state.paths.log_dir.clone(),
        official_effects_dir: state.paths.official_effects.clone(),
        startup_notices: state.startup_notices.clone(),
        terms_accepted: state.agreements.current(&Terms::homebrew()).is_some(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TermsView {
    #[serde(flatten)]
    terms: Terms,
    text_sha256: String,
    agreement: Option<Agreement>,
    /// The record of agreements is not as Homebrew wrote it.
    record_changed: bool,
}

#[tauri::command]
pub fn terms_of_use(state: State<'_, AppState>) -> TermsView {
    agreed_view(&state, Terms::homebrew())
}

/// A text with whether it was agreed to.
pub(crate) fn agreed_view(state: &AppState, terms: Terms) -> TermsView {
    TermsView {
        text_sha256: terms.text_sha256(),
        agreement: state.agreements.current(&terms),
        record_changed: state.agreements.changed(),
        terms,
    }
}

#[tauri::command]
pub fn agree_to_terms(state: State<'_, AppState>, text_sha256: String) -> Cmd<Agreement> {
    let a = state
        .agreements
        .agree(&Terms::homebrew(), &text_sha256, env!("CARGO_PKG_VERSION"))?;
    tracing::info!(version = %a.version, "terms of use agreed to");
    Ok(a)
}

/// Close Homebrew, for someone who does not agree to the terms.
#[tauri::command]
pub fn quit_app(app: tauri::AppHandle, state: State<'_, AppState>) {
    state.shutdown();
    app.exit(0);
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config().clone()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    projects_directory: Option<PathBuf>,
    custom_effects_directory: Option<PathBuf>,
    addon_library_directory: Option<PathBuf>,
    frames_directory: Option<PathBuf>,
    theme: Option<Theme>,
    backup_on_open: Option<bool>,
    backups_keep: Option<u32>,
    guide: Option<GuideSettings>,
}

#[tauri::command]
pub fn update_settings(state: State<'_, AppState>, patch: SettingsPatch) -> Cmd<AppConfig> {
    for dir in [
        &patch.projects_directory,
        &patch.custom_effects_directory,
        &patch.addon_library_directory,
        &patch.frames_directory,
    ]
    .into_iter()
    .flatten()
    {
        if dir.as_os_str().is_empty() || !dir.is_absolute() {
            return Err(CoreError::Validation(format!(
                "\"{}\" must be a full folder path",
                dir.display()
            )));
        }
        std::fs::create_dir_all(dir).map_err(|e| CoreError::io(dir, e))?;
    }
    if let Some(k) = patch.backups_keep {
        if !(1..=1000).contains(&k) {
            return Err(CoreError::Validation(
                "backups to keep must be between 1 and 1000".into(),
            ));
        }
    }
    state.update_config(|c| {
        if let Some(v) = patch.projects_directory {
            c.projects_directory = v;
        }
        if let Some(v) = patch.custom_effects_directory {
            c.custom_effects_directory = v;
        }
        if let Some(v) = patch.addon_library_directory {
            c.addon_library_directory = v;
        }
        if let Some(v) = patch.frames_directory {
            c.frames_directory = v;
        }
        if let Some(v) = patch.theme {
            c.ui.theme = v;
        }
        if let Some(v) = patch.guide {
            c.ui.guide = v;
        }
        if let Some(v) = patch.backup_on_open {
            c.backups.on_open = v;
        }
        if let Some(v) = patch.backups_keep {
            c.backups.keep = v;
        }
    })
}

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> Cmd<Vec<project::ListedProject>> {
    let dir = state.config().projects_directory.clone();
    project::list(&dir)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    summary: ProjectSummary,
    read_only: bool,
    open_report: ProjectOpenReport,
    schema_version: u32,
    created_at: String,
    format_version: u32,
}

fn view(p: &Project) -> CoreResult<ProjectView> {
    Ok(ProjectView {
        summary: p.summary(),
        read_only: p.is_read_only(),
        open_report: p.open_report.clone(),
        schema_version: p.db().schema_version()?,
        created_at: p.manifest().created_at.clone(),
        format_version: p.manifest().format_version,
    })
}

/// Whoever starts a project chose what is in it: the ready-made parts wait on
/// its page, but are not offered as news.
pub(crate) fn not_offered(p: &Project) {
    if let Err(e) = setup::ready::settle(p) {
        tracing::warn!(error = %e, "could not note that the ready-made parts need no offer");
    }
}

/// Gives a new game its finished screens. Without them it still works.
pub(crate) fn dress(p: &mut Project, whole: bool) {
    if let Err(e) = setup::ready::dress(p, whole) {
        tracing::warn!(error = %e, "could not set up the front end");
        p.open_report
            .warnings
            .push(format!("the front end could not be set up: {e}"));
    }
}

pub(crate) fn install_project(state: &AppState, p: Project) -> CoreResult<ProjectView> {
    let v = view(&p)?;
    let (id, root, name) = (
        p.id().to_string(),
        p.root().to_path_buf(),
        p.manifest().name.clone(),
    );
    // Replacing the previous project drops it, which closes it and releases its lock.
    *state.project() = Some(p);
    state.update_config(|c| c.touch_recent(&id, &root, &name))?;
    Ok(v)
}

#[tauri::command]
pub fn create_project(
    state: State<'_, AppState>,
    name: String,
    description: String,
    include_demo: Option<bool>,
) -> Cmd<ProjectView> {
    let dir = state.config().projects_directory.clone();
    *state.project() = None;
    let mut p = Project::create(&dir, &name, &description)?;
    if include_demo.unwrap_or(false) {
        if let Err(e) = setup::demo::add(&p).and_then(|_| decks::add_demo(&p)) {
            // The project itself is fine; report the demo problem without failing creation.
            tracing::warn!(error = %e, "could not add demo content");
            p.open_report
                .warnings
                .push(format!("the demo content could not be added: {e}"));
        }
        sync_addons(&mut p);
    } else {
        dress(&mut p, false);
    }
    not_offered(&p);
    install_project(&state, p)
}

#[tauri::command]
pub fn open_project(state: State<'_, AppState>, path: PathBuf) -> Cmd<ProjectView> {
    let backups = state.config().backups.clone();
    // Opening the project that is already open just returns it.
    if let Some(p) = state.project().as_ref() {
        if dunce::canonicalize(&path).ok().as_deref() == Some(p.root()) {
            return view(p);
        }
    }
    *state.project() = None;
    let p = Project::open(
        &path,
        OpenOptions {
            backup_on_open: backups.on_open,
            keep_backups: backups.keep,
        },
    )?;
    install_project(&state, p)
}

#[tauri::command]
pub fn close_project(state: State<'_, AppState>) {
    *bench_guard(&state) = None;
    *table_guard(&state) = None;
    crate::match_commands::close_theater(state.clone());
    *state.project() = None;
}

#[tauri::command]
pub fn current_project(state: State<'_, AppState>) -> Cmd<Option<ProjectView>> {
    state.project().as_ref().map(view).transpose()
}

#[tauri::command]
pub fn update_project(
    state: State<'_, AppState>,
    name: Option<String>,
    description: Option<String>,
) -> Cmd<ProjectView> {
    let v = state.with_project(|p| {
        p.update_details(name.as_deref(), description.as_deref())?;
        view(p)
    })?;
    let (id, root, name) = (
        v.summary.id.clone(),
        v.summary.path.clone(),
        v.summary.name.clone(),
    );
    state.update_config(|c| {
        if c.recent_projects.iter().any(|r| r.id == id) {
            c.touch_recent(&id, &root, &name)
        }
    })?;
    Ok(v)
}

#[tauri::command]
pub fn duplicate_project(
    state: State<'_, AppState>,
    path: PathBuf,
    new_name: String,
) -> Cmd<ProjectSummary> {
    let dir = state.config().projects_directory.clone();
    project::duplicate(&path, &dir, &new_name)
}

#[tauri::command]
pub fn validate_project(path: PathBuf) -> ValidationReport {
    project::validate(&path)
}

#[tauri::command]
pub fn remove_recent(state: State<'_, AppState>, id: String) -> Cmd<AppConfig> {
    state.update_config(|c| c.remove_recent(&id))
}

#[tauri::command]
pub fn list_assets(state: State<'_, AppState>) -> Cmd<Vec<assets::Asset>> {
    state.with_project(|p| assets::list(p))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    source: PathBuf,
    outcome: Option<ImportOutcome>,
    error: Option<CoreError>,
}

#[tauri::command]
pub fn import_assets(
    state: State<'_, AppState>,
    paths: Vec<PathBuf>,
    kind: AssetKind,
    on_conflict: ConflictPolicy,
    allow_duplicate: bool,
) -> Cmd<Vec<ImportResult>> {
    state.with_project(|p| {
        Ok(paths
            .into_iter()
            .map(|src| {
                match assets::import(
                    p,
                    &src,
                    kind,
                    ImportOptions {
                        on_conflict,
                        allow_duplicate,
                    },
                ) {
                    Ok(o) => ImportResult {
                        source: src,
                        outcome: Some(o),
                        error: None,
                    },
                    Err(e) => ImportResult {
                        source: src,
                        outcome: None,
                        error: Some(e),
                    },
                }
            })
            .collect())
    })
}

#[tauri::command]
pub fn remove_asset(state: State<'_, AppState>, id: String, confirmed: bool) -> Cmd<PathBuf> {
    state.with_project(|p| assets::remove(p, &id, confirmed))
}

#[tauri::command]
pub fn scan_assets(state: State<'_, AppState>, deep: bool) -> Cmd<assets::ScanReport> {
    state.with_project(|p| assets::scan(p, deep))
}

#[tauri::command]
pub fn adopt_asset(state: State<'_, AppState>, relative_path: String) -> Cmd<assets::Asset> {
    state.with_project(|p| assets::adopt(p, &relative_path))
}

#[tauri::command]
pub fn list_backups(state: State<'_, AppState>) -> Cmd<Vec<backup::BackupEntry>> {
    state.with_project(|p| backup::list_backups(p.root()))
}

#[tauri::command]
pub fn create_backup(state: State<'_, AppState>) -> Cmd<PathBuf> {
    state.with_project(|p| backup::create_backup(p, "manual"))
}

/// Restore the open project from one of its backups. The project is closed,
/// restored (current data saved to a pre-restore backup first), then reopened.
#[tauri::command]
pub fn restore_backup(
    state: State<'_, AppState>,
    backup_path: PathBuf,
    confirmed: bool,
) -> Cmd<ProjectView> {
    let root = state.with_project(|p| Ok(p.root().to_path_buf()))?;
    if !backup_path.starts_with(root.join("backups")) {
        return Err(CoreError::Validation(
            "backup must be inside this project's backups folder".into(),
        ));
    }
    if !confirmed {
        return Err(CoreError::Cancelled(
            "restoring a backup needs confirmation".into(),
        ));
    }
    *state.project() = None;
    let restore = backup::restore_backup(&root, &backup_path, true);
    let reopened = Project::open(
        &root,
        OpenOptions {
            backup_on_open: false,
            keep_backups: 1,
        },
    )?;
    let v = install_project(&state, reopened)?;
    restore?;
    Ok(v)
}

#[tauri::command]
pub fn export_project(state: State<'_, AppState>, dest_file: PathBuf) -> Cmd<PathBuf> {
    state.with_project(|p| backup::export_project(p, &dest_file))
}

#[tauri::command]
pub fn import_project(state: State<'_, AppState>, archive: PathBuf) -> Cmd<ProjectSummary> {
    let dir = state.config().projects_directory.clone();
    let mut ids: Vec<String> = project::list(&dir)?
        .into_iter()
        .filter_map(|l| l.summary.map(|s| s.id))
        .collect();
    ids.extend(state.config().recent_projects.iter().map(|r| r.id.clone()));
    backup::import_project(&archive, &dir, &ids)
}

pub(crate) fn registry(state: &AppState) -> Cmd<Registry> {
    let mut sources = vec![(EffectSource::Official, state.paths.official_effects.clone())];
    if let Some(p) = state.project().as_ref() {
        sources.push((EffectSource::Project, p.root().join("effects")));
    }
    sources.push((
        EffectSource::Custom,
        state.config().custom_effects_directory.clone(),
    ));
    let sandbox = Sandbox::new(Limits::default())?;
    Ok(extensions::discover(&sources, &sandbox))
}

#[tauri::command]
pub fn discover_effects(state: State<'_, AppState>) -> Cmd<Registry> {
    registry(&state)
}

/// Every effect the editor can offer (built-in and usable Lua effects).
#[tauri::command]
pub fn effect_library(
    state: State<'_, AppState>,
) -> Cmd<Vec<cardforge_core::effects::library::LibraryEffect>> {
    Ok(cardforge_core::effects::library::build(&registry(&state)?))
}

/// Custom effects the open project uses: dependencies and warnings
/// (missing, broken, incompatible, wrong kind, parameters, version changes).
#[tauri::command]
pub fn custom_effect_report(state: State<'_, AppState>) -> Cmd<EffectReport> {
    let reg = registry(&state)?;
    state.with_project(|p| deps::report(p, &reg))
}

/// Accept the installed version of these effects after checking them.
#[tauri::command]
pub fn accept_effect_versions(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<EffectReport> {
    let reg = registry(&state)?;
    state.with_project(|p| deps::accept_versions(p, &reg, &ids))
}

/// Copy a custom effect folder into the open project so it travels with it.
#[tauri::command]
pub fn copy_effect_into_project(state: State<'_, AppState>, folder: PathBuf) -> Cmd<PathBuf> {
    let reg = registry(&state)?;
    let effect = reg
        .effects
        .iter()
        .find(|e| e.folder == folder)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("no effect folder {}", folder.display())))?;
    state.with_project(|p| deps::copy_into_project(p.root(), &effect))
}

// ------------------------------------------------------------- test bench

use cardforge_core::engine::bench::{Bench, BenchSetup, BenchView, ReplaySummary};
use cardforge_core::engine::{Command, Viewer};

pub(crate) fn bench_guard(state: &AppState) -> std::sync::MutexGuard<'_, Option<Bench>> {
    state.bench.lock().unwrap_or_else(|p| p.into_inner())
}

/// Run `f` on the bench match of the open project.
pub(crate) fn with_bench<T>(
    state: &AppState,
    f: impl FnOnce(&mut Bench, &mut Project) -> CoreResult<T>,
) -> CoreResult<T> {
    state.with_project(|p| {
        let mut guard = bench_guard(state);
        match guard.as_mut() {
            Some(b) if b.project_id == p.summary().id => f(b, p),
            _ => Err(CoreError::NotFound(
                "no test match is running; start one first".into(),
            )),
        }
    })
}

/// Start a developer (hotseat) match on the open project.
#[tauri::command]
pub fn start_test_match(
    state: State<'_, AppState>,
    setup: BenchSetup,
    viewer: Viewer,
) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let bench = state.with_project(|p| Bench::start(p, &reg, setup))?;
    let view = bench.tools_view(viewer, None)?;
    *bench_guard(&state) = Some(bench);
    Ok(view)
}

/// The running test match, or nothing.
#[tauri::command]
pub fn test_match_view(state: State<'_, AppState>, viewer: Viewer) -> Cmd<Option<BenchView>> {
    match with_bench(&state, |b, _| b.tools_view(viewer, None)) {
        Ok(v) => Ok(Some(v)),
        Err(CoreError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Run a command for a player; a refused command comes back as `error`.
#[tauri::command]
pub fn test_match_command(
    state: State<'_, AppState>,
    player: usize,
    command: Command,
    viewer: Viewer,
) -> Cmd<BenchView> {
    with_bench(&state, |b, _| {
        let mut v = b.apply(player, command, viewer)?;
        v.tools = Some(b.history());
        Ok(v)
    })
}

/// Let the computer make its next move in the test match (when a computer
/// seat has to act). Thinking runs off the main thread.
#[tauri::command]
pub async fn test_match_ai_step(state: State<'_, AppState>, viewer: Viewer) -> Cmd<BenchView> {
    let job = with_bench(&state, |b, _| Ok(b.ai_job()))?;
    let Some(job) = job else {
        return with_bench(&state, |b, _| b.tools_view(viewer, None));
    };
    let decision = tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the computer player stopped: {e}")))?;
    with_bench(&state, |b, _| {
        let mut v = b.ai_apply(decision, viewer)?;
        v.tools = Some(b.history());
        Ok(v)
    })
}

/// Start the match again with the same decks and seed, using the project as it is now.
#[tauri::command]
pub fn restart_test_match(state: State<'_, AppState>, viewer: Viewer) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    with_bench(&state, |b, p| {
        b.restart(p, &reg)?;
        b.tools_view(viewer, None)
    })
}

/// Take back the test match's last `steps` commands.
#[tauri::command]
pub fn test_match_undo(state: State<'_, AppState>, steps: usize, viewer: Viewer) -> Cmd<BenchView> {
    with_bench(&state, |b, _| {
        b.undo(steps)?;
        b.tools_view(viewer, None)
    })
}

/// Play the last undone command again.
#[tauri::command]
pub fn test_match_redo(state: State<'_, AppState>, viewer: Viewer) -> Cmd<BenchView> {
    with_bench(&state, |b, _| {
        let error = b.redo().err().map(|e| e.to_string());
        b.tools_view(viewer, error)
    })
}

/// The test match as it was after `step` commands (the live match at the end).
#[tauri::command]
pub fn test_match_view_at(
    state: State<'_, AppState>,
    step: usize,
    viewer: Viewer,
) -> Cmd<BenchView> {
    with_bench(&state, |b, _| b.view_at(step, viewer))
}

/// Save the test match so far as a replay; returns its file name.
#[tauri::command]
pub fn save_test_replay(state: State<'_, AppState>, name: String) -> Cmd<String> {
    with_bench(&state, |b, p| b.save_replay(p, &name))
}

#[tauri::command]
pub fn list_test_replays(state: State<'_, AppState>) -> Cmd<Vec<ReplaySummary>> {
    state.with_project(|p| Ok(Bench::list_replays(p)))
}

#[tauri::command]
pub fn delete_test_replay(state: State<'_, AppState>, file: String) -> Cmd<()> {
    state.with_project(|p| Bench::delete_replay(p, &file))
}

/// Open a saved replay as the test match, showing its first step. If the
/// game changed, the replay stops where it no longer fits and `error` says so.
#[tauri::command]
pub fn open_test_replay(
    state: State<'_, AppState>,
    file: String,
    viewer: Viewer,
) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let (mut bench, stopped) = state.with_project(|p| Bench::open_replay(p, &reg, &file))?;
    let mut view = bench.view_at(0, viewer)?;
    view.error = stopped;
    *bench_guard(&state) = Some(bench);
    Ok(view)
}

/// Add the demo decks the project lacks (only entries for cards the
/// project has). Returns how many were added.
#[tauri::command]
pub fn add_demo_decks(state: State<'_, AppState>) -> Cmd<usize> {
    state.change("Add sample decks", "decks", decks::add_demo)
}

#[tauri::command]
pub fn end_test_match(state: State<'_, AppState>) {
    *bench_guard(&state) = None;
}

// ------------------------------------------------------------- game table

pub(crate) fn table_guard(state: &AppState) -> std::sync::MutexGuard<'_, Option<Bench>> {
    state.table.lock().unwrap_or_else(|p| p.into_inner())
}

pub(crate) fn with_table<T>(
    state: &AppState,
    f: impl FnOnce(&mut Bench, &mut Project) -> CoreResult<T>,
) -> CoreResult<T> {
    state.with_project(|p| {
        let mut guard = table_guard(state);
        match guard.as_mut() {
            Some(b) if b.project_id == p.summary().id => f(b, p),
            _ => Err(CoreError::NotFound(
                "no match is running on the table; start one first".into(),
            )),
        }
    })
}

/// Sealed and draft test: an event and what the player sees of it. The
/// screen keeps the event; nothing is saved to the project.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitedTest {
    event: limited::LimitedEvent,
    view: limited::LimitedView,
}

fn limited_test(
    state: &State<'_, AppState>,
    event: Option<limited::LimitedEvent>,
    f: impl FnOnce(
        &setup::refs::State,
        Option<limited::LimitedEvent>,
    ) -> CoreResult<limited::LimitedEvent>,
) -> Cmd<LimitedTest> {
    state.with_project(|p| {
        let s = setup::refs::State::load(&p.db().conn())?;
        let event = event.map(|mut e| {
            limited::tidy(&s, &mut e);
            e
        });
        let event = f(&s, event)?;
        let view = limited::view(&s, &event);
        Ok(LimitedTest { event, view })
    })
}

/// Sealed and draft test: start an event as a player of the published game would.
#[tauri::command]
pub fn test_limited_start(
    state: State<'_, AppState>,
    mode: limited::LimitedMode,
    seed: Option<u64>,
) -> Cmd<LimitedTest> {
    limited_test(&state, None, |s, _| {
        limited::start(s, mode, seed.unwrap_or_else(packs::random_seed))
    })
}

/// Sealed and draft test: the event as it stands (after edits to the project).
#[tauri::command]
pub fn test_limited_view(
    state: State<'_, AppState>,
    event: limited::LimitedEvent,
) -> Cmd<LimitedTest> {
    limited_test(&state, Some(event), |_, e| Ok(e.unwrap()))
}

/// Sealed and draft test: take a card from the pack in front of the player.
#[tauri::command]
pub fn test_limited_pick(
    state: State<'_, AppState>,
    event: limited::LimitedEvent,
    card_id: String,
) -> Cmd<LimitedTest> {
    limited_test(&state, Some(event), |s, e| {
        let mut e = e.unwrap();
        limited::pick(s, &mut e, &card_id)?;
        Ok(e)
    })
}

/// Sealed and draft test: keep the deck being built; `auto`: build one.
#[tauri::command]
pub fn test_limited_save_deck(
    state: State<'_, AppState>,
    event: limited::LimitedEvent,
    cards: Vec<decks::DeckEntry>,
    leader_id: Option<String>,
    auto: bool,
) -> Cmd<LimitedTest> {
    limited_test(&state, Some(event), |s, e| {
        let mut e = e.unwrap();
        let (cards, leader_id) = if auto && e.ready() {
            limited::auto_deck(s, &e.pool)
        } else {
            (cards, leader_id)
        };
        limited::set_deck(s, &mut e, cards, leader_id)?;
        Ok(e)
    })
}

/// Sealed and draft test: play the event's deck against a rival at the
/// table (a normal match, as in the published game).
#[tauri::command]
pub fn start_limited_test_match(
    state: State<'_, AppState>,
    event: limited::LimitedEvent,
    rival: usize,
    level: cardforge_core::engine::ai::AiLevel,
    player_name: String,
) -> Cmd<BenchView> {
    let setup = state.with_project(|p| {
        let s = setup::refs::State::load(&p.db().conn())?;
        let mut e = event;
        limited::tidy(&s, &mut e);
        limited::match_setup(&s, &e, rival, level, &player_name)
    })?;
    start_table_match(state, setup, Viewer::Player(0))
}

/// Start a match on the game table: a hotseat match (`developer: false`)
/// or a developer test match.
#[tauri::command]
pub fn start_table_match(
    state: State<'_, AppState>,
    setup: BenchSetup,
    viewer: Viewer,
) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let table = state.with_project(|p| {
        let t = Bench::start(p, &reg, setup)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(viewer, None)?;
    *table_guard(&state) = Some(table);
    Ok(view)
}

/// Set the table for a campaign being tried out.
pub(crate) fn start_campaign_table(state: &AppState, setup: BenchSetup) -> Cmd<BenchView> {
    let reg = registry(state)?;
    let table = state.with_project(|p| {
        let t = Bench::start(p, &reg, setup)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(Viewer::Player(0), None)?;
    *table_guard(state) = Some(table);
    Ok(view)
}

/// Count the table's match for the campaign being tried out, if it was its
/// battle and is over.
#[tauri::command]
pub fn test_campaign_fought(
    state: State<'_, AppState>,
    id: String,
    journey: cardforge_core::campaign::Journey,
) -> Cmd<cardforge_core::campaign::Tested> {
    let table = table_guard(&state);
    let t = table
        .as_ref()
        .ok_or_else(|| CoreError::NotFound("no match is being played".into()))?;
    state.with_project(|p| cardforge_core::campaign::test_fought(p, &id, journey, t.game()))
}

/// As `test_campaign_fought`, for a run being tried out.
#[tauri::command]
pub fn test_run_fought(
    state: State<'_, AppState>,
    id: String,
    run: cardforge_core::run::Current,
) -> Cmd<cardforge_core::run::TestedRun> {
    let table = table_guard(&state);
    let t = table
        .as_ref()
        .ok_or_else(|| CoreError::NotFound("no match is being played".into()))?;
    state.with_project(|p| cardforge_core::run::test_fought(p, &id, run, t.game()))
}

/// Count the fight a test of a run is at as won, without playing it.
#[tauri::command]
pub fn test_run_win(
    state: State<'_, AppState>,
    id: String,
    run: cardforge_core::run::Current,
) -> Cmd<cardforge_core::run::TestedRun> {
    state.with_project(|p| cardforge_core::run::test_win(p, &id, run))
}

/// Save the table match after a change; a failed save is logged, not fatal.
pub(crate) fn save_table(t: &Bench, p: &Project) {
    if let Err(e) = t.save_record(p) {
        tracing::warn!("could not save the table match: {e}");
    }
}

/// How many commands the saved table match has, if one can be resumed.
#[tauri::command]
pub fn saved_table_match(state: State<'_, AppState>) -> Cmd<Option<usize>> {
    state.with_project(|p| Ok(Bench::saved(p)))
}

/// Resume the saved table match (replayed on the project as it is now).
#[tauri::command]
pub fn resume_table_match(state: State<'_, AppState>, viewer: Viewer) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let table = state.with_project(|p| Bench::resume(p, &reg))?;
    let view = table.view(viewer, None)?;
    *table_guard(&state) = Some(table);
    Ok(view)
}

/// Throw away the saved table match.
#[tauri::command]
pub fn discard_saved_table_match(state: State<'_, AppState>) -> Cmd<()> {
    state.with_project(|p| {
        Bench::clear_saved(p);
        Ok(())
    })
}

#[tauri::command]
pub fn table_match_view(state: State<'_, AppState>, viewer: Viewer) -> Cmd<Option<BenchView>> {
    match with_table(&state, |b, _| b.view(viewer, None)) {
        Ok(v) => Ok(Some(v)),
        Err(CoreError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub fn table_match_command(
    state: State<'_, AppState>,
    player: usize,
    command: Command,
    viewer: Viewer,
    version: Option<usize>,
) -> Cmd<BenchView> {
    with_table(&state, |b, p| {
        let v = b.apply_at(player, command, viewer, version)?;
        if v.error.is_none() {
            save_table(b, p);
        }
        Ok(v)
    })
}

/// Let the computer make its next move on the table (when a computer seat
/// has to act). Thinking runs off the main thread.
#[tauri::command]
pub async fn table_ai_step(state: State<'_, AppState>, viewer: Viewer) -> Cmd<BenchView> {
    let job = with_table(&state, |b, _| Ok(b.ai_job()))?;
    let Some(job) = job else {
        return with_table(&state, |b, _| b.view(viewer, None));
    };
    let decision = tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the computer player stopped: {e}")))?;
    with_table(&state, |b, p| {
        let v = b.ai_apply(decision, viewer)?;
        save_table(b, p);
        Ok(v)
    })
}

#[tauri::command]
pub fn restart_table_match(state: State<'_, AppState>, viewer: Viewer) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    with_table(&state, |b, p| {
        b.restart(p, &reg)?;
        save_table(b, p);
        b.view(viewer, None)
    })
}

#[tauri::command]
pub fn end_table_match(state: State<'_, AppState>) {
    let _ = state.with_project(|p| {
        Bench::clear_saved(p);
        Ok(())
    });
    *table_guard(&state) = None;
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum RevealTarget {
    Project,
    ProjectsDirectory,
    CustomEffects,
    AddonLibrary,
    Frames,
    Logs,
    Config,
}

/// Open one of CardForge's known folders in the system file manager.
#[tauri::command]
pub fn reveal(app: tauri::AppHandle, state: State<'_, AppState>, target: RevealTarget) -> Cmd<()> {
    use tauri_plugin_opener::OpenerExt;
    let path = match target {
        RevealTarget::Project => state.with_project(|p| Ok(p.root().to_path_buf()))?,
        RevealTarget::ProjectsDirectory => state.config().projects_directory.clone(),
        RevealTarget::CustomEffects => state.config().custom_effects_directory.clone(),
        RevealTarget::AddonLibrary => state.config().addon_library_directory.clone(),
        RevealTarget::Frames => state.config().frames_directory.clone(),
        RevealTarget::Logs => state.paths.log_dir.clone(),
        RevealTarget::Config => state.paths.config_dir.clone(),
    };
    std::fs::create_dir_all(&path).map_err(|e| CoreError::io(&path, e))?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| CoreError::Other(format!("could not open folder: {e}")))
}

#[tauri::command]
pub fn log_frontend_error(message: String, stack: Option<String>) {
    // The page decides what it sends; keep one report from flooding the log.
    let message = cardforge_core::fsutil::clip(&message, 2_000);
    let stack = cardforge_core::fsutil::clip(&stack.unwrap_or_default(), 8_000);
    tracing::error!(%message, stack, "frontend error");
}

// ------------------------------------------------------------- game setup

#[tauri::command]
pub fn get_setup(state: State<'_, AppState>) -> Cmd<SetupSnapshot> {
    state.with_project(|p| setup::snapshot(p.db()))
}

/// The AI Opponents screen's preview of an opponent's settings: the plan in
/// words, the goals read from the rules and the problems it can see.
#[tauri::command]
pub fn preview_ai_opponent(
    state: State<'_, AppState>,
    name: String,
    data: serde_json::Value,
) -> Cmd<cardforge_core::engine::ai::OpponentPreview> {
    let reg = registry(&state)?;
    state.with_project(|p| {
        let data: cardforge_core::setup::opponents::AiOpponentData = serde_json::from_value(data)
            .map_err(|e| {
            CoreError::Validation(format!("the opponent's settings could not be read: {e}"))
        })?;
        let def = cardforge_core::engine::bench::game_def(p, &reg, None)?;
        let decks = cardforge_core::decks::list(p.db())?;
        Ok(cardforge_core::engine::ai::preview(
            &def,
            &name,
            &data,
            &|id| decks.iter().any(|d| d.id == id),
        ))
    })
}

/// AI Opponents' Quick check: a few fast matches in the background (a few
/// seconds each), reporting wins, match length and goals met.
#[tauri::command]
pub async fn quick_check_ai_opponent(
    state: State<'_, AppState>,
    setup: cardforge_core::engine::quick::QuickCheckSetup,
) -> Cmd<cardforge_core::engine::quick::QuickCheckReport> {
    let reg = registry(&state)?;
    let job = state.with_project(|p| cardforge_core::engine::quick::prepare(p, &reg, &setup))?;
    let report = tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the quick check stopped: {e}")))??;
    Ok(report)
}

#[tauri::command]
pub fn save_setup_item(
    state: State<'_, AppState>,
    kind: SetupKind,
    item: ItemInput,
) -> Cmd<SetupItem> {
    state.change(&format!("Save {}", kind.label()), kind.table(), |p| {
        setup::save_item(p, kind, item)
    })
}

#[tauri::command]
pub fn setup_item_usages(
    state: State<'_, AppState>,
    kind: SetupKind,
    id: String,
) -> Cmd<Vec<Usage>> {
    state.with_project(|p| setup::usages(p.db(), kind, &id))
}

#[tauri::command]
pub fn delete_setup_item(
    state: State<'_, AppState>,
    kind: SetupKind,
    id: String,
    confirmed: bool,
) -> Cmd<setup::DeleteReport> {
    state.change(&format!("Delete {}", kind.label()), kind.table(), |p| {
        setup::delete_item(p, kind, &id, confirmed)
    })
}

#[tauri::command]
pub fn reorder_setup_items(
    state: State<'_, AppState>,
    kind: SetupKind,
    ids: Vec<String>,
) -> Cmd<()> {
    state.change(&format!("Reorder the {} list", kind.label()), "", |p| {
        setup::reorder(p, kind, &ids)
    })
}

#[tauri::command]
pub fn save_rules(state: State<'_, AppState>, rules: GameRules) -> Cmd<GameRules> {
    state.change("Save game rules", "", |p| setup::save_rules(p, &rules))
}

#[tauri::command]
pub fn add_demo_content(state: State<'_, AppState>) -> Cmd<ruleset::ImportReport> {
    state.with_project(|p| {
        let report = setup::demo::add(p)?;
        decks::add_demo(p)?;
        sync_addons(p);
        Ok(report)
    })
}

#[tauri::command]
pub fn remove_demo_content(
    state: State<'_, AppState>,
    confirmed: bool,
) -> Cmd<setup::demo::RemovalReport> {
    state.with_project(|p| {
        let report = setup::demo::remove(p, confirmed)?;
        decks::remove_demo(p)?;
        sync_addons(p);
        Ok(report)
    })
}

/// Keeps all the demo content as the project's own (it loses the demo mark).
#[tauri::command]
pub fn promote_demo_content(
    state: State<'_, AppState>,
    confirmed: bool,
) -> Cmd<setup::demo::PromoteReport> {
    state.with_project(|p| {
        let report = setup::demo::promote(p, confirmed)?;
        sync_addons(p);
        Ok(report)
    })
}

/// Whether this version of CardForge has newer demo content for the open
/// project. Only checks; the person decides whether to update.
#[tauri::command]
pub fn demo_update_check(state: State<'_, AppState>) -> Cmd<DemoUpdateCheck> {
    let sandbox = addon_sandbox()?;
    state.with_project(|p| demo_addon::update_check(p, &sandbox))
}

#[tauri::command]
pub fn plan_demo_update(state: State<'_, AppState>) -> Cmd<UpdatePlan> {
    let sandbox = addon_sandbox()?;
    state.with_project(|p| demo_addon::plan_update(p, &sandbox))
}

#[tauri::command]
pub fn preview_demo_update(
    state: State<'_, AppState>,
    options: UpdateOptions,
) -> Cmd<UpdateReport> {
    let sandbox = addon_sandbox()?;
    state.with_project(|p| demo_addon::preview_update(p, &sandbox, &options))
}

/// Updates demo items the person has not changed to this version's demo.
#[tauri::command]
pub fn update_demo_content(
    state: State<'_, AppState>,
    options: UpdateOptions,
) -> Cmd<UpdateReport> {
    let sandbox = addon_sandbox()?;
    state.with_project(|p| demo_addon::apply_update(p, &sandbox, &options))
}

/// Keeps project.json's list of addons in step with the database.
pub(crate) fn sync_addons(p: &mut Project) {
    if let Err(e) = p.sync_addons() {
        tracing::warn!(error = %e, "could not update the addons list in project.json");
    }
}

/// The addon library folder, checked.
fn library(state: &State<'_, AppState>, sandbox: &Sandbox) -> Library {
    let dir = state.config().addon_library_directory.clone();
    Library::scan(&dir, sandbox)
}

/// The files in the addon library folder, each with its status.
#[tauri::command]
pub fn addon_library(state: State<'_, AppState>) -> Cmd<Library> {
    let sandbox = addon_sandbox()?;
    Ok(library(&state, &sandbox))
}

fn addon_sandbox() -> CoreResult<Sandbox> {
    Sandbox::new(Limits::default())
}

fn read_addon(path: &std::path::Path) -> CoreResult<package::Package> {
    package::read(path, package::Limits::default())
}

/// Checks an addon file without a project: identity, contents, scripts, problems.
#[tauri::command]
pub fn inspect_addon(path: PathBuf) -> Cmd<AddonReport> {
    Ok(addons::inspect(&path, &addon_sandbox()?))
}

/// What installing the addon into the open project needs decided, and what blocks it.
#[tauri::command]
pub fn plan_addon_install(state: State<'_, AppState>, path: PathBuf) -> Cmd<InstallPlan> {
    let pkg = read_addon(&path)?;
    let sandbox = addon_sandbox()?;
    let lib = library(&state, &sandbox);
    state.with_project(|p| addon_install::plan_using(p, &pkg, &sandbox, &lib))
}

/// Runs the install and rolls it back, so the person sees exactly what would change.
#[tauri::command]
pub fn preview_addon_install(
    state: State<'_, AppState>,
    path: PathBuf,
    options: InstallOptions,
) -> Cmd<InstallReport> {
    let pkg = read_addon(&path)?;
    let sandbox = addon_sandbox()?;
    let lib = library(&state, &sandbox);
    state.with_project(|p| addon_install::preview_using(p, &pkg, &sandbox, &options, &lib))
}

#[tauri::command]
pub fn install_addon(
    state: State<'_, AppState>,
    path: PathBuf,
    options: InstallOptions,
) -> Cmd<InstallReport> {
    let pkg = read_addon(&path)?;
    let sandbox = addon_sandbox()?;
    let lib = library(&state, &sandbox);
    state.with_project(|p| addon_install::install_using(p, &pkg, &sandbox, &options, &lib))
}

#[tauri::command]
pub fn installed_addons(state: State<'_, AppState>) -> Cmd<Vec<InstalledInfo>> {
    state.with_project(|p| addon_install::installed(p))
}

/// Compares a new version of an installed addon with what the project has now.
#[tauri::command]
pub fn plan_addon_update(state: State<'_, AppState>, path: PathBuf) -> Cmd<UpdatePlan> {
    let pkg = read_addon(&path)?;
    let sandbox = addon_sandbox()?;
    state.with_project(|p| addon_update::plan(p, &pkg, &sandbox))
}

/// Runs the update and rolls it back, so the person sees exactly what would change.
#[tauri::command]
pub fn preview_addon_update(
    state: State<'_, AppState>,
    path: PathBuf,
    options: UpdateOptions,
) -> Cmd<UpdateReport> {
    let pkg = read_addon(&path)?;
    let sandbox = addon_sandbox()?;
    state.with_project(|p| addon_update::preview(p, &pkg, &sandbox, &options))
}

#[tauri::command]
pub fn update_addon(
    state: State<'_, AppState>,
    path: PathBuf,
    options: UpdateOptions,
) -> Cmd<UpdateReport> {
    let pkg = read_addon(&path)?;
    let sandbox = addon_sandbox()?;
    state.with_project(|p| addon_update::update(p, &pkg, &sandbox, &options))
}

/// What removing an addon would delete and keep; changes nothing.
#[tauri::command]
pub fn addon_removal_preview(state: State<'_, AppState>, addon_id: String) -> Cmd<RemovalReport> {
    state.with_project(|p| addon_update::removal_preview(p, &addon_id))
}

#[tauri::command]
pub fn remove_addon(
    state: State<'_, AppState>,
    addon_id: String,
    confirmed: bool,
) -> Cmd<RemovalReport> {
    state.with_project(|p| addon_update::remove(p, &addon_id, confirmed))
}

/// Where the export screen starts: the last export's details and choices.
#[tauri::command]
pub fn addon_export_defaults(state: State<'_, AppState>) -> Cmd<ExportDefaults> {
    state.with_project(|p| addon_export::defaults(p))
}

/// What an export of these choices contains and what stops it; writes nothing.
#[tauri::command]
pub fn plan_addon_export(state: State<'_, AppState>, request: ExportRequest) -> Cmd<ExportPlan> {
    // The registry reads the open project's folder, so it is built before the project is locked.
    let reg = registry(&state)?;
    state.with_project(|p| addon_export::plan(p, &reg, &request))
}

/// Writes the addon (to the project's exports folder unless a file is chosen).
#[tauri::command]
pub fn export_addon(
    state: State<'_, AppState>,
    request: ExportRequest,
    dest_file: Option<PathBuf>,
) -> Cmd<ExportResult> {
    let reg = registry(&state)?;
    let sandbox = addon_sandbox()?;
    state.with_project(|p| addon_export::export(p, &reg, &sandbox, &request, dest_file.as_deref()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonProjectView {
    project: ProjectView,
    install: InstallReport,
}

/// Creates a new project and installs a game addon into it. If the install
/// fails, the new (still empty) project folder is removed again.
#[tauri::command]
pub fn create_project_from_addon(
    state: State<'_, AppState>,
    name: String,
    description: String,
    path: PathBuf,
    options: InstallOptions,
) -> Cmd<AddonProjectView> {
    let pkg = read_addon(&path)?;
    let sandbox = addon_sandbox()?;
    if pkg.manifest.kind != AddonType::Game {
        return Err(CoreError::Validation(format!(
            "{} is a content pack; a new project starts from a game addon, then packs are installed into it",
            pkg.manifest.name
        )));
    }
    // Anything else that blocks the install (a failed check, an incompatible
    // version) is reported by the install itself, and the folder is removed.
    let dir = state.config().projects_directory.clone();
    *state.project() = None;
    let mut p = Project::create(&dir, &name, &description)?;
    let lib = library(&state, &sandbox);
    let report = match addon_install::install_using(&mut p, &pkg, &sandbox, &options, &lib) {
        Ok(r) => r,
        Err(e) => {
            let root = p.root().to_path_buf();
            drop(p);
            if let Err(rm) = std::fs::remove_dir_all(&root) {
                tracing::warn!(error = %rm, path = %root.display(), "could not remove the unfinished project");
            }
            return Err(e);
        }
    };
    not_offered(&p);
    let project = install_project(&state, p)?;
    Ok(AddonProjectView {
        project,
        install: report,
    })
}

#[tauri::command]
pub fn export_ruleset(state: State<'_, AppState>, dest_file: PathBuf) -> Cmd<PathBuf> {
    state.with_project(|p| ruleset::export(p, &dest_file).map(|_| dest_file.clone()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesetPreview {
    name: String,
    exported_with: String,
    item_count: usize,
    has_rules: bool,
}

#[tauri::command]
pub fn preview_ruleset(file: PathBuf) -> Cmd<RulesetPreview> {
    let f = ruleset::read_file(&file)?;
    Ok(RulesetPreview {
        name: f.name,
        exported_with: f.exported_with,
        item_count: f.items.len(),
        has_rules: f.rules.is_some(),
    })
}

#[tauri::command]
pub fn import_ruleset(
    state: State<'_, AppState>,
    file: PathBuf,
    options: ruleset::ImportOptions,
    confirmed: bool,
) -> Cmd<ruleset::ImportReport> {
    if (options.replace_existing || options.replace_rules) && !confirmed {
        return Err(CoreError::Cancelled(
            "replacing existing setup needs confirmation".into(),
        ));
    }
    let f = ruleset::read_file(&file)?;
    state.change("Import game setup", "", |p| ruleset::import(p, &f, options))
}

// ---------------------------------------------------------- decks

#[tauri::command]
pub fn list_decks(state: State<'_, AppState>) -> Cmd<Vec<Deck>> {
    state.with_project(|p| decks::list(p.db()))
}

#[tauri::command]
pub fn get_deck(state: State<'_, AppState>, id: String) -> Cmd<Deck> {
    state.with_project(|p| decks::get(p.db(), &id))
}

#[tauri::command]
pub fn save_deck(state: State<'_, AppState>, input: DeckInput) -> Cmd<Deck> {
    state.change("Save deck", "decks", |p| decks::save(p, input))
}

/// Save a main deck and the secondary deck built together with it.
#[tauri::command]
pub fn save_deck_pair(
    state: State<'_, AppState>,
    primary: DeckInput,
    secondary: DeckInput,
) -> Cmd<(Deck, Deck)> {
    state.change("Save deck", "decks", |p| {
        decks::save_pair(p, primary, secondary)
    })
}

#[tauri::command]
pub fn rename_deck(state: State<'_, AppState>, id: String, name: String) -> Cmd<Deck> {
    state.change("Rename deck", "decks", |p| decks::rename(p, &id, &name))
}

#[tauri::command]
pub fn duplicate_deck(state: State<'_, AppState>, id: String) -> Cmd<Deck> {
    state.change("Duplicate deck", "decks", |p| decks::duplicate(p, &id))
}

#[tauri::command]
pub fn delete_deck(state: State<'_, AppState>, id: String, confirmed: bool) -> Cmd<()> {
    state.change("Delete deck", "decks", |p| decks::delete(p, &id, confirmed))
}

/// Check cards against the deck rules (a saved deck, or the editor's draft).
#[tauri::command]
pub fn check_deck_cards(
    state: State<'_, AppState>,
    cards: Vec<decks::DeckEntry>,
    leader_id: Option<String>,
    kind: Option<decks::DeckKind>,
    format_id: Option<String>,
) -> Cmd<DeckReport> {
    state.with_project(|p| {
        Ok(decks::check_in_format(
            setup::refs::State::load(&p.db().conn())?,
            &cards,
            leader_id.as_deref(),
            kind.unwrap_or_default(),
            format_id.as_deref(),
        ))
    })
}

/// Pack test: what a player with this pretend collection would see.
#[tauri::command]
pub fn test_pack_status(
    state: State<'_, AppState>,
    collection: packs::TestCollection,
) -> Cmd<packs::PackStatus> {
    state.with_project(|p| {
        Ok(packs::test_status(
            &setup::refs::State::load(&p.db().conn())?,
            &collection,
        ))
    })
}

/// Pack test: open packs into a pretend collection (nothing is saved).
#[tauri::command]
pub fn test_open_packs(
    state: State<'_, AppState>,
    collection: packs::TestCollection,
    pack_id: String,
    count: u32,
) -> Cmd<packs::PackOpening> {
    state.with_project(|p| {
        packs::test_open(
            &setup::refs::State::load(&p.db().conn())?,
            &collection,
            &pack_id,
            count,
        )
    })
}

#[tauri::command]
pub fn check_deck(state: State<'_, AppState>, id: String) -> Cmd<DeckReport> {
    state.with_project(|p| decks::check_deck(p, &id))
}

#[tauri::command]
pub fn export_deck(state: State<'_, AppState>, id: String, dest_file: PathBuf) -> Cmd<PathBuf> {
    state.with_project(|p| decks::export_to(p, &id, &dest_file).map(|_| dest_file.clone()))
}

#[tauri::command]
pub fn import_deck(state: State<'_, AppState>, file: PathBuf) -> Cmd<DeckImport> {
    let f = decks::read_file(&file)?;
    state.change("Import deck", "decks", |p| decks::import(p, &f))
}

#[tauri::command]
pub fn list_cards(state: State<'_, AppState>, query: cards::CardQuery) -> Cmd<Vec<Card>> {
    state.with_project(|p| cards::list(p.db(), &query))
}

// ---------------------------------------------------------- card management

#[tauri::command]
pub fn query_cards(state: State<'_, AppState>, query: cards::CardQuery) -> Cmd<cards::CardPage> {
    state.with_project(|p| cards::query(p.db(), &query))
}

#[tauri::command]
pub fn get_card(state: State<'_, AppState>, id: String) -> Cmd<Card> {
    state.with_project(|p| cards::get(p.db(), &id))
}

#[tauri::command]
pub fn save_card(state: State<'_, AppState>, card: cards::CardInput) -> Cmd<Card> {
    state.change("Save card", "cards", |p| cards::save(p, card))
}

#[tauri::command]
pub fn duplicate_cards(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<Vec<Card>> {
    state.change("Duplicate", "cards", |p| cards::duplicate(p, &ids))
}

#[tauri::command]
pub fn bulk_edit_cards(
    state: State<'_, AppState>,
    ids: Vec<String>,
    edit: cards::BulkEdit,
) -> Cmd<cards::BulkReport> {
    state.change("Edit cards", "cards", |p| cards::bulk_edit(p, &ids, &edit))
}

#[tauri::command]
pub fn trash_cards(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<usize> {
    state.change("Move to trash", "cards", |p| cards::trash(p, &ids))
}

/// Decks and other content that use these cards, checked before trashing.
#[tauri::command]
pub fn card_trash_impact(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<cards::TrashImpact> {
    state.with_project(|p| cards::trash_impact(p, &ids))
}

/// Take cards out of every deck (offered when they go to the trash).
#[tauri::command]
pub fn remove_cards_from_decks(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<usize> {
    state.change("Take cards out of decks", "decks", |p| {
        cards::remove_from_decks(p, &ids)
    })
}

#[tauri::command]
pub fn restore_cards(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<usize> {
    state.change("Restore from trash", "cards", |p| cards::restore(p, &ids))
}

#[tauri::command]
pub fn delete_cards_forever(
    state: State<'_, AppState>,
    ids: Vec<String>,
    confirmed: bool,
) -> Cmd<usize> {
    state.with_project(|p| cards::delete_forever(p, &ids, confirmed))
}

#[tauri::command]
pub fn empty_card_trash(state: State<'_, AppState>, confirmed: bool) -> Cmd<usize> {
    state.with_project(|p| cards::empty_trash(p, confirmed))
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum CardFileFormat {
    Json,
    Csv,
}

#[tauri::command]
pub fn export_cards(
    state: State<'_, AppState>,
    query: cards::CardQuery,
    format: CardFileFormat,
    dest_file: PathBuf,
) -> Cmd<usize> {
    state.with_project(|p| match format {
        CardFileFormat::Json => setup::card_io::export_json(p, &query, &dest_file),
        CardFileFormat::Csv => setup::card_io::export_csv(p, &query, &dest_file),
    })
}

#[tauri::command]
pub fn import_cards(
    state: State<'_, AppState>,
    file: PathBuf,
    options: setup::card_io::CardImportOptions,
    confirmed: bool,
) -> Cmd<setup::card_io::CardImportReport> {
    if options.commit
        && options.on_conflict == setup::card_io::ConflictPolicy::Replace
        && !confirmed
    {
        return Err(CoreError::Cancelled(
            "replacing existing cards needs confirmation".into(),
        ));
    }
    state.change("Import cards", "cards", |p| {
        setup::card_io::import(p, &file, options)
    })
}

// ------------------------------------------------------------ card generator

#[tauri::command]
pub fn generator_default_recipe(state: State<'_, AppState>) -> Cmd<setup::generator::Recipe> {
    state.with_project(|p| setup::generator::default_recipe(p.db()))
}

#[tauri::command]
pub fn generator_preview(
    state: State<'_, AppState>,
    recipe: setup::generator::Recipe,
    seed: Option<u64>,
) -> Cmd<setup::generator::Preview> {
    state.with_project(|p| setup::generator::preview(p.db(), &recipe, seed))
}

#[tauri::command]
pub fn generator_reroll(
    state: State<'_, AppState>,
    recipe: setup::generator::Recipe,
    slot: setup::generator::Slot,
    seed: u64,
    taken: Vec<String>,
) -> Cmd<setup::generator::GeneratedCard> {
    state.with_project(|p| setup::generator::reroll(p.db(), &recipe, &slot, seed, &taken))
}

#[tauri::command]
pub fn generator_create(
    state: State<'_, AppState>,
    recipe_name: String,
    seed: u64,
    cards: Vec<setup::generator::GeneratedCard>,
) -> Cmd<setup::generator::CreateReport> {
    state.change("Create generated cards", "cards", |p| {
        setup::generator::create(p, &recipe_name, seed, &cards)
    })
}

#[tauri::command]
pub fn generator_batches(state: State<'_, AppState>) -> Cmd<Vec<setup::generator::BatchInfo>> {
    state.with_project(|p| setup::generator::batches(p.db()))
}

#[tauri::command]
pub fn generator_undo_batch(
    state: State<'_, AppState>,
    batch_id: String,
    include_edited: bool,
) -> Cmd<usize> {
    state.change("Remove generated cards", "cards", |p| {
        setup::generator::undo_batch(p, &batch_id, include_edited)
    })
}

#[tauri::command]
pub fn generator_card_notes(
    state: State<'_, AppState>,
    id: String,
) -> Cmd<Option<setup::generator::GeneratedNotes>> {
    state.with_project(|p| setup::generator::notes(p.db(), &id))
}

#[tauri::command]
pub fn generator_clear_needs_ability(state: State<'_, AppState>, ids: Vec<String>) -> Cmd<usize> {
    state.change("Mark ability as done", "cards", |p| {
        setup::generator::clear_needs_ability(p, &ids)
    })
}

#[tauri::command]
pub fn generator_recipes(state: State<'_, AppState>) -> Cmd<Vec<setup::generator::RecipeItem>> {
    state.with_project(|p| setup::generator::list_recipes(p.db()))
}

#[tauri::command]
pub fn generator_save_recipe(
    state: State<'_, AppState>,
    id: Option<String>,
    recipe: setup::generator::Recipe,
) -> Cmd<setup::generator::RecipeItem> {
    state.change("Save recipe", "generator_recipes", |p| {
        setup::generator::save_recipe(p, id, &recipe)
    })
}

#[tauri::command]
pub fn generator_delete_recipe(state: State<'_, AppState>, id: String) -> Cmd<()> {
    state.change("Delete recipe", "generator_recipes", |p| {
        setup::generator::delete_recipe(p, &id)
    })
}

#[tauri::command]
pub fn generator_export_recipe(
    state: State<'_, AppState>,
    recipe: setup::generator::Recipe,
    dest_file: PathBuf,
) -> Cmd<()> {
    state.with_project(|p| {
        let text = setup::generator::export_recipe(p.db(), &recipe)?;
        cardforge_core::fsutil::atomic_write(&dest_file, text.as_bytes())
    })
}

#[tauri::command]
pub fn generator_import_recipe(
    state: State<'_, AppState>,
    file: PathBuf,
) -> Cmd<setup::generator::RecipeImport> {
    state.change("Import recipe", "generator_recipes", |p| {
        let meta = std::fs::metadata(&file).map_err(|e| CoreError::io(&file, e))?;
        if meta.len() > 5_000_000 {
            return Err(CoreError::Validation(
                "this recipe file is too large".into(),
            ));
        }
        let text = std::fs::read_to_string(&file).map_err(|e| CoreError::io(&file, e))?;
        setup::generator::import_recipe(p.db(), &text)
    })
}

// ---------------------------------------------------------------- templates

#[tauri::command]
pub fn publish_template(state: State<'_, AppState>, id: String, note: String) -> Cmd<u32> {
    state.change("Publish template version", "templates", |p| {
        setup::templates::publish(p, &id, &note)
    })
}

#[tauri::command]
pub fn template_versions(
    state: State<'_, AppState>,
    id: String,
) -> Cmd<Vec<setup::templates::VersionSummary>> {
    state.with_project(|p| setup::templates::versions(p.db(), &id))
}

#[tauri::command]
pub fn get_template_version(
    state: State<'_, AppState>,
    id: String,
    version: u32,
) -> Cmd<setup::model::TemplateVersion> {
    state.with_project(|p| setup::templates::get_version(p.db(), &id, version))
}

#[tauri::command]
pub fn template_update_preview(
    state: State<'_, AppState>,
    id: String,
    version: u32,
) -> Cmd<setup::templates::UpdatePreview> {
    state.with_project(|p| setup::templates::update_preview(p.db(), &id, version))
}

#[tauri::command]
pub fn apply_template_version(
    state: State<'_, AppState>,
    id: String,
    version: u32,
    card_ids: Option<Vec<String>>,
) -> Cmd<usize> {
    state.change("Update cards to a template version", "cards", |p| {
        setup::templates::apply_version(p, &id, version, card_ids.as_deref())
    })
}

#[tauri::command]
pub fn restore_template_version(
    state: State<'_, AppState>,
    id: String,
    version: u32,
) -> Cmd<SetupItem> {
    state.change("Restore template version", "templates", |p| {
        setup::templates::restore_version(p, &id, version)
    })
}

#[tauri::command]
pub fn asset_data_url(state: State<'_, AppState>, id: String) -> Cmd<String> {
    state.with_project(|p| cardforge_core::images::asset_data_url(p, &id))
}

#[tauri::command]
pub fn write_png(
    dest_file: PathBuf,
    data: String,
    overwrite: bool,
    dpi: Option<u32>,
) -> Cmd<PathBuf> {
    cardforge_core::images::write_png_at(&dest_file, &data, overwrite, dpi)?;
    Ok(dest_file)
}

// ------------------------------------------------------------------ publish

pub(crate) fn key_store(state: &AppState) -> publish::key::KeyStore {
    publish::key::KeyStore::new(&state.paths.config_dir)
}

/// What the Publish screen needs: the last choices and the publisher key.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishScreen {
    defaults: publish::PublishDefaults,
    key: Option<publish::key::KeyInfo>,
}

#[tauri::command]
pub fn publish_defaults(state: State<'_, AppState>) -> Cmd<PublishScreen> {
    let key = key_store(&state).load()?.map(|k| k.info());
    let defaults = state.with_project(|p| publish::defaults(p))?;
    Ok(PublishScreen { defaults, key })
}

/// What stops a publish of these choices; writes nothing.
#[tauri::command]
pub fn check_publish(
    state: State<'_, AppState>,
    request: publish::PublishRequest,
) -> Cmd<publish::PublishCheck> {
    let key = key_store(&state).load()?;
    let reg = registry(&state)?;
    state.with_project(|p| publish::check(p, &reg, key.as_ref(), &request))
}

/// Make the publisher key (once).
#[tauri::command]
pub fn create_publisher_key(
    state: State<'_, AppState>,
    name: String,
) -> Cmd<publish::key::KeyInfo> {
    Ok(key_store(&state).create(&name)?.info())
}

#[tauri::command]
pub fn rename_publisher(state: State<'_, AppState>, name: String) -> Cmd<publish::key::KeyInfo> {
    Ok(key_store(&state).rename(&name)?.info())
}

#[tauri::command]
pub fn backup_publisher_key(
    state: State<'_, AppState>,
    dest_file: PathBuf,
) -> Cmd<publish::key::KeyInfo> {
    key_store(&state).backup(&dest_file)
}

#[tauri::command]
pub fn restore_publisher_key(
    state: State<'_, AppState>,
    file: PathBuf,
) -> Cmd<publish::key::KeyInfo> {
    key_store(&state).restore(&file)
}

/// Sign and write the `.cfgame` (to the project's exports folder unless a file is chosen).
/// The terms the creator wrote for players.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerTermsView {
    text: String,
    /// Why the game cannot be published with them.
    problem: Option<String>,
}

fn terms_view(t: player_terms::PlayerTerms) -> PlayerTermsView {
    PlayerTermsView {
        problem: player_terms::problem(&t),
        text: t.text,
    }
}

#[tauri::command]
pub fn player_terms(state: State<'_, AppState>) -> Cmd<PlayerTermsView> {
    state
        .with_project(|p| player_terms::load(p))
        .map(terms_view)
}

#[tauri::command]
pub fn save_player_terms(state: State<'_, AppState>, text: String) -> Cmd<PlayerTermsView> {
    state
        .with_project(|p| player_terms::save(p, &text))
        .map(terms_view)
}

#[tauri::command]
pub fn sample_player_terms(filled: player_terms::SampleFor) -> String {
    player_terms::sample(&filled)
}

#[tauri::command]
pub fn publish_game(
    state: State<'_, AppState>,
    request: publish::PublishRequest,
    dest_file: Option<PathBuf>,
) -> Cmd<publish::PublishResult> {
    let key = key_store(&state)
        .load()?
        .ok_or_else(|| CoreError::Validation("make a publisher key first".into()))?;
    let reg = registry(&state)?;
    let sandbox = addon_sandbox()?;
    let addon = crate::sales_commands::addon_for_publish(&state)?;
    state.with_project(|p| {
        publish::publish_with(
            p,
            &reg,
            &sandbox,
            &key,
            &request,
            dest_file.as_deref(),
            addon,
        )
    })
}

/// Where CardForge Player is: `CARDFORGE_PLAYER_EXE`, then the copy installed
/// with CardForge (`<resources>/player/`), then next to CardForge itself (a
/// development build, where both programs land in `target/<profile>/`).
pub(crate) fn player_exe(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    let file = if cfg!(windows) {
        "cardforge-player.exe"
    } else {
        "cardforge-player"
    };
    if let Some(p) = std::env::var_os("CARDFORGE_PLAYER_EXE").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let candidates = [
        app.path()
            .resource_dir()
            .ok()
            .map(|d| d.join("player").join(file)),
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join(file))),
    ];
    candidates.into_iter().flatten().find(|p| p.is_file())
}

/// Whether a standalone zip can be made here, and for which system.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StandaloneInfo {
    available: bool,
    platform: Option<String>,
    player_path: Option<PathBuf>,
}

#[tauri::command]
pub fn standalone_info(app: tauri::AppHandle) -> StandaloneInfo {
    let p = player_exe(&app);
    StandaloneInfo {
        available: p.is_some(),
        platform: p.as_deref().map(publish::standalone::platform_of),
        player_path: p,
    }
}

/// The zip's suggested file name for a published game.
#[tauri::command]
pub fn standalone_zip_name(app: tauri::AppHandle, game_file: PathBuf) -> Cmd<String> {
    let exe = player_exe(&app).ok_or_else(|| {
        CoreError::Validation("Homebrew Player is not installed with this copy of Homebrew".into())
    })?;
    let g = publish::game::read(&game_file)?;
    Ok(publish::standalone::default_zip_name(
        &g.manifest.name,
        &g.manifest.version,
        &exe,
    ))
}

/// Pack a published `.cfgame` with CardForge Player into a zip that runs on its own.
/// Async so the window stays responsive while the Player program is compressed.
#[tauri::command]
pub async fn export_standalone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    game_file: PathBuf,
    dest_file: PathBuf,
) -> Cmd<publish::standalone::StandaloneResult> {
    let exe = player_exe(&app).ok_or_else(|| {
        CoreError::Validation("Homebrew Player is not installed with this copy of Homebrew".into())
    })?;
    let effects = state.paths.official_effects.clone();
    tauri::async_runtime::spawn_blocking(move || {
        publish::standalone::pack(&game_file, &exe, &effects, &dest_file)
    })
    .await
    .map_err(|e| CoreError::Validation(format!("packing stopped unexpectedly: {e}")))?
}

/// Open a `.cfgame` and report what it is, after every check. Changes nothing.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFileInfo {
    manifest: publish::game::GameManifest,
    package_hash: String,
    fingerprint: String,
    decks: Vec<String>,
    cards: u64,
}

#[tauri::command]
pub fn inspect_game_file(path: PathBuf) -> Cmd<GameFileInfo> {
    let g = publish::game::read(&path)?;
    Ok(GameFileInfo {
        fingerprint: publish::key::fingerprint(&g.manifest.publisher.public_key),
        cards: g.addon.manifest.contents.get("cards").copied().unwrap_or(0),
        decks: g.decks.iter().map(|d| d.name.clone()).collect(),
        package_hash: g.package_hash,
        manifest: g.manifest,
    })
}
