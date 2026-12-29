//! Goods sold for real money, in Homebrew Player. The purchases addon, which
//! the game carries, talks to the store; the library checks what comes back
//! and hands out the goods.

use crate::commands::Cmd;
use crate::state::PlayerState;
use cardforge_core::codes::Redeemed;
use cardforge_core::player::Library;
use cardforge_core::plugins::host::Host;
use cardforge_core::project::Project;
use cardforge_core::purchases::{self, Purchase, Signed, StoreView};
use cardforge_core::{CoreError, CoreResult};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

const PATIENCE: Duration = Duration::from_secs(60);

/// Ask the game's store through the addon, away from the window. The addon
/// is installed from the game's file when it is newer than what is here.
async fn ask(
    state: &PlayerState,
    game: String,
    feature: &'static str,
    params: Value,
) -> CoreResult<Signed> {
    let host = state.plugins.clone();
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        bring_addon(&host, data_dir, &game)?;
        let v = host.ask(
            feature,
            &[],
            params,
            PATIENCE,
            &AtomicBool::new(false),
            &mut |_| {},
        )?;
        serde_json::from_value(v)
            .map_err(|_| CoreError::Validation("the store's answer cannot be read".into()))
    })
    .await
    .map_err(|e| CoreError::Other(e.to_string()))?
}

fn bring_addon(host: &Arc<Host>, data_dir: PathBuf, game: &str) -> CoreResult<()> {
    // Two at once would write the same file.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let file = data_dir.join("purchases-addon.tmp");
    let brought = (Library::new(&data_dir).addon_of(game, &file))
        .and_then(|there| there.then(|| host.install_carried(&file)).transpose());
    let _ = std::fs::remove_file(&file);
    if let Err(e) = brought {
        // One that was here before may do.
        if host.offering("store.redeem")?.is_none() {
            return Err(e);
        }
        tracing::warn!(%game, error = %e, "the game's purchases addon was not installed");
    }
    Ok(())
}

/// The open game must still be the one the store was asked about.
fn with_same_game<T>(
    state: &PlayerState,
    id: &str,
    f: impl FnOnce(&Project) -> CoreResult<T>,
) -> CoreResult<T> {
    state.with_game(|open, p| {
        if open != id {
            return Err(CoreError::Validation(
                "another game was opened meanwhile; enter the code again there".into(),
            ));
        }
        f(p)
    })
}

/// Use a code that was bought.
pub async fn redeem(state: &PlayerState, typed: &str) -> Cmd<Redeemed> {
    let id = state.with_game(|id, _| Ok(id.to_string()))?;
    let (store, device) = state.library.store_question(&id)?;
    let code = purchases::tidy_code(typed).ok_or_else(|| {
        CoreError::Validation(
            "that is not a whole code; it looks like HB.ABCD-EFGH-JKMN-PQRS".into(),
        )
    })?;
    let params = json!({ "address": store.address, "game": id, "device": device, "code": code });
    let receipt = ask(state, id.clone(), "store.redeem", params).await?;
    with_same_game(state, &id, |p| {
        let got = state.library.take_receipt(&id, p, &receipt)?;
        tracing::info!(%id, item = %got.item, again = got.again, "a bought code was used");
        Ok(Redeemed {
            message: if got.again {
                "This code was used on this computer before. What lasts is yours again, should it have been missing.".into()
            } else {
                "Thank you for your purchase!".into()
            },
            rewards: got.rewards.into_iter().chain(got.decks).collect(),
            progress: state.library.progress(&id, p)?,
        })
    })
}

/// The open game's store; `None`: it sells nothing for real money.
#[tauri::command]
pub fn store_view(state: State<'_, PlayerState>) -> Cmd<Option<StoreView>> {
    // The studio's preview is made without the store.
    state.with_game(|id, _| state.library.store_view(id))
}

/// Open the page where something is sold, in the player's own browser. The
/// window names the thing, never an address.
#[tauri::command]
pub fn open_store_page(
    app: tauri::AppHandle,
    state: State<'_, PlayerState>,
    item: String,
) -> Cmd<()> {
    use tauri_plugin_opener::OpenerExt;
    let page = state.with_game(|id, p| state.library.page_for(id, p, &item))?;
    (app.opener().open_url(page, None::<&str>))
        .map_err(|e| CoreError::Other(format!("could not open the web page: {e}")))
}

/// Once a day, for players who bought something: hear about sales that were
/// undone. Returns the purchases whose goods were taken back.
#[tauri::command]
pub async fn ask_about_purchases(state: State<'_, PlayerState>) -> Cmd<Vec<Purchase>> {
    let id = state.with_game(|id, _| Ok(id.to_string()))?;
    let orders = state.library.orders_to_ask(&id)?;
    if orders.is_empty() {
        return Ok(vec![]);
    }
    let (store, device) = state.library.store_question(&id)?;
    let params =
        json!({ "address": store.address, "game": id, "device": device, "orders": orders });
    let status = ask(&state, id.clone(), "store.status", params).await?;
    with_same_game(&state, &id, |p| state.library.take_status(&id, p, &status))
}
