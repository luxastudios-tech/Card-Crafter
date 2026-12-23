//! Commands for what a player collects and achieves: crafting and
//! statistics. Kept apart from the library and table commands.

use crate::state::PlayerState;
use cardforge_core::crafting::{CraftAction, CraftOutcome};
use cardforge_core::player::PlayerDeck;
use cardforge_core::progress::{News, ProgressView};
use cardforge_core::setup::goals::DeckStyle;
use cardforge_core::stats::PlayerStats;
use cardforge_core::whats_new::ChangesView;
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

/// Money, looks, achievements and quests.
#[tauri::command]
pub fn player_progress(state: State<'_, PlayerState>) -> Cmd<ProgressView> {
    state.with_game(|game, p| state.library.progress(game, p))
}

/// What the player was given since the last call.
#[tauri::command]
pub fn take_progress_news(state: State<'_, PlayerState>) -> Cmd<Vec<News>> {
    state.with_game(|game, _| state.library.take_news(game))
}

#[tauri::command]
pub fn buy_look(state: State<'_, PlayerState>, look_id: String) -> Cmd<ProgressView> {
    state.with_game(|game, p| state.library.buy_look(game, p, &look_id))
}

/// Choose a deck's box, sleeves, card back and playmat.
#[tauri::command]
pub fn set_deck_style(
    state: State<'_, PlayerState>,
    id: String,
    style: DeckStyle,
) -> Cmd<PlayerDeck> {
    state.with_game(|game, p| state.library.set_deck_style(game, p, &id, &style))
}

/// What the latest versions of the game added and changed.
#[tauri::command]
pub fn game_changes(state: State<'_, PlayerState>) -> Cmd<ChangesView> {
    state.with_game(|game, p| state.library.changes(game, p))
}

#[tauri::command]
pub fn game_changes_seen(state: State<'_, PlayerState>) -> Cmd<()> {
    state.with_game(|game, _| state.library.changes_seen(game))
}
