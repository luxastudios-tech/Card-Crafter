//! Commands for card looks, artwork and printing: asset credits, the frame
//! library, and the files the UI draws (print sheets, PDFs, web pages).

use crate::state::AppState;
use cardforge_core::assets::{self, Asset, AssetCredit};
use cardforge_core::exports;
use cardforge_core::frames::{self, FrameField, FrameLibrary};
use cardforge_core::setup::artwork::{self, ArtFolder, ArtPick, ArtReport, ImageChange};
use cardforge_core::setup::families::{self, FamilyLink, VariationUpdate};
use cardforge_core::setup::model::{SetupItem, TemplateVersion};
use cardforge_core::CoreError;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

#[tauri::command]
pub fn set_asset_credit(
    state: State<'_, AppState>,
    ids: Vec<String>,
    credit: AssetCredit,
) -> Cmd<usize> {
    state.with_project(|p| assets::set_credit(p, &ids, &credit))
}

#[tauri::command]
pub fn list_frames(state: State<'_, AppState>) -> Cmd<FrameLibrary> {
    let dir = state.config().frames_directory.clone();
    frames::list(&dir)
}

#[tauri::command]
pub fn save_frame(
    state: State<'_, AppState>,
    name: String,
    data: serde_json::Value,
    fields: Vec<FrameField>,
) -> Cmd<String> {
    let dir = state.config().frames_directory.clone();
    state.with_project(|p| frames::save(&dir, p, &name, data, fields))
}

/// The frame's layout, with its pictures and fonts imported into the project.
#[tauri::command]
pub fn use_frame(state: State<'_, AppState>, file: String) -> Cmd<serde_json::Value> {
    let dir = state.config().frames_directory.clone();
    state.with_project(|p| frames::bring_in(&dir, p, &file))
}

#[tauri::command]
pub fn rename_frame(state: State<'_, AppState>, file: String, name: String) -> Cmd<()> {
    let dir = state.config().frames_directory.clone();
    frames::rename(&dir, &file, &name)
}

#[tauri::command]
pub fn remove_frame(state: State<'_, AppState>, file: String) -> Cmd<PathBuf> {
    let dir = state.config().frames_directory.clone();
    frames::remove(&dir, &file)
}

#[tauri::command]
pub fn write_export(dest_file: PathBuf, data: String, overwrite: bool) -> Cmd<PathBuf> {
    exports::write_file(&dest_file, &data, overwrite)?;
    Ok(dest_file)
}

#[tauri::command]
pub fn printed_slips(state: State<'_, AppState>) -> Cmd<BTreeMap<String, String>> {
    state.with_project(|p| exports::printed_slips(p))
}

#[tauri::command]
pub fn mark_slips_printed(state: State<'_, AppState>, slips: BTreeMap<String, String>) -> Cmd<()> {
    state.with_project(|p| exports::mark_printed(p, slips))
}

// Reading and writing many or large pictures takes a while, so these run
// beside the window instead of holding it up (`async`).

/// The pictures in the picked files and folders.
#[tauri::command(async)]
pub fn find_artwork(paths: Vec<PathBuf>) -> Cmd<ArtFolder> {
    artwork::find_pictures(&paths)
}

#[tauri::command(async)]
pub fn preview_artwork(path: PathBuf) -> Cmd<String> {
    artwork::preview(&path)
}

#[tauri::command(async)]
pub fn apply_artwork(state: State<'_, AppState>, picks: Vec<ArtPick>) -> Cmd<ArtReport> {
    state.change("Import artwork", "cards", |p| artwork::apply(p, &picks))
}

/// Save a picture edited in the app as a new asset; the original stays.
#[tauri::command(async)]
pub fn save_edited_asset(
    state: State<'_, AppState>,
    from: String,
    file_name: String,
    data: String,
    edits: serde_json::Value,
) -> Cmd<Asset> {
    state.with_project(|p| assets::save_edited(p, &from, &file_name, &data, edits))
}

/// Set or clear card pictures already in the project (undoes an import).
#[tauri::command]
pub fn set_card_images(state: State<'_, AppState>, changes: Vec<ImageChange>) -> Cmd<ArtReport> {
    state.change("Change artwork", "cards", |p| {
        artwork::set_images(p, &changes)
    })
}

// Template families.

#[tauri::command]
pub fn template_families(state: State<'_, AppState>) -> Cmd<Vec<FamilyLink>> {
    state.with_project(|p| families::list(p.db()))
}

/// The base's version a variation last took, or nothing for other templates.
#[tauri::command]
pub fn variation_base(state: State<'_, AppState>, id: String) -> Cmd<Option<TemplateVersion>> {
    state.with_project(|p| families::base_of(p.db(), &id))
}

#[tauri::command]
pub fn create_variation(
    state: State<'_, AppState>,
    base_id: String,
    like: Option<String>,
    name: String,
    data: serde_json::Value,
) -> Cmd<SetupItem> {
    state.change("Create template variation", "templates", |p| {
        families::create(p, &base_id, like.as_deref(), &name, data)
    })
}

#[tauri::command]
pub fn follow_template(state: State<'_, AppState>, id: String, base_id: Option<String>) -> Cmd<()> {
    state.change("Change what a template follows", "templates", |p| {
        families::follow(p, &id, base_id.as_deref())
    })
}

#[tauri::command]
pub fn variation_updates(state: State<'_, AppState>, id: String) -> Cmd<Vec<VariationUpdate>> {
    state.with_project(|p| families::preview(p.db(), &id))
}

#[tauri::command]
pub fn update_variations(
    state: State<'_, AppState>,
    id: String,
    ids: Option<Vec<String>>,
) -> Cmd<Vec<String>> {
    state.change("Update template variations", "templates", |p| {
        families::update(p, &id, ids.as_deref())
    })
}
