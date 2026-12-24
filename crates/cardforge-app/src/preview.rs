//! "Try as a player": the project as it is saved, opened in Homebrew Player
//! with a data folder of its own that is gone when its window closes.

use crate::commands::{player_exe, registry, Cmd};
use crate::state::AppState;
use cardforge_core::preview::{Start, START_VAR};
use cardforge_core::publish;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::CoreError;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::State;

/// The preview that is open; a new one takes its place.
static OPEN: Mutex<Option<Child>> = Mutex::new(None);

/// Close the preview that is open, if any.
pub fn close() {
    if let Some(mut c) = (OPEN.lock().unwrap_or_else(PoisonError::into_inner)).take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Folders of previews whose Homebrew closed before them.
fn sweep(all: &Path) {
    let old = |p: &Path| {
        let t = p.metadata().and_then(|m| m.modified()).ok();
        t.and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 3600))
    };
    for e in std::fs::read_dir(all).into_iter().flatten().flatten() {
        if old(&e.path()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[tauri::command]
pub async fn preview_as_player(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    start: Start,
) -> Cmd<()> {
    start.check()?;
    let exe = player_exe(&app).ok_or_else(|| {
        CoreError::Validation("Homebrew Player is not installed with this copy of Homebrew".into())
    })?;
    let reg = registry(&state)?;
    let sandbox = Sandbox::new(Limits::default())?;
    close();
    let all = std::env::temp_dir().join("homebrew-preview");
    sweep(&all);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = all.join(format!("{}-{nanos}", std::process::id()));
    let game = dir.join("game");
    std::fs::create_dir_all(&game).map_err(|e| CoreError::io(&game, e))?;
    let child = state
        .with_project(|p| publish::publish_trial(p, &reg, &sandbox, &game.join("preview.cfgame")))
        .and_then(|_| {
            let told =
                serde_json::to_string(&start).map_err(|e| CoreError::Validation(e.to_string()))?;
            Command::new(&exe)
                .env("CARDFORGE_PLAYER_DATA_ROOT", &dir)
                .env("CARDFORGE_PLAYER_BUNDLE_DIR", &game)
                // The browser part keeps its settings apart from the real Player's too.
                .env("WEBVIEW2_USER_DATA_FOLDER", dir.join("web"))
                .env(START_VAR, told)
                .spawn()
                .map_err(|e| CoreError::io(&exe, e))
        });
    let child = match child {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
    };
    let id = child.id();
    *OPEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
            match open.as_mut() {
                Some(c) if c.id() == id => {
                    if !matches!(c.try_wait(), Ok(None)) {
                        *open = None;
                        break;
                    }
                }
                _ => break,
            }
        }
        // Its last files can stay locked for a moment.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&dir).is_ok() || !dir.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    Ok(())
}
