//! Commands for testing what players of the published game collect and
//! earn, on pretend collections: nothing here changes the project.

use crate::state::AppState;
use cardforge_core::crafting::{CraftAction, CraftOutcome};
use cardforge_core::packs::{self, TestCollection};
use cardforge_core::setup::refs;
use cardforge_core::CoreError;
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
