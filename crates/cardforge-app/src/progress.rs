//! Commands for testing what players of the published game collect and
//! earn, on pretend collections: nothing here changes the project.

use crate::commands::start_campaign_table;
use crate::state::AppState;
use cardforge_core::campaign::{self, Journey, Step, Tested};
use cardforge_core::crafting::{CraftAction, CraftOutcome};
use cardforge_core::engine::bench::BenchView;
use cardforge_core::packs::{self, TestCollection};
use cardforge_core::run::{self, Current, RunStep, TestedRun};
use cardforge_core::setup::refs;
use cardforge_core::CoreError;
use serde::Serialize;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

/// Pack test: break cards down or make one.
#[tauri::command]
pub fn test_craft(
    state: State<'_, AppState>,
    collection: TestCollection,
    action: CraftAction,
) -> Cmd<CraftOutcome> {
    state.with_project(|p| {
        packs::test_craft(&refs::State::load(&p.db().conn())?, &collection, &action)
    })
}

/// What a new player sees of currencies, looks, achievements and quests.
#[tauri::command]
pub fn sample_progress(state: State<'_, AppState>) -> Cmd<cardforge_core::progress::ProgressView> {
    state.with_project(|p| {
        Ok(cardforge_core::progress::sample(&refs::State::load(
            &p.db().conn(),
        )?))
    })
}

/// How the cards differ from the version published last; nothing when that
/// is not known.
#[tauri::command]
pub fn changes_since_publish(
    state: State<'_, AppState>,
) -> Cmd<Option<cardforge_core::whats_new::CardChanges>> {
    state.with_project(|p| cardforge_core::publish::changes_since(p))
}

/// Try a campaign out: one step, or none to see where it stands.
#[tauri::command]
pub fn test_campaign(
    state: State<'_, AppState>,
    id: String,
    journey: Journey,
    step: Option<Step>,
) -> Cmd<Tested> {
    state.with_project(|p| campaign::test_step(p, &id, journey, step))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestBattle {
    journey: Journey,
    table: BenchView,
}

/// Open packs found while trying a campaign out.
#[tauri::command]
pub fn test_campaign_open(
    state: State<'_, AppState>,
    id: String,
    journey: Journey,
    pack: String,
    count: u32,
) -> Cmd<campaign::Opened> {
    state.with_project(|p| campaign::test_open(p, &id, journey, &pack, count))
}

/// Start a battle of a campaign being tried out at the game table.
#[tauri::command]
pub fn test_campaign_battle(
    state: State<'_, AppState>,
    id: String,
    journey: Journey,
    stop: String,
    deck_id: Option<String>,
) -> Cmd<TestBattle> {
    let (journey, setup) =
        state.with_project(|p| campaign::test_fight(p, &id, journey, &stop, deck_id.as_deref()))?;
    let table = start_campaign_table(&state, setup)?;
    Ok(TestBattle { journey, table })
}

/// Try a run out: one step, or none to see where it stands. `wins`: start
/// as if so many fights were won.
#[tauri::command]
pub fn test_run(
    state: State<'_, AppState>,
    id: String,
    run: Option<Current>,
    step: Option<RunStep>,
    wins: Option<u32>,
) -> Cmd<TestedRun> {
    state.with_project(|p| run::test_step(p, &id, run, step.as_ref(), wins.unwrap_or(0)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestRunFight {
    run: Current,
    table: BenchView,
}

/// Start the next fight of a run being tried out at the game table.
#[tauri::command]
pub fn test_run_fight(state: State<'_, AppState>, id: String, run: Current) -> Cmd<TestRunFight> {
    let (run, setup) = state.with_project(|p| run::test_fight(p, &id, run))?;
    let table = start_campaign_table(&state, setup)?;
    Ok(TestRunFight { run, table })
}
