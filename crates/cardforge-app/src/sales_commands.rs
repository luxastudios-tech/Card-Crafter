//! The Sales page: a creator's own store, and the codes it knows. The
//! purchases addon does the talking; the keys stay on this computer.

use crate::commands::{agreed_view, TermsView};
use crate::plugin_commands::away;
use crate::state::AppState;
use cardforge_core::agreements::Agreement;
use cardforge_core::publish;
use cardforge_core::purchases::{self, Product, StoreAddress, StoreKeys};
use cardforge_core::setup::refs;
use cardforge_core::terms::Terms;
use cardforge_core::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::State;

type Cmd<T> = Result<T, CoreError>;

const PATIENCE: Duration = Duration::from_secs(60);
/// Setting up waits for a new web address to be known everywhere.
const SETUP_PATIENCE: Duration = Duration::from_secs(300);

fn refuse(m: &str) -> CoreError {
    CoreError::Validation(m.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesView {
    terms: TermsView,
    /// The purchases addon is installed and switched on.
    addon: bool,
    store: StoreAddress,
    /// This computer has the store's keys, so it can make codes.
    keys: bool,
    products: Vec<Product>,
}

fn has_addon(state: &AppState) -> CoreResult<bool> {
    Ok(state.plugins.offering("store.manage")?.is_some())
}

/// The addon a game that sells for real money carries.
pub fn addon_for_publish(state: &AppState) -> CoreResult<Option<Vec<u8>>> {
    let sells = state.with_project(|p| {
        let rules = refs::State::load(&p.db().conn())?;
        Ok(!purchases::products(&rules).is_empty())
    })?;
    if !sells {
        return Ok(None);
    }
    state.agreements.require(&Terms::selling())?;
    if !has_addon(state)? {
        // Publishing says what is missing.
        return Ok(None);
    }
    state.plugins.store.package(purchases::PLUGIN).map(Some)
}

#[tauri::command]
pub fn sales_view(state: State<'_, AppState>) -> Cmd<SalesView> {
    view(&state)
}

fn view(state: &AppState) -> Cmd<SalesView> {
    let addon = has_addon(state)?;
    let terms = agreed_view(state, Terms::selling());
    state.with_project(|p| {
        let store = purchases::load(p)?;
        let keys = state.stores.load(&p.manifest().id)?;
        Ok(SalesView {
            terms,
            addon,
            keys: keys.is_some_and(|k| k.key == store.key),
            store,
            products: purchases::products(&refs::State::load(&p.db().conn())?),
        })
    })
}

#[tauri::command]
pub fn agree_to_selling(state: State<'_, AppState>, text_sha256: String) -> Cmd<Agreement> {
    (state.agreements).agree(&Terms::selling(), &text_sha256, env!("CARGO_PKG_VERSION"))
}

/// Where players buy the codes.
#[tauri::command]
pub fn save_store_page(state: State<'_, AppState>, page: String) -> Cmd<SalesView> {
    state.with_project(|p| {
        let s = purchases::load(p)?;
        purchases::save(p, &StoreAddress { page, ..s })
    })?;
    view(&state)
}

/// Cloudflare's page for making a token, filled in with just what setting up
/// a store needs.
const TOKEN_PAGE: &str = "https://dash.cloudflare.com/profile/api-tokens?permissionGroupKeys=%5B%7B%22key%22%3A%22workers_scripts%22%2C%22type%22%3A%22edit%22%7D%2C%7B%22key%22%3A%22d1%22%2C%22type%22%3A%22edit%22%7D%2C%7B%22key%22%3A%22account_settings%22%2C%22type%22%3A%22read%22%7D%5D&accountId=%2A&zoneId=all&name=Homebrew%20store";

#[tauri::command]
pub fn open_token_page(app: tauri::AppHandle) -> Cmd<()> {
    use tauri_plugin_opener::OpenerExt;
    (app.opener().open_url(TOKEN_PAGE, None::<&str>))
        .map_err(|e| CoreError::Other(format!("could not open the web page: {e}")))
}

async fn ask(
    state: &AppState,
    feature: &'static str,
    params: Value,
    limit: Duration,
    mut progress: impl FnMut(Value) + Send + 'static,
) -> Cmd<Value> {
    let host = state.plugins.clone();
    away(move || {
        host.ask(
            feature,
            &[],
            params,
            limit,
            &AtomicBool::new(false),
            &mut progress,
        )
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetUp {
    /// Choose one of these accounts, and set up again.
    #[serde(skip_serializing_if = "Option::is_none")]
    accounts: Option<Value>,
    /// The new store answered already. New addresses take a while.
    answers: bool,
    view: SalesView,
}

/// Put the store on the creator's Cloudflare account, or renew it there. The
/// token is handed on and not kept.
#[tauri::command]
pub async fn set_up_store(
    state: State<'_, AppState>,
    token: String,
    account: Option<String>,
    progress: Channel<Value>,
) -> Cmd<SetUp> {
    state.agreements.require(&Terms::selling())?;
    let project = state.with_project(|p| {
        p.ensure_writable()?;
        Ok(p.manifest().id.clone())
    })?;
    let keys: StoreKeys = match state.stores.load(&project)? {
        Some(k) => k,
        None => {
            let v = ask(&state, "store.keys", json!({}), PATIENCE, |_| {}).await?;
            let k = serde_json::from_value(v)
                .map_err(|_| refuse("the purchases addon did not make a key"))?;
            // Kept first: a store whose key is lost is worth nothing.
            state.stores.save(&project, &k)?;
            k
        }
    };
    let params = json!({ "token": token, "account": account.unwrap_or_default(), "key": keys.key, "secret": keys.secret, "admin": keys.admin });
    let done = ask(&state, "store.setup", params, SETUP_PATIENCE, move |p| {
        let _ = progress.send(p);
    })
    .await?;
    if let Some(a) = done.get("accounts") {
        return Ok(SetUp {
            accounts: Some(a.clone()),
            answers: false,
            view: view(&state)?,
        });
    }
    let address = done["address"].as_str().unwrap_or_default().to_string();
    state.with_project(|p| {
        if p.manifest().id != project {
            return Err(refuse(
                "another project was opened meanwhile; open the first one and set the store up again",
            ));
        }
        let page = purchases::load(p)?.page;
        purchases::save(
            p,
            &StoreAddress {
                address,
                key: keys.key,
                page,
            },
        )
    })?;
    Ok(SetUp {
        accounts: None,
        answers: done["answers"] == true,
        view: view(&state)?,
    })
}

/// The open project's store with its keys, for the addon.
fn own_store(state: &AppState) -> CoreResult<(StoreAddress, StoreKeys)> {
    state.with_project(|p| {
        let s = purchases::load(p)?;
        if !s.ready() {
            return Err(refuse("set up the store first"));
        }
        let k = (state.stores.load(&p.manifest().id)?)
            .filter(|k| k.key == s.key)
            .ok_or_else(|| {
                refuse("this computer has no keys for this game's store; restore its backup")
            })?;
        Ok((s, k))
    })
}

/// Fails with what is wrong; `false`: the store works, but a newer service
/// is in the addon.
#[tauri::command]
pub async fn check_store(state: State<'_, AppState>) -> Cmd<bool> {
    let (s, k) = own_store(&state)?;
    let params = json!({ "address": s.address, "admin": k.admin, "key": k.key });
    let v = ask(&state, "store.check", params, PATIENCE, |_| {}).await?;
    Ok(v["current"] == true)
}

#[tauri::command]
pub fn back_up_store(state: State<'_, AppState>, path: PathBuf) -> Cmd<()> {
    state.with_project(|p| state.stores.back_up(p, &path))
}

#[tauri::command]
pub fn restore_store(state: State<'_, AppState>, path: PathBuf) -> Cmd<SalesView> {
    state.with_project(|p| state.stores.restore(p, &path))?;
    view(&state)
}

async fn manage(state: &AppState, what: &str, with: Value) -> Cmd<Value> {
    let (s, k) = own_store(state)?;
    let params = json!({ "address": s.address, "admin": k.admin, "do": what, "with": with });
    ask(state, "store.manage", params, PATIENCE, |_| {}).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCodes {
    /// [`Product::id`].
    item: String,
    count: u32,
    computers: u32,
    note: String,
}

/// Make codes. The store keeps only their fingerprints, so this is the one
/// time they can be read.
#[tauri::command]
pub async fn make_codes(state: State<'_, AppState>, codes: NewCodes) -> Cmd<Vec<String>> {
    state.agreements.require(&Terms::selling())?;
    let game = state.with_project(|p| {
        let rules = refs::State::load(&p.db().conn())?;
        if !purchases::products(&rules)
            .iter()
            .any(|x| x.id == codes.item)
        {
            return Err(refuse("this is not for sale any more"));
        }
        publish::settle_game_id(p)
    })?;
    let with = json!({ "game": game, "item": codes.item, "count": codes.count, "computers": codes.computers, "note": codes.note.trim() });
    let v = manage(&state, "codes", with).await?;
    serde_json::from_value(v["codes"].clone())
        .map_err(|_| refuse("the store's answer cannot be read"))
}

/// One code a line, which is what shops for keys want to be given.
#[tauri::command]
pub fn write_codes(path: PathBuf, codes: Vec<String>) -> Cmd<()> {
    let text = codes.join("\r\n") + "\r\n";
    std::fs::write(&path, text).map_err(|e| CoreError::io(&path, e))
}

/// `{sales, more}`, newest first.
#[tauri::command]
pub async fn list_sales(state: State<'_, AppState>, find: String, skip: u32) -> Cmd<Value> {
    let game = state.with_project(|p| Ok(publish::defaults(p)?.game_id))?;
    manage(
        &state,
        "list",
        json!({ "game": game, "find": find, "skip": skip }),
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SaleChange {
    /// After a refund: the code stops working, and games take the goods back.
    Cancel,
    /// Let the code be used on new computers.
    Free,
}

#[tauri::command]
pub async fn change_sale(state: State<'_, AppState>, order: String, change: SaleChange) -> Cmd<()> {
    let what = match change {
        SaleChange::Cancel => "cancel",
        SaleChange::Free => "free",
    };
    manage(&state, what, json!({ "order": order })).await?;
    Ok(())
}
