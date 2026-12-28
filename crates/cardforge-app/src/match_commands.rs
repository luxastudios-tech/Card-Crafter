//! Tauri commands for matches and testing that work on either running match:
//! the test bench's or the game table's.

use crate::commands::{
    bench_guard, install_project, registry, save_table, table_guard, with_bench, with_table, Cmd,
    ProjectView,
};
use crate::state::AppState;
use cardforge_core::engine::bench::{Bench, BenchView};
use cardforge_core::engine::card_tests::{self, CardTestResult};
use cardforge_core::engine::coach::CoachTip;
use cardforge_core::engine::puzzle::{self, PuzzleCheck, PuzzleStatus};
use cardforge_core::engine::recap::Recap;
use cardforge_core::engine::theater::{Theater, TheaterInfo};
use cardforge_core::engine::tutorial::{self, TutorialCheck};
use cardforge_core::engine::{Status, Viewer};
use cardforge_core::feedback::{self, ReportSummary};
use cardforge_core::project::Project;
use cardforge_core::setup::kits::{self, KitInfo};
use cardforge_core::setup::model::{SetupItem, SetupKind};
use cardforge_core::setup::opponent_copy::{self, CopiedOpponent, OtherOpponent};
use cardforge_core::setup::{self, ItemInput};
use cardforge_core::{CoreError, CoreResult};
use serde::Deserialize;
use std::path::PathBuf;
use tauri::State;

/// Which running match a command is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchPlace {
    Bench,
    Table,
}

fn with_match<T>(
    state: &AppState,
    place: MatchPlace,
    f: impl FnOnce(&mut Bench, &mut Project) -> CoreResult<T>,
) -> CoreResult<T> {
    match place {
        MatchPlace::Bench => with_bench(state, f),
        MatchPlace::Table => with_table(state, f),
    }
}

/// The match as the screen shows it: the bench also gets its tools.
fn shown(b: &Bench, place: MatchPlace, viewer: Viewer) -> CoreResult<BenchView> {
    match place {
        MatchPlace::Bench => b.tools_view(viewer, None),
        MatchPlace::Table => b.view(viewer, None),
    }
}

/// Ask the computer what it would do in a player's place. Thinking runs off
/// the main thread; the match does not change.
#[tauri::command]
pub async fn coach_match(
    state: State<'_, AppState>,
    place: MatchPlace,
    player: usize,
) -> Cmd<Option<CoachTip>> {
    let Some(job) = with_match(&state, place, |b, _| Ok(b.coach_job(player)))? else {
        return Ok(None);
    };
    let decision = tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the coach stopped: {e}")))?;
    with_match(&state, place, |b, _| b.coach_tip(decision).map(Some))
}

/// What happened in a finished match: timeline, charts, turning point and
/// the cards that did the most. Worked out off the main thread.
#[tauri::command]
pub async fn match_recap(state: State<'_, AppState>, place: MatchPlace) -> Cmd<Recap> {
    let job = with_match(&state, place, |b, _| b.recap_job())?;
    tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the recap stopped: {e}")))?
}

/// The match after its notes changed: the step the bench is looking back at
/// (`at`), else as it is now.
fn after_notes(
    b: &mut Bench,
    place: MatchPlace,
    at: Option<usize>,
    viewer: Viewer,
) -> CoreResult<BenchView> {
    match (place, at) {
        (MatchPlace::Bench, Some(step)) => b.view_at(step, viewer),
        _ => shown(b, place, viewer),
    }
}

/// Pin a playtest note to a step of the match (none: now). `name` names the
/// replay the first note is kept in.
#[tauri::command]
pub fn add_match_note(
    state: State<'_, AppState>,
    place: MatchPlace,
    step: Option<usize>,
    text: String,
    name: String,
    at: Option<usize>,
    viewer: Viewer,
) -> Cmd<BenchView> {
    with_match(&state, place, |b, p| {
        b.add_note(p, step, &text, &name)?;
        after_notes(b, place, at, viewer)
    })
}

/// Reword a playtest note, or remove it (no text).
#[tauri::command]
pub fn edit_match_note(
    state: State<'_, AppState>,
    place: MatchPlace,
    id: u32,
    text: Option<String>,
    at: Option<usize>,
    viewer: Viewer,
) -> Cmd<BenchView> {
    with_match(&state, place, |b, p| {
        b.edit_note(p, id, text.as_deref())?;
        after_notes(b, place, at, viewer)
    })
}

/// Save the board of the running match as a new scenario: as it is now, or
/// as it was after `step` commands.
#[tauri::command]
pub fn save_match_as_scenario(
    state: State<'_, AppState>,
    place: MatchPlace,
    name: String,
    step: Option<usize>,
) -> Cmd<SetupItem> {
    with_match(&state, place, |b, p| {
        let board = b.as_scenario(step)?;
        let data = serde_json::to_value(board)
            .map_err(|e| CoreError::Other(format!("the board could not be saved: {e}")))?;
        p.db().record("Save scenario", "scenarios", || {
            setup::save_item(
                p,
                SetupKind::Scenario,
                ItemInput {
                    id: None,
                    name,
                    data,
                },
            )
        })
    })
}

/// Save moves `from`..`to` of the running match as a card test (`to` none:
/// to the end). Returns its file name.
#[tauri::command]
pub fn save_card_test(
    state: State<'_, AppState>,
    place: MatchPlace,
    name: String,
    from: usize,
    to: Option<usize>,
) -> Cmd<String> {
    with_match(&state, place, |b, p| {
        card_tests::save(p, b, &name, from, to)
    })
}

/// Run the project's card tests (or one) on the game as it is now, off the
/// main thread.
#[tauri::command]
pub async fn run_card_tests(
    state: State<'_, AppState>,
    file: Option<String>,
) -> Cmd<Vec<CardTestResult>> {
    let reg = registry(&state)?;
    let run = state.with_project(|p| Ok(card_tests::prepare(p, &reg, file.as_deref())))?;
    tauri::async_runtime::spawn_blocking(move || run.run())
        .await
        .map_err(|e| CoreError::Other(format!("the card tests stopped: {e}")))
}

/// Expect a test's result as it is now from now on.
#[tauri::command]
pub fn accept_card_test(state: State<'_, AppState>, file: String) -> Cmd<()> {
    let reg = registry(&state)?;
    state.with_project(|p| card_tests::accept(p, &reg, &file))
}

#[tauri::command]
pub fn rename_card_test(state: State<'_, AppState>, file: String, name: String) -> Cmd<()> {
    state.with_project(|p| card_tests::rename(p, &file, &name))
}

#[tauri::command]
pub fn delete_card_test(state: State<'_, AppState>, file: String) -> Cmd<()> {
    state.with_project(|p| card_tests::delete(p, &file))
}

/// Open a card test on the test bench at its first step, to watch it.
#[tauri::command]
pub fn open_card_test(state: State<'_, AppState>, file: String, viewer: Viewer) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let (mut bench, stopped) = state.with_project(|p| card_tests::open(p, &reg, &file))?;
    let mut view = bench.view_at(0, viewer)?;
    view.error = stopped;
    *bench_guard(&state) = Some(bench);
    Ok(view)
}

/// The project's puzzles and whether they can still be solved.
#[tauri::command]
pub fn puzzle_statuses(state: State<'_, AppState>) -> Cmd<Vec<PuzzleStatus>> {
    let reg = registry(&state)?;
    state.with_project(|p| puzzle::statuses(p, &reg))
}

/// Look for a way to solve a puzzle, off the main thread, and keep it.
#[tauri::command]
pub async fn check_puzzle(state: State<'_, AppState>, id: String) -> Cmd<PuzzleCheck> {
    let reg = registry(&state)?;
    let job = state.with_project(|p| puzzle::prepare(p, &reg, &id))?;
    let found = tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| CoreError::Other(format!("the check stopped: {e}")))??;
    state.change("Keep solution", "scenarios", |p| puzzle::keep(p, found))
}

/// Play a puzzle on the game table, as its players will meet it.
#[tauri::command]
pub fn start_puzzle(state: State<'_, AppState>, id: String) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let table = state.with_project(|p| {
        let t = Bench::start(p, &reg, puzzle::setup(p, &id, "")?)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(Viewer::Player(table.game().state().active_player), None)?;
    *table_guard(&state) = Some(table);
    Ok(view)
}

/// Keep the puzzle just solved on the game table as its solution.
#[tauri::command]
pub fn keep_puzzle_solution(state: State<'_, AppState>) -> Cmd<()> {
    let reg = registry(&state)?;
    with_table(&state, |b, p| {
        let keep = || puzzle::keep_played(p, &reg, b);
        p.db().record("Keep solution", "scenarios", keep)
    })
}

/// Open a puzzle's solution on the test bench at its first step.
#[tauri::command]
pub fn open_puzzle_solution(
    state: State<'_, AppState>,
    id: String,
    viewer: Viewer,
) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let (mut bench, stopped) = state.with_project(|p| puzzle::open_solution(p, &reg, &id))?;
    let mut view = bench.view_at(0, viewer)?;
    view.error = stopped;
    *bench_guard(&state) = Some(bench);
    Ok(view)
}

/// Play a tutorial on the game table, as its players will meet it.
#[tauri::command]
pub fn start_tutorial(state: State<'_, AppState>, id: String) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let table = state.with_project(|p| {
        let t = Bench::start(p, &reg, tutorial::setup(p, &id, "")?)?;
        save_table(&t, p);
        Ok(t)
    })?;
    let view = table.view(Viewer::Player(tutorial::LEARNER), None)?;
    *table_guard(&state) = Some(table);
    Ok(view)
}

/// Go on after a message of the tutorial on the game table.
#[tauri::command]
pub fn tutorial_next(state: State<'_, AppState>, viewer: Viewer) -> Cmd<BenchView> {
    with_table(&state, |b, _| {
        b.tutorial_next();
        b.view(viewer, None)
    })
}

/// Follow a tutorial from the first step to the last, off the main thread.
#[tauri::command]
pub async fn check_tutorial(state: State<'_, AppState>, id: String) -> Cmd<TutorialCheck> {
    let reg = registry(&state)?;
    let job = state.with_project(|p| tutorial::prepare(p, &reg, &id))?;
    tauri::async_runtime::spawn_blocking(move || job.run(true))
        .await
        .map_err(|e| CoreError::Other(format!("the check stopped: {e}")))
}

/// Open a tutorial's board on the test bench, to play what its steps ask.
#[tauri::command]
pub fn record_tutorial(state: State<'_, AppState>, id: String, computer: bool) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let bench =
        state.with_project(|p| Bench::start(p, &reg, tutorial::recording(p, &id, computer)?))?;
    let view = bench.tools_view(Viewer::Developer, None)?;
    *bench_guard(&state) = Some(bench);
    Ok(view)
}

/// Make the moves on the test bench the steps of its tutorial.
#[tauri::command]
pub fn keep_tutorial_moves(state: State<'_, AppState>) -> Cmd<usize> {
    with_bench(&state, |b, p| {
        let keep = || tutorial::keep_recording(p, b);
        p.db().record("Keep tutorial steps", "scenarios", keep)
    })
}

/// The computer opponents of another project's folder.
#[tauri::command]
pub fn other_project_opponents(path: PathBuf) -> Cmd<Vec<OtherOpponent>> {
    opponent_copy::list(&path)
}

/// Copy opponents of another project into the open one.
#[tauri::command]
pub fn copy_opponents(
    state: State<'_, AppState>,
    path: PathBuf,
    ids: Vec<String>,
) -> Cmd<Vec<CopiedOpponent>> {
    state.change("Copy opponents", "ai_opponents", |p| {
        opponent_copy::copy(p, &path, &ids)
    })
}

/// Reports testers sent, newest first.
#[tauri::command]
pub fn tester_reports(state: State<'_, AppState>) -> Cmd<Vec<ReportSummary>> {
    state.with_project(|p| Ok(feedback::list(p)))
}

/// Read a tester's report file into the project.
#[tauri::command]
pub fn add_tester_report(state: State<'_, AppState>, path: PathBuf) -> Cmd<String> {
    state.with_project(|p| feedback::add(p, &path))
}

#[tauri::command]
pub fn set_tester_report_done(state: State<'_, AppState>, file: String, done: bool) -> Cmd<()> {
    state.with_project(|p| feedback::set_done(p, &file, done))
}

#[tauri::command]
pub fn delete_tester_report(state: State<'_, AppState>, file: String) -> Cmd<()> {
    state.with_project(|p| feedback::delete(p, &file))
}

/// Open a report's match on the test bench, as the tester left it. The
/// view's error says when the match goes differently now.
#[tauri::command]
pub fn open_tester_report(
    state: State<'_, AppState>,
    file: String,
    viewer: Viewer,
) -> Cmd<BenchView> {
    let reg = registry(&state)?;
    let (bench, changed) = state.with_project(|p| feedback::open(p, &reg, &file))?;
    let mut view = bench.tools_view(viewer, None)?;
    view.error = changed;
    *bench_guard(&state) = Some(bench);
    Ok(view)
}

/// What to watch in the replay theater.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum TheaterSource {
    /// The match on the test bench or the game table.
    Match { place: MatchPlace },
    /// A replay saved on the test bench.
    Replay { file: String },
}

/// Set up a recorded match for watching. The running matches stay as they are.
#[tauri::command]
pub fn open_theater(state: State<'_, AppState>, source: TheaterSource) -> Cmd<TheaterInfo> {
    let reg = registry(&state)?;
    let record = match source {
        TheaterSource::Match { place } => with_match(&state, place, |b, _| {
            let s = b.game().state();
            if !s.developer_mode && s.status == Status::Playing {
                return Err(CoreError::Validation(
                    "a match with hidden hands can be watched once it is over".into(),
                ));
            }
            Ok(b.game().record().clone())
        })?,
        TheaterSource::Replay { file } => state.with_project(|p| Bench::replay_record(p, &file))?,
    };
    let theater = state.with_project(|p| Theater::open(p, &reg, record, None))?;
    let info = theater.info().clone();
    *state.theater.lock().unwrap_or_else(|p| p.into_inner()) = Some(theater);
    Ok(info)
}

/// The board of the match being watched after `step` moves.
#[tauri::command]
pub fn theater_view(state: State<'_, AppState>, step: usize, viewer: Viewer) -> Cmd<BenchView> {
    let mut guard = state.theater.lock().unwrap_or_else(|p| p.into_inner());
    guard
        .as_mut()
        .ok_or_else(|| CoreError::NotFound("no replay is open".into()))?
        .view(step, viewer)
}

#[tauri::command]
pub fn close_theater(state: State<'_, AppState>) {
    *state.theater.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

/// The small working games a new project can begin from.
#[tauri::command]
pub fn starter_kits() -> Cmd<Vec<KitInfo>> {
    kits::list()
}

#[tauri::command]
pub fn create_project_from_kit(
    state: State<'_, AppState>,
    name: String,
    description: String,
    kit: String,
    whole: Option<bool>,
) -> Cmd<ProjectView> {
    let Some(info) = kits::list()?.into_iter().find(|k| k.id == kit) else {
        return Err(CoreError::NotFound(format!("starter kit \"{kit}\"")));
    };
    let dir = state.config().projects_directory.clone();
    *state.project() = None;
    let mut p = Project::create(&dir, &name, &description)?;
    if let Err(e) = kits::add(&p, &kit) {
        // The project itself is fine; it opens empty and says why.
        tracing::warn!(error = %e, "could not add the starter kit");
        p.open_report
            .warnings
            .push(format!("the starter kit could not be added: {e}"));
    }
    crate::commands::dress(&mut p, info.whole_game && whole.unwrap_or(false));
    crate::commands::not_offered(&p);
    install_project(&state, p)
}
