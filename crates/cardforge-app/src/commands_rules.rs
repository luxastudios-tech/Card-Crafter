//! Tauri commands for shared abilities and the other rules tools.

use crate::state::AppState;
use cardforge_core::setup::linked::{self, SharedChange, SharedUse};
use cardforge_core::setup::model::Ability;
use cardforge_core::CoreError;
use std::collections::HashMap;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

/// Create a shared ability, or change it on every card that uses it.
#[tauri::command]
pub fn save_shared_ability(state: State<'_, AppState>, ability: Ability) -> Cmd<SharedChange> {
    state.with_project(|p| linked::save(p, &ability))
}

/// Stop sharing an ability; its users keep their own copies.
#[tauri::command]
pub fn delete_shared_ability(state: State<'_, AppState>, id: String) -> Cmd<SharedChange> {
    state.with_project(|p| linked::delete(p, &id))
}

#[tauri::command]
pub fn shared_ability_uses(state: State<'_, AppState>) -> Cmd<HashMap<String, Vec<SharedUse>>> {
    state.with_project(|p| linked::uses(p))
}
