//! Commands for card looks, artwork and printing: asset credits, the frame
//! library, and the files the UI draws (print sheets, PDFs, web pages).

use crate::state::AppState;
use cardforge_core::assets::{self, AssetCredit};
use cardforge_core::exports;
use cardforge_core::frames::{self, FrameField, FrameLibrary};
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
