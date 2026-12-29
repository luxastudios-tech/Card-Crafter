//! Commands of the Live updates screen: the creator's settings, the folder
//! to upload, and a test that downloads the update the way players do.

use crate::commands::{key_store, Cmd};
use crate::state::AppState;
use cardforge_core::updates::{self, LiveScreen, LiveSettings, MadeFolder};
use cardforge_core::CoreError;
use cardforge_web::WebError;
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// The screen, and the folder of the creator's site on this computer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    #[serde(flatten)]
    screen: LiveScreen,
    site_folder: Option<PathBuf>,
}

fn site_of(state: &AppState) -> Cmd<Option<PathBuf>> {
    let id = state.with_project(|p| Ok(p.id().to_string()))?;
    Ok(state.config().live_sites.get(&id).cloned())
}

fn screen(state: &AppState) -> Cmd<Screen> {
    Ok(Screen {
        screen: state.with_project(|p| updates::screen(p))?,
        site_folder: site_of(state)?,
    })
}

#[tauri::command]
pub async fn live_screen(state: State<'_, AppState>) -> Cmd<Screen> {
    screen(&state)
}

/// The folder of the creator's site on this computer, which gets the update
/// files from now on; none: they are uploaded by hand.
#[tauri::command]
pub async fn set_live_site(state: State<'_, AppState>, folder: Option<PathBuf>) -> Cmd<Screen> {
    let id = state.with_project(|p| Ok(p.id().to_string()))?;
    let folder = match folder {
        Some(f) => Some(state.with_project(|p| {
            let f = updates::site_folder(&f, &updates::settings(p)?.address);
            // What is ready to send goes there right away.
            if updates::screen(p)?.up_to_date {
                updates::copy_to_site(p, &f)?;
            }
            Ok(f)
        })?),
        None => None,
    };
    state.update_config(|c| {
        match folder {
            Some(f) => c.live_sites.insert(id, f),
            None => c.live_sites.remove(&id),
        };
    })?;
    screen(&state)
}

#[tauri::command]
pub async fn save_live_settings(state: State<'_, AppState>, settings: LiveSettings) -> Cmd<Screen> {
    state.with_project(|p| updates::save_settings(p, settings))?;
    screen(&state)
}

/// A folder with one page, to open a site before the first publish.
#[tauri::command]
pub async fn make_live_starter(state: State<'_, AppState>) -> Cmd<Screen> {
    state.with_project(|p| updates::make_starter(p))?;
    screen(&state)
}

#[tauri::command]
pub async fn make_live_files(state: State<'_, AppState>) -> Cmd<MadeFolder> {
    let key = key_store(&state)
        .load()?
        .ok_or_else(|| refuse("make a publisher key first, on the Publish screen"))?;
    let site = site_of(&state)?;
    state.with_project(|p| {
        let made = updates::make(p, &key)?;
        if let Some(site) = &site {
            updates::copy_to_site(p, site)?;
        }
        Ok(made)
    })
}

/// Show the folder to upload in the file manager, ready to be dragged, or
/// the folder of the site when the files go there.
#[tauri::command]
pub async fn open_live_folder(app: tauri::AppHandle, state: State<'_, AppState>) -> Cmd<()> {
    use tauri_plugin_opener::OpenerExt;
    let dir = match site_of(&state)? {
        Some(site) => site,
        None => state.with_project(|p| Ok(updates::folder(p)))?,
    };
    if !dir.is_dir() {
        return Err(refuse("the folder is not there"));
    }
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| CoreError::Other(format!("could not open folder: {e}")))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestedAddress {
    version: String,
    size: u64,
}

/// Look at the address as a player's game does, and download the update.
#[tauri::command]
pub async fn test_live_address(state: State<'_, AppState>) -> Cmd<TestedAddress> {
    let key = key_store(&state)
        .load()?
        .ok_or_else(|| refuse("make a publisher key first, on the Publish screen"))?;
    let (address, made) =
        state.with_project(|p| Ok((updates::settings(p)?.address, updates::made_live_file(p)?)))?;
    if address.is_empty() {
        return Err(refuse("enter the web address first"));
    }
    let bytes = match cardforge_web::live_file(&address).await {
        Err(WebError::Unreachable) => {
            return Err(refuse(
                "The web address does not answer. Check it for typing mistakes, and that this computer is online.",
            ))
        }
        Err(WebError::Missing(file)) => {
            return Err(refuse(format!(
                "The site answers, but {address}{file} is not there. Upload the files inside the folder, or add the folder they are in to the address."
            )))
        }
        r => r?,
    };
    // Many hosts answer with a page of their own for a file they lack.
    if bytes.trim_ascii_start().starts_with(b"<") {
        return Err(refuse(format!(
            "The site answers with a web page instead of the update file. Check that {address}{} was uploaded, and that the site is not locked with a password.",
            updates::LIVE_FILE
        )));
    }
    let there = updates::open_live_file(&bytes, &made.game_id, &key.public_key())?;
    if there.sequence < made.sequence {
        return Err(refuse(
            "The site still has older files. Upload the new ones, or push them if your site is a git repository. Some hosts then take a few minutes. With Cloudflare, pick \"Production\".",
        ));
    }
    if there.sequence > made.sequence {
        return Err(refuse(
            "The site has newer files than this project made, perhaps from another computer. Make the update files again and upload them.",
        ));
    }
    let game = cardforge_web::release(&address, &there.release, |_| {})
        .await
        .map_err(|e| {
            refuse(format!(
                "The update file is there, but the game is not complete: {e}. Upload every file in the folder."
            ))
        })?;
    updates::check_release(&there.release, &game)?;
    Ok(TestedAddress {
        version: there.release.version,
        size: there.release.size,
    })
}
