//! Commands for the creator's own tools: card notes, saved searches, where a
//! card is used, find and replace, and deck versions.

use crate::state::AppState;
use cardforge_core::db::undo::{UndoReport, UndoState};
use cardforge_core::decks::finish::{self, FinishPlan, FinishRequest};
use cardforge_core::decks::{versions, Deck};
use cardforge_core::setup::card_io::CardImportReport;
use cardforge_core::setup::cards::CardQuery;
use cardforge_core::setup::checkpoints::{self, Checkpoint, Comparison, Restored};
use cardforge_core::setup::grid::{self, Grid, GridReport, RowEdit};
use cardforge_core::setup::history::{self, CardState};
use cardforge_core::setup::model::Card;
use cardforge_core::setup::sheet::{self, ExistingCard, SheetImport, SheetPreview};
use cardforge_core::setup::studio::{
    self, BoardColumn, CardNotes, ChangeRef, FindReplace, FindReplaceReport, UsePlace,
};
use cardforge_core::CoreError;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

#[tauri::command]
pub fn card_notes(state: State<'_, AppState>) -> Cmd<HashMap<String, CardNotes>> {
    state.with_project(|p| studio::notes(p.db()))
}

#[tauri::command]
pub fn save_card_notes(state: State<'_, AppState>, id: String, notes: CardNotes) -> Cmd<CardNotes> {
    state.change("Edit notes", "cards", |p| studio::save_notes(p, &id, notes))
}

#[tauri::command]
pub fn studio_document(state: State<'_, AppState>, key: String) -> Cmd<Option<Value>> {
    state.with_project(|p| studio::document(p.db(), &key))
}

#[tauri::command]
pub fn save_studio_document(state: State<'_, AppState>, key: String, data: Value) -> Cmd<()> {
    state.with_project(|p| studio::save_document(p, &key, &data))
}

#[tauri::command]
pub fn card_where_used(state: State<'_, AppState>, id: String) -> Cmd<Vec<UsePlace>> {
    state.with_project(|p| studio::where_used(p, &id))
}

#[tauri::command]
pub fn find_replace_cards(
    state: State<'_, AppState>,
    query: FindReplace,
    only: Option<Vec<ChangeRef>>,
    commit: bool,
) -> Cmd<FindReplaceReport> {
    state.change("Find and replace", "cards", |p| {
        studio::find_replace(p, &query, only.as_deref(), commit)
    })
}

#[tauri::command]
pub fn deck_versions(
    state: State<'_, AppState>,
    deck_id: String,
) -> Cmd<Vec<versions::DeckVersion>> {
    state.with_project(|p| versions::list(p.db(), &deck_id))
}

#[tauri::command]
pub fn note_deck_version(
    state: State<'_, AppState>,
    deck_id: String,
    version: Option<i64>,
    note: String,
) -> Cmd<()> {
    state.change("Name a deck version", "", |p| {
        versions::set_note(p, &deck_id, version, &note)
    })
}

#[tauri::command]
pub fn restore_deck_version(
    state: State<'_, AppState>,
    deck_id: String,
    version: i64,
) -> Cmd<Deck> {
    state.change("Restore deck version", "decks", |p| {
        versions::restore(p, &deck_id, version)
    })
}

#[tauri::command]
pub fn read_card_sheet(
    file: PathBuf,
    sheet: usize,
    header_row: Option<usize>,
) -> Cmd<SheetPreview> {
    sheet::read_sheet(&file, sheet, header_row)
}

#[tauri::command]
pub fn import_card_sheet(
    state: State<'_, AppState>,
    file: PathBuf,
    options: SheetImport,
    confirmed: bool,
) -> Cmd<CardImportReport> {
    if options.commit && options.existing == ExistingCard::Update && !confirmed {
        return Err(CoreError::Cancelled(
            "changing existing cards needs confirmation".into(),
        ));
    }
    state.change("Import cards", "cards", |p| {
        sheet::import_sheet(p, &file, &options)
    })
}

#[tauri::command]
pub fn card_history(state: State<'_, AppState>, id: String) -> Cmd<Vec<CardState>> {
    state.with_project(|p| history::list(p.db(), &id))
}

#[tauri::command]
pub fn note_card_state(
    state: State<'_, AppState>,
    id: String,
    entry: i64,
    note: String,
) -> Cmd<()> {
    state.with_project(|p| history::set_note(p, &id, entry, &note))
}

#[tauri::command]
pub fn restore_card_state(state: State<'_, AppState>, id: String, entry: i64) -> Cmd<Card> {
    state.change("Restore earlier card", "cards", |p| {
        history::restore(p, &id, entry)
    })
}

#[tauri::command]
pub fn card_board(state: State<'_, AppState>) -> Cmd<Vec<BoardColumn>> {
    state.with_project(|p| studio::board(p.db()))
}

#[tauri::command]
pub fn save_card_board(
    state: State<'_, AppState>,
    columns: Vec<BoardColumn>,
) -> Cmd<Vec<BoardColumn>> {
    state.with_project(|p| studio::save_board(p, &columns))
}

#[tauri::command]
pub fn set_card_status(
    state: State<'_, AppState>,
    ids: Vec<String>,
    status: Option<String>,
) -> Cmd<()> {
    state.change("Set status", "cards", |p| {
        studio::set_status(p, &ids, status.as_deref())
    })
}

/// Suggest cards that fill a deck's gaps up to a legal size.
#[tauri::command]
pub fn finish_deck(state: State<'_, AppState>, request: FinishRequest) -> Cmd<FinishPlan> {
    state.with_project(|p| finish::for_project(p, &request))
}

/// What needs attention in the open project.
#[tauri::command]
pub fn project_health(state: State<'_, AppState>) -> Cmd<cardforge_core::setup::health::Health> {
    state.with_project(|p| cardforge_core::setup::health::check(p))
}

#[tauri::command]
pub fn checkpoints(state: State<'_, AppState>) -> Cmd<Vec<Checkpoint>> {
    state.with_project(|p| checkpoints::list(p.db()))
}

#[tauri::command]
pub fn create_checkpoint(state: State<'_, AppState>, name: String) -> Cmd<Checkpoint> {
    state.with_project(|p| checkpoints::create(p, &name))
}

#[tauri::command]
pub fn rename_checkpoint(state: State<'_, AppState>, id: i64, name: String) -> Cmd<()> {
    state.with_project(|p| checkpoints::rename(p, id, &name))
}

#[tauri::command]
pub fn delete_checkpoint(state: State<'_, AppState>, id: i64, confirmed: bool) -> Cmd<()> {
    state.with_project(|p| checkpoints::delete(p, id, confirmed))
}

/// What happened to the cards since a checkpoint.
#[tauri::command]
pub fn compare_checkpoint(state: State<'_, AppState>, id: i64) -> Cmd<Comparison> {
    state.with_project(|p| checkpoints::compare(p, id))
}

#[tauri::command]
pub fn restore_checkpoint_cards(
    state: State<'_, AppState>,
    id: i64,
    cards: Vec<String>,
) -> Cmd<Restored> {
    state.change("Restore from checkpoint", "cards", |p| {
        checkpoints::restore(p, id, &cards)
    })
}

/// The cards of one type matching a search, as a table of text.
#[tauri::command]
pub fn card_grid(state: State<'_, AppState>, type_id: String, query: CardQuery) -> Cmd<Grid> {
    state.with_project(|p| grid::load(p, &type_id, &query))
}

/// Check changed cells, or save the cards without a problem.
#[tauri::command]
pub fn save_card_grid(
    state: State<'_, AppState>,
    edits: Vec<RowEdit>,
    commit: bool,
) -> Cmd<GridReport> {
    state.change("Save table changes", "cards", |p| {
        grid::apply(p, &edits, commit)
    })
}

/// What can be undone and redone in the open project.
#[tauri::command]
pub fn undo_state(state: State<'_, AppState>) -> Cmd<UndoState> {
    state.with_project(|p| p.db().undo_state())
}

#[tauri::command]
pub fn undo_change(state: State<'_, AppState>, redo: bool) -> Cmd<UndoReport> {
    state.with_project(|p| p.db().undo(redo))
}
