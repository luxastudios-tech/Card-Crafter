//! Commands for what a player collects and achieves: crafting and
//! statistics. Kept apart from the library and table commands.

use crate::state::PlayerState;
use cardforge_core::crafting::{CraftAction, CraftOutcome};
use cardforge_core::stats::PlayerStats;
use cardforge_core::CoreError;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

/// Break cards down, or make one (games with crafting).
#[tauri::command]
pub fn craft(state: State<'_, PlayerState>, action: CraftAction) -> Cmd<CraftOutcome> {
    state.with_game(|game, p| state.library.craft(game, p, &action))
}

#[tauri::command]
pub fn player_stats(state: State<'_, PlayerState>) -> Cmd<PlayerStats> {
    state.with_game(|game, p| state.library.stats(game, p))
}

#[tauri::command]
pub fn clear_player_stats(state: State<'_, PlayerState>) -> Cmd<()> {
    state.with_game(|game, _| state.library.clear_stats(game))
}
