//! Commands for what a player collects and achieves: crafting and
//! statistics. Kept apart from the library and table commands.

use crate::commands::start_table;
use crate::state::PlayerState;
use cardforge_core::campaign::{CampaignView, ShopView, Step, Stepped};
use cardforge_core::codes::{Redeemed, Unlocked};
use cardforge_core::crafting::{CraftAction, CraftOutcome};
use cardforge_core::decks::DeckEntry;
use cardforge_core::engine::bench::BenchView;
use cardforge_core::player::PlayerDeck;
use cardforge_core::progress::{News, ProgressView};
use cardforge_core::run::{RunStep, RunsView};
use cardforge_core::setup::goals::DeckStyle;
use cardforge_core::stats::PlayerStats;
use cardforge_core::tournament::TournamentsView;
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

#[tauri::command]
pub fn tournaments(state: State<'_, PlayerState>) -> Cmd<TournamentsView> {
    state.with_game(|game, p| state.library.tournaments(game, p))
}

/// Enter a tournament and pay its fee.
#[tauri::command]
pub fn tournament_start(state: State<'_, PlayerState>, id: String) -> Cmd<TournamentsView> {
    state.with_game(|game, p| state.library.tournament_start(game, p, &id))
}

#[tauri::command]
pub fn tournament_pick(state: State<'_, PlayerState>, card_id: String) -> Cmd<TournamentsView> {
    state.with_game(|game, p| state.library.tournament_pick(game, p, &card_id))
}

#[tauri::command]
pub fn tournament_save_deck(
    state: State<'_, PlayerState>,
    cards: Vec<DeckEntry>,
    leader_id: Option<String>,
    auto: bool,
) -> Cmd<TournamentsView> {
    state.with_game(|game, p| {
        state
            .library
            .tournament_save_deck(game, p, cards, leader_id, auto)
    })
}

#[tauri::command]
pub fn tournament_leave(state: State<'_, PlayerState>) -> Cmd<TournamentsView> {
    state.with_game(|game, p| state.library.tournament_leave(game, p))
}

/// Play the next game of the tournament at the table.
#[tauri::command]
pub fn start_tournament_match(
    state: State<'_, PlayerState>,
    deck_id: Option<String>,
    secondary_id: Option<String>,
    player_name: String,
) -> Cmd<BenchView> {
    let setup = state.with_game(|game, p| {
        state.library.tournament_match_setup(
            game,
            p,
            deck_id.as_deref(),
            secondary_id.as_deref(),
            &player_name,
        )
    })?;
    start_table(&state, setup)
}

#[tauri::command]
pub fn campaigns(state: State<'_, PlayerState>) -> Cmd<Vec<CampaignView>> {
    state.with_game(|game, p| state.library.campaigns(game, p))
}

/// Do something at a campaign's stop, or change the campaign's deck.
#[tauri::command]
pub fn campaign_step(state: State<'_, PlayerState>, id: String, step: Step) -> Cmd<Stepped> {
    state.with_game(|game, p| state.library.campaign_step(game, p, &id, &step))
}

/// Open packs the player was given, inside a campaign.
#[tauri::command]
pub fn campaign_open(
    state: State<'_, PlayerState>,
    id: String,
    pack: String,
    count: u32,
) -> Cmd<cardforge_core::campaign::Opened> {
    state.with_game(|game, p| state.library.campaign_open(game, p, &id, &pack, count))
}

/// Play a campaign's battle at the table.
#[tauri::command]
pub fn start_campaign_match(
    state: State<'_, PlayerState>,
    id: String,
    stop: String,
    deck_id: Option<String>,
    secondary_id: Option<String>,
    player_name: String,
) -> Cmd<BenchView> {
    let setup = state.with_game(|game, p| {
        state.library.campaign_fight(
            game,
            p,
            &id,
            &stop,
            deck_id.as_deref(),
            secondary_id.as_deref(),
            &player_name,
        )
    })?;
    start_table(&state, setup)
}

/// Take today's login gift.
#[tauri::command]
pub fn take_gift(state: State<'_, PlayerState>) -> Cmd<ProgressView> {
    state.with_game(|game, p| state.library.take_gift(game, p))
}

/// Use a code the player typed in. Not every kind of code can be answered at
/// once, so this never holds the open game while it waits.
#[tauri::command]
pub async fn redeem_code(state: State<'_, PlayerState>, code: String) -> Cmd<Redeemed> {
    if cardforge_core::codes::is_purchase_code(&code) {
        return crate::purchases::redeem(&state, &code).await;
    }
    state.with_game(|game, p| state.library.redeem_code(game, p, &code))
}

#[tauri::command]
pub fn open_unlock_pack(state: State<'_, PlayerState>, pack_id: String) -> Cmd<Unlocked> {
    state.with_game(|game, p| state.library.open_unlock_pack(game, p, &pack_id))
}

/// A shop outside campaigns; `item`: buy it, for `deal` at today's deal's price.
#[tauri::command]
pub fn single_shop(
    state: State<'_, PlayerState>,
    shop: String,
    item: Option<String>,
    deal: Option<bool>,
) -> Cmd<ShopView> {
    state.with_game(|game, p| {
        (state.library).single_shop(game, p, &shop, item.as_deref(), deal.unwrap_or(false))
    })
}

#[tauri::command]
pub fn runs(state: State<'_, PlayerState>) -> Cmd<RunsView> {
    state.with_game(|game, p| state.library.runs(game, p))
}

/// Start run `id`, or do something on the one being played.
#[tauri::command]
pub fn run_step(state: State<'_, PlayerState>, id: String, step: RunStep) -> Cmd<RunsView> {
    state.with_game(|game, p| state.library.run_step(game, p, &id, &step))
}

/// Play the run's next fight at the table.
#[tauri::command]
pub fn start_run_match(state: State<'_, PlayerState>, player_name: String) -> Cmd<BenchView> {
    let setup = state.with_game(|game, p| state.library.run_fight(game, p, &player_name))?;
    start_table(&state, setup)
}
