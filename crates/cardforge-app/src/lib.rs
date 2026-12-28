//! CardForge desktop shell. Owns the window, logging and the bridge between
//! the React UI and `cardforge-core`. No game or data logic lives here.

mod commands;
mod commands_rules;
mod commands_studio;
mod look_commands;
mod match_commands;
mod plugin_commands;
mod preview;
mod progress;
mod protocol;
mod ready_commands;
mod state;
mod windows;

use state::AppState;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let state = AppState::initialize(app.handle())?;
            let window_state = state.config().ui.window.clone();
            app.manage(state);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_size(tauri::LogicalSize::new(
                    window_state.width as f64,
                    window_state.height as f64,
                ));
                if window_state.maximized {
                    let _ = w.maximize();
                }
                let _ = w.center();
                let _ = w.show();
            }
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "CardForge started");
            Ok(())
        })
        .register_uri_scheme_protocol("cfasset", protocol::handle)
        .on_window_event(|window, event| {
            // The main window owns the project; an extra window just closes.
            if window.label() != windows::MAIN {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                windows::close_side(window.app_handle());
                if let Some(state) = window.try_state::<AppState>() {
                    state.remember_window(window);
                    state.shutdown();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            look_commands::set_asset_credit,
            look_commands::list_frames,
            look_commands::template_families,
            look_commands::variation_base,
            look_commands::create_variation,
            look_commands::follow_template,
            look_commands::variation_updates,
            look_commands::update_variations,
            look_commands::save_frame,
            look_commands::use_frame,
            look_commands::rename_frame,
            look_commands::remove_frame,
            look_commands::write_export,
            look_commands::printed_slips,
            look_commands::mark_slips_printed,
            look_commands::find_artwork,
            look_commands::preview_artwork,
            look_commands::apply_artwork,
            look_commands::save_edited_asset,
            look_commands::set_card_images,
            commands::get_config,
            commands::update_settings,
            commands::list_projects,
            commands::create_project,
            ready_commands::create_demo_game,
            ready_commands::first_launch_game,
            ready_commands::ready_status,
            ready_commands::ready_add,
            ready_commands::ready_dismiss,
            ready_commands::ready_fill,
            commands::create_project_from_addon,
            commands::inspect_addon,
            commands::plan_addon_install,
            commands::preview_addon_install,
            commands::install_addon,
            commands::installed_addons,
            commands::addon_library,
            commands::plan_addon_update,
            commands::preview_addon_update,
            commands::update_addon,
            commands::addon_removal_preview,
            commands::remove_addon,
            commands::addon_export_defaults,
            commands::plan_addon_export,
            commands::export_addon,
            commands::publish_defaults,
            commands::check_publish,
            commands::create_publisher_key,
            commands::rename_publisher,
            commands::backup_publisher_key,
            commands::restore_publisher_key,
            commands::publish_game,
            preview::preview_as_player,
            commands::inspect_game_file,
            commands::standalone_info,
            commands::standalone_zip_name,
            commands::export_standalone,
            commands::open_project,
            commands::close_project,
            commands::current_project,
            commands::update_project,
            commands::duplicate_project,
            commands::validate_project,
            commands::remove_recent,
            commands::list_assets,
            commands::import_assets,
            commands::remove_asset,
            commands::scan_assets,
            commands::adopt_asset,
            commands::list_backups,
            commands::create_backup,
            commands::restore_backup,
            commands::export_project,
            commands::import_project,
            commands::discover_effects,
            commands::effect_library,
            commands::start_test_match,
            commands::test_match_view,
            commands::test_match_command,
            commands::test_match_ai_step,
            commands::restart_test_match,
            commands::end_test_match,
            commands::test_match_undo,
            commands::test_match_redo,
            commands::test_match_view_at,
            commands::save_test_replay,
            commands::list_test_replays,
            commands::delete_test_replay,
            commands::open_test_replay,
            match_commands::coach_match,
            match_commands::match_recap,
            match_commands::add_match_note,
            match_commands::edit_match_note,
            match_commands::save_match_as_scenario,
            match_commands::save_card_test,
            match_commands::run_card_tests,
            match_commands::accept_card_test,
            match_commands::rename_card_test,
            match_commands::delete_card_test,
            match_commands::open_card_test,
            match_commands::tester_reports,
            match_commands::add_tester_report,
            match_commands::set_tester_report_done,
            match_commands::delete_tester_report,
            match_commands::open_tester_report,
            match_commands::open_theater,
            match_commands::theater_view,
            match_commands::close_theater,
            match_commands::other_project_opponents,
            match_commands::copy_opponents,
            match_commands::puzzle_statuses,
            match_commands::check_puzzle,
            match_commands::start_puzzle,
            match_commands::keep_puzzle_solution,
            match_commands::open_puzzle_solution,
            match_commands::starter_kits,
            match_commands::create_project_from_kit,
            match_commands::start_tutorial,
            match_commands::tutorial_next,
            match_commands::check_tutorial,
            match_commands::record_tutorial,
            match_commands::keep_tutorial_moves,
            commands::start_table_match,
            commands::table_match_view,
            commands::table_match_command,
            commands::table_ai_step,
            commands::restart_table_match,
            commands::end_table_match,
            commands::saved_table_match,
            commands::resume_table_match,
            commands::discard_saved_table_match,
            commands::add_demo_decks,
            commands::custom_effect_report,
            commands::accept_effect_versions,
            commands::copy_effect_into_project,
            commands::get_setup,
            commands::preview_ai_opponent,
            commands::quick_check_ai_opponent,
            commands::save_setup_item,
            commands::setup_item_usages,
            commands::delete_setup_item,
            commands::reorder_setup_items,
            commands::save_rules,
            commands::add_demo_content,
            commands::remove_demo_content,
            commands::promote_demo_content,
            commands::demo_update_check,
            commands::plan_demo_update,
            commands::preview_demo_update,
            commands::update_demo_content,
            commands::export_ruleset,
            commands::preview_ruleset,
            commands::import_ruleset,
            commands::list_decks,
            commands::get_deck,
            commands::save_deck,
            commands::save_deck_pair,
            commands::rename_deck,
            commands::duplicate_deck,
            commands::delete_deck,
            commands::check_deck_cards,
            commands::check_deck,
            commands::test_pack_status,
            commands::test_open_packs,
            progress::test_craft,
            progress::sample_progress,
            progress::changes_since_publish,
            progress::test_campaign,
            progress::test_campaign_battle,
            progress::test_campaign_open,
            commands::test_campaign_fought,
            progress::test_run,
            progress::test_run_fight,
            commands::test_run_fought,
            commands::test_run_win,
            commands::test_limited_start,
            commands::test_limited_view,
            commands::test_limited_pick,
            commands::test_limited_save_deck,
            commands::start_limited_test_match,
            commands::export_deck,
            commands::import_deck,
            commands::list_cards,
            commands::query_cards,
            commands::get_card,
            commands::save_card,
            commands::duplicate_cards,
            commands::bulk_edit_cards,
            commands::trash_cards,
            commands::card_trash_impact,
            commands::remove_cards_from_decks,
            commands::restore_cards,
            commands::delete_cards_forever,
            commands::empty_card_trash,
            commands::export_cards,
            commands::generator_default_recipe,
            commands::generator_preview,
            commands::generator_reroll,
            commands::generator_create,
            commands::generator_batches,
            commands::generator_undo_batch,
            commands::generator_card_notes,
            commands::generator_clear_needs_ability,
            commands::generator_recipes,
            commands::generator_save_recipe,
            commands::generator_delete_recipe,
            commands::generator_export_recipe,
            commands::generator_import_recipe,
            commands::import_cards,
            commands::publish_template,
            commands::template_versions,
            commands::get_template_version,
            commands::template_update_preview,
            commands::apply_template_version,
            commands::restore_template_version,
            commands::asset_data_url,
            commands::write_png,
            commands_studio::undo_state,
            commands_studio::undo_change,
            commands_studio::card_notes,
            commands_studio::save_card_notes,
            commands_studio::studio_document,
            commands_studio::save_studio_document,
            commands_studio::card_where_used,
            commands_studio::find_replace_cards,
            commands_studio::read_card_sheet,
            commands_studio::import_card_sheet,
            commands_studio::deck_versions,
            commands_studio::note_deck_version,
            commands_studio::restore_deck_version,
            commands_studio::card_history,
            commands_studio::card_board,
            commands_studio::finish_deck,
            commands_studio::project_health,
            commands_studio::card_grid,
            commands_studio::save_card_grid,
            commands_studio::checkpoints,
            commands_studio::create_checkpoint,
            commands_studio::rename_checkpoint,
            commands_studio::delete_checkpoint,
            commands_studio::compare_checkpoint,
            commands_studio::restore_checkpoint_cards,
            commands_studio::save_card_board,
            commands_studio::set_card_status,
            commands_studio::note_card_state,
            commands_studio::restore_card_state,
            windows::open_window,
            windows::close_side_windows,
            commands::reveal,
            commands::log_frontend_error,
            commands_rules::save_shared_ability,
            commands_rules::delete_shared_ability,
            commands_rules::shared_ability_uses,
            commands_rules::auto_text_cards,
            commands_rules::save_auto_texts,
            commands_rules::check_abilities,
            commands_rules::try_ability,
            commands_rules::effect_starters,
            commands_rules::open_effect,
            commands_rules::read_earlier_effect,
            commands_rules::check_effect,
            commands_rules::save_effect,
            commands_rules::try_effect,
            plugin_commands::list_plugins,
            plugin_commands::sign_plugin,
            plugin_commands::inspect_plugin,
            plugin_commands::install_plugin,
            plugin_commands::switch_plugin,
            plugin_commands::plugin_go_back,
            plugin_commands::remove_plugin,
            plugin_commands::plugin_download,
            plugin_commands::remove_plugin_download,
            plugin_commands::cancel_plugin_job,
            plugin_commands::card_text_reader,
            plugin_commands::read_card_text,
        ])
        .build(tauri::generate_context!())
        .map(|app| {
            app.run(|_, event| {
                if matches!(event, tauri::RunEvent::Exit) {
                    preview::close();
                }
            });
        })
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "CardForge failed to start");
            eprintln!("CardForge failed to start: {e}");
            std::process::exit(1);
        });
}
