//! Commands for testing what players of the published game collect and
//! earn, on pretend collections: nothing here changes the project.

use crate::commands::start_campaign_table;
use crate::state::AppState;
use cardforge_core::campaign::{self, Journey, Step, Tested};
use cardforge_core::crafting::{CraftAction, CraftOutcome};
use cardforge_core::engine::bench::BenchView;
use cardforge_core::packs::{self, TestCollection};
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
