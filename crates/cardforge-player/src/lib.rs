//! CardForge Player: a small program that installs and plays published
//! `.cfgame` games. It shares the core engine and the card and table
//! renderers with CardForge, and has no editors.

mod commands;
mod online;
mod preview;
mod progress;
mod protocol;
mod purchases;
mod state;
mod updates;

use state::PlayerState;
use tauri::Manager;

pub fn run() {
    preview::begin();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let state = PlayerState::initialize(app.handle())?;
            app.manage(state);
            app.manage(online::Online::default());
            app.manage(updates::Looked::default());
            tracing::info!(
                version = env!("CARGO_PKG_VERSION"),
                "CardForge Player started"
            );
            Ok(())
        })
        .register_uri_scheme_protocol("cfasset", protocol::handle)
        .invoke_handler(tauri::generate_handler![
            commands::player_info,
            commands::log_frontend_error,
            commands::terms_of_use,
            commands::agree_to_terms,
            commands::library_games,
            commands::check_game_file,
            commands::install_game_file,
            commands::remove_game,
            commands::game_cover,
            commands::open_game,
            commands::current_game,
            commands::close_game,
            commands::get_setup,
            commands::open_popup_link,
            commands::list_cards,
            commands::list_assets,
            commands::asset_data_url,
            commands::write_png,
            commands::export_deck,
            commands::import_deck,
            commands::list_decks,
            commands::rival_decks,
            commands::check_deck,
            commands::finish_deck,
            commands::save_deck,
            commands::save_deck_pair,
            commands::check_deck_cards,
            commands::delete_deck,
            commands::set_deck_prints,
            commands::pack_status,
            commands::buy_packs,
            commands::open_pack,
            commands::buy_deck,
            progress::craft,
            progress::player_stats,
            progress::clear_player_stats,
            progress::player_progress,
            progress::take_progress_news,
            progress::buy_look,
            progress::set_deck_style,
            progress::game_changes,
            progress::game_changes_seen,
            progress::tournaments,
            progress::tournament_start,
            progress::tournament_pick,
            progress::tournament_save_deck,
            progress::tournament_leave,
            progress::start_tournament_match,
            progress::campaigns,
            progress::campaign_step,
            progress::campaign_open,
            progress::start_campaign_match,
            progress::runs,
            progress::run_step,
            progress::start_run_match,
            progress::single_shop,
            progress::take_gift,
            progress::redeem_code,
            progress::open_unlock_pack,
            purchases::store_view,
            purchases::open_store_page,
            purchases::ask_about_purchases,
            preview::preview_set,
            commands::limited_event,
            commands::limited_start,
            commands::limited_pick,
            commands::limited_save_deck,
            commands::limited_end,
            commands::start_limited_match,
            commands::get_profile,
            commands::save_profile,
            commands::quit_player,
            commands::start_table_match,
            commands::saved_table_match,
            commands::resume_table_match,
            commands::discard_saved_table_match,
            commands::table_match_view,
            commands::table_match_command,
            commands::table_ai_step,
            commands::table_match_reward,
            commands::coach_match,
            commands::match_recap,
            commands::player_puzzles,
            commands::start_puzzle,
            commands::puzzle_solved,
            commands::player_tutorials,
            commands::tutorial_offered,
            commands::start_tutorial,
            commands::tutorial_next,
            commands::tutorial_done,
            commands::write_tester_report,
            commands::player_replays,
            commands::favorite_replay,
            commands::delete_replay,
            commands::share_replay,
            commands::open_theater,
            commands::theater_view,
            commands::close_theater,
            commands::restart_table_match,
            commands::end_table_match,
            updates::live_status,
            updates::live_allow,
            updates::live_check,
            updates::live_shop_opens,
            updates::live_news_read,
            updates::live_update,
            online::online_state,
            online::online_host,
            online::online_look_around,
            online::online_stop_looking,
            online::online_find,
            online::online_fetch,
            online::online_install,
            online::online_join,
            online::online_deck,
            online::online_command,
            online::online_leave,
            online::online_saved,
            online::online_resume,
            online::online_forget,
            online::online_relay,
            online::online_set_relay,
            online::online_claim,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting CardForge Player")
        .run(|app, event| {
            // The other players hear that the match is closed, instead of
            // waiting for this computer to come back.
            if let tauri::RunEvent::Exit = event {
                app.state::<PlayerState>().plugins.stop_all();
                tauri::async_runtime::block_on(app.state::<online::Online>().leave());
            }
        });
}
