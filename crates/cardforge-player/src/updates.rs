//! Live updates of installed games: looking at the creator's web address
//! and installing what is new. The library decides what is accepted.

use crate::commands::{close_if_open, sandbox, Cmd};
use crate::online::{self, Online};
use crate::state::PlayerState;
use cardforge_core::player::{InstalledGame, Library};
use cardforge_core::updates::LiveView;
use cardforge_core::CoreError;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::State;

/// Looking again so soon would bring the same.
const FRESH: Duration = Duration::from_secs(20);

/// When each game last heard from its address.
#[derive(Default)]
pub struct Looked(Mutex<HashMap<String, Instant>>);

impl Looked {
    fn lately(&self, id: &str) -> bool {
        let m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        m.get(id).is_some_and(|t| t.elapsed() < FRESH)
    }

    fn now(&self, id: &str) {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        m.insert(id.into(), Instant::now());
    }
}

fn view(state: &PlayerState, id: &str) -> Cmd<Option<LiveView>> {
    let mut v = state.library.live(id)?;
    if let Some(u) = v.as_mut().and_then(|v| v.update.as_mut()) {
        u.unfinished_match |= online::has_saved(state, id);
    }
    Ok(v)
}

/// Bring the open game's events and shops to where they were last switched.
/// Returns whether that changed anything.
pub(crate) fn apply(state: &PlayerState, id: &str) -> bool {
    let g = state.game();
    let Some(g) = g.as_ref().filter(|g| g.id == id) else {
        return false;
    };
    let changed = state.library.live_apply(id, &g.project);
    match &changed {
        Ok(true) => tracing::info!(%id, "events and shops were switched by the creator"),
        Ok(false) => {}
        Err(e) => tracing::warn!(%id, error = %e, "the creator's switches were not applied"),
    }
    changed.unwrap_or(false)
}

/// Look at the game's web address.
async fn look(state: &PlayerState, looked: &Looked, id: &str) -> Cmd<bool> {
    let address = state.library.live_address(id)?;
    // Also when there is no answer: the next screen should not wait again.
    looked.now(id);
    let bytes = cardforge_web::live_file(&address).await?;
    state.library.live_found(id, &bytes)?;
    Ok(apply(state, id))
}

/// Look again, if the creator wants that now. An address that does not
/// answer keeps nobody from playing.
pub(crate) async fn look_again(state: &PlayerState, looked: &Looked, id: &str) -> bool {
    if looked.lately(id) || !state.library.live_checks_again(id).unwrap_or(false) {
        return false;
    }
    look(state, looked, id).await.unwrap_or_else(|e| {
        tracing::info!(%id, error = %e, "the game's web address was not read");
        false
    })
}

/// Before an online match begins.
pub(crate) async fn before_match(state: &PlayerState, looked: &Looked, id: &str) -> Cmd<()> {
    look_again(state, looked, id).await;
    state.library.live_ready_for_match(id)
}

/// What is known about a game's updates; `None`: it has none.
#[tauri::command]
pub async fn live_status(state: State<'_, PlayerState>, id: String) -> Cmd<Option<LiveView>> {
    view(&state, &id)
}

/// The player's answer to whether the game may look online.
#[tauri::command]
pub async fn live_allow(
    state: State<'_, PlayerState>,
    id: String,
    on: bool,
) -> Cmd<Option<LiveView>> {
    state.library.live_allow(&id, on)?;
    let switched = apply(&state, &id);
    Ok(view(&state, &id)?.map(|v| LiveView { switched, ..v }))
}

#[tauri::command]
pub async fn live_check(
    state: State<'_, PlayerState>,
    looked: State<'_, Looked>,
    id: String,
    force: bool,
) -> Cmd<Option<LiveView>> {
    let switched = (force || !looked.lately(&id)) && look(&state, &looked, &id).await?;
    Ok(view(&state, &id)?.map(|v| LiveView { switched, ..v }))
}

/// A shop of the open game is shown. Returns whether it has to be drawn
/// again.
#[tauri::command]
pub async fn live_shop_opens(
    state: State<'_, PlayerState>,
    looked: State<'_, Looked>,
) -> Cmd<bool> {
    let id = state.game().as_ref().map(|g| g.id.clone());
    Ok(match id {
        Some(id) => look_again(&state, &looked, &id).await,
        None => false,
    })
}

#[tauri::command]
pub async fn live_news_read(state: State<'_, PlayerState>, id: String) -> Cmd<()> {
    state.library.live_news_read(&id)
}

/// Download the newest version and install it. The game is closed for that;
/// the page opens it again. `progress` hears the bytes so far.
#[tauri::command]
pub async fn live_update(
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    id: String,
    progress: Channel<u64>,
) -> Cmd<InstalledGame> {
    if online.playing().await {
        return Err(CoreError::Validation(
            "finish or leave your online match first".into(),
        ));
    }
    let address = state.library.live_address(&id)?;
    let release = state.library.live_release(&id)?;
    let mut told = 0;
    let bytes = cardforge_web::release(&address, &release, |n| {
        // Not for every little piece.
        if n - told >= 256 * 1024 || n == release.size {
            told = n;
            let _ = progress.send(n);
        }
    })
    .await?;
    // A match may have begun meanwhile.
    if online.playing().await {
        return Err(CoreError::Validation(
            "finish or leave your online match first".into(),
        ));
    }
    close_if_open(&state, &id);
    let library = Library::new(&state.data_dir);
    let g = tauri::async_runtime::spawn_blocking(move || {
        library.live_install(&id, &release, &bytes, &sandbox()?)
    })
    .await
    .map_err(|e| CoreError::Other(format!("the update stopped unexpectedly: {e}")))??;
    tracing::info!(id = %g.id, version = %g.version, "game updated from its web address");
    Ok(g)
}
