//! Commands for the ready-made game: the demo game of a first launch, and
//! the parts other games can add.

use crate::commands::{install_project, sync_addons, ProjectView};
use crate::state::AppState;
use cardforge_core::backup;
use cardforge_core::config::ConfigNoticeKind;
use cardforge_core::project::{self, Project};
use cardforge_core::setup::ready::{self, Added, Part, Spot, Status};
use cardforge_core::CoreError;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

const NAME: &str = "Shattered Realms";
const ABOUT: &str =
    "The demo game: cards, decks, a campaign, a shop, packs and rewards, all yours to change.";

#[tauri::command]
pub fn ready_status(state: State<'_, AppState>) -> Cmd<Status> {
    state.with_project(|p| ready::status(p))
}

/// Add parts the game lacks, after a safety backup, and remember that the
/// offer was answered.
#[tauri::command]
pub fn ready_add(state: State<'_, AppState>, parts: Vec<Part>) -> Cmd<Added> {
    state
        .with_project(|p| backup::create_safety_backup(p, "before-ready-made-parts").map(|_| ()))?;
    let added = state.change("Add ready-made parts", "game_rules", |p| {
        ready::add(p, &parts)
    })?;
    state.with_project(|p| ready::settle(p))?;
    Ok(added)
}

/// "No thanks": the parts stay available, but are not offered again.
#[tauri::command]
pub fn ready_dismiss(state: State<'_, AppState>) -> Cmd<()> {
    state.with_project(|p| ready::settle(p))
}

/// Put the game's decks and cards where one is gone; returns what is left.
#[tauri::command]
pub fn ready_fill(state: State<'_, AppState>) -> Cmd<Vec<Spot>> {
    state.change("Fill empty spots", "game_rules", ready::fill)
}

/// Fills a new project with the demo game. A problem is reported with the
/// project, which opens all the same.
pub(crate) fn fill_new(p: &mut Project) {
    if let Err(e) = ready::demo_game(p) {
        tracing::warn!(error = %e, "could not set up the demo game");
        p.open_report
            .warnings
            .push(format!("the demo game could not be set up fully: {e}"));
    }
}

#[tauri::command]
pub fn create_demo_game(
    state: State<'_, AppState>,
    name: String,
    description: String,
) -> Cmd<ProjectView> {
    let dir = state.config().projects_directory.clone();
    *state.project() = None;
    let mut p = Project::create(&dir, &name, &description)?;
    fill_new(&mut p);
    sync_addons(&mut p);
    install_project(&state, p)
}

/// The first launch on this computer: make the demo game, once, unless there
/// are projects already. It is listed, not opened. True when one was made.
#[tauri::command(async)]
pub fn first_launch_game(state: State<'_, AppState>) -> Cmd<bool> {
    static DONE: AtomicBool = AtomicBool::new(false);
    let fresh = (state.startup_notices.iter()).any(|n| n.kind == ConfigNoticeKind::CreatedDefaults);
    if !fresh || DONE.swap(true, Ordering::SeqCst) {
        return Ok(false);
    }
    let dir = state.config().projects_directory.clone();
    if !project::list(&dir)?.is_empty() {
        return Ok(false);
    }
    let mut p = Project::create(&dir, NAME, ABOUT)?;
    fill_new(&mut p);
    let (id, root) = (p.id().to_string(), p.root().to_path_buf());
    drop(p);
    state.update_config(|c| c.touch_recent(&id, &root, NAME))?;
    Ok(true)
}
