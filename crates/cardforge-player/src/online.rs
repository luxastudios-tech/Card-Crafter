//! Online play in the Player: opening a lobby, finding and joining one,
//! getting the game from the host, and the match itself. The screen asks for
//! [`online_state`] whenever `online-changed` tells it to.
//!
//! No network code runs before one of these commands is called.

use crate::commands::{close_if_open, registry, Cmd};
use crate::state::PlayerState;
use crate::updates::{before_match, Looked};
use cardforge_core::engine::Command;
use cardforge_core::player::{InstallCheck, PlayerDeck};
use cardforge_core::{CoreError, CoreResult};
use cardforge_net::net::{
    forget, saved, Hosting, Identity, Invite, Joining, LanLobby, LobbyInfo, NetError, Offer,
    OnChange, Phase, Reach, Relay, SavedMatch, Snapshot, Table,
};
use cardforge_net::protocol::{Face, TimeLimit};
use cardforge_net::{DeckSubmission, OnlineGame, Terms};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

/// Told to the screen when there is something new.
const CHANGED: &str = "online-changed";
/// How much of a game has arrived.
const PROGRESS: &str = "online-progress";

/// What the Player has open online. Nothing until a player asks for it.
#[derive(Default)]
pub struct Online {
    live: Mutex<Live>,
}

#[derive(Default)]
struct Live {
    hosting: Option<Hosting>,
    on_lan: bool,
    joining: Option<Arc<Joining>>,
    /// The place at someone else's match, and the connections it uses.
    guest: Option<(Table, Arc<Joining>)>,
    /// Counts the matches, so the screen can tell a new one apart.
    number: u64,
}

impl Live {
    fn table(&self) -> Option<&Table> {
        self.hosting
            .as_ref()
            .map(|h| &h.table)
            .or(self.guest.as_ref().map(|(t, _)| t))
    }
}

impl Online {
    /// Whether a lobby or a match is open.
    pub async fn playing(&self) -> bool {
        self.live.lock().await.table().is_some()
    }

    /// End what is hosted, leave what was joined and stop looking.
    pub async fn leave(&self) {
        let live = std::mem::take(&mut *self.live.lock().await);
        let number = live.number;
        drop(live.guest);
        if let Some(h) = live.hosting {
            h.close().await;
        }
        self.live.lock().await.number = number;
    }
}

/// The game is closed: so is its lobby or match.
pub fn leave_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        app.state::<Online>().leave().await;
        let _ = app.emit(CHANGED, ());
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineView {
    /// The invite code of the lobby this player hosts.
    code: Option<String>,
    /// From where players can join that lobby.
    reach: Option<Reach>,
    on_lan: bool,
    looking: bool,
    lobbies: Vec<LanLobby>,
    number: u64,
    table: Option<Snapshot>,
}

/// What a code leads to, and whether this computer has that game.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    info: LobbyInfo,
    have: Have,
    /// The version in this player's library.
    installed: Option<String>,
}

#[derive(Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Have {
    Same,
    /// Another version, or another file that says it is the same version.
    Other,
    Missing,
}

/// The host's game, ready to be installed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fetched {
    path: PathBuf,
    check: InstallCheck,
}

#[derive(Clone, Serialize)]
struct Progress {
    got: u64,
    size: u64,
}

fn net(e: NetError) -> CoreError {
    CoreError::Validation(e.0)
}

fn refuse(why: &str) -> CoreError {
    CoreError::Validation(why.into())
}

fn tell(app: &AppHandle) -> OnChange {
    let app = app.clone();
    Arc::new(move || {
        let _ = app.emit(CHANGED, ());
    })
}

fn folder(state: &PlayerState) -> PathBuf {
    state.data_dir.join("online")
}

/// Where the open game's unfinished match is kept.
fn match_folder(state: &PlayerState, game: &str) -> PathBuf {
    folder(state).join("matches").join(game)
}

fn relay_file(state: &PlayerState) -> PathBuf {
    folder(state).join("relay.json")
}

/// The player's choice of relay; the public ones until they choose.
fn relay(state: &PlayerState) -> Relay {
    let text = std::fs::read(relay_file(state)).ok();
    text.and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}

fn identity(state: &PlayerState) -> Cmd<Identity> {
    Identity::load(&folder(state)).map_err(net)
}

/// The open game as the match needs it, and its id.
fn open_game(state: &PlayerState) -> Cmd<(String, Arc<OnlineGame>)> {
    let reg = registry(state)?;
    state.with_game(|id, p| {
        let installed = state.library.get(id)?;
        Ok((
            id.to_string(),
            Arc::new(OnlineGame::load(p, &reg, &installed)?),
        ))
    })
}

/// The player's profile picture and its outline, for the others to see.
fn face(state: &PlayerState) -> Cmd<Face> {
    state.with_game(|game, p| {
        let mine = state.library.profile(game, p)?;
        Ok(Face {
            avatar_asset_id: mine.avatar_asset_id,
            avatar_card_id: mine.avatar_card_id,
            outline_id: mine.outline_id,
        })
    })
}

/// A deck of the player as it is sent to the host, and its format.
fn submission(
    state: &PlayerState,
    deck: &str,
    secondary: Option<&str>,
) -> Cmd<(DeckSubmission, Option<String>)> {
    state.with_game(|game, p| {
        let decks = state.library.decks(game, p)?;
        let find = |id: &str| -> CoreResult<&PlayerDeck> {
            decks
                .iter()
                .find(|d| d.deck.id == id)
                .ok_or_else(|| CoreError::NotFound("that deck".into()))
        };
        let main = find(deck)?;
        let second = secondary.map(find).transpose()?;
        let out = DeckSubmission {
            cards: main.deck.card_ids(),
            leader: main.deck.leader_id.clone(),
            secondary: second.map(|d| d.deck.card_ids()).unwrap_or_default(),
            prints: main.deck.prints.clone(),
            secondary_prints: second.map(|d| d.deck.prints.clone()).unwrap_or_default(),
            style: main.style.clone(),
        };
        // Games with card packs: only cards the player has unlocked.
        let own = |cards: &Vec<String>, leader: &Option<String>| {
            let (cards, leader) = ([cards.clone()], [leader.clone()]);
            state.library.check_match_decks(game, p, &cards, &leader)
        };
        own(&out.cards, &out.leader)?;
        own(&out.secondary, &None)?;
        Ok((out, main.deck.format_id.clone()))
    })
}

#[tauri::command]
pub async fn online_state(online: State<'_, Online>) -> Cmd<OnlineView> {
    let live = online.live.lock().await;
    Ok(OnlineView {
        code: live.hosting.as_ref().map(|h| h.invite().code()),
        reach: live.hosting.as_ref().map(Hosting::reach),
        on_lan: live.on_lan,
        looking: live.joining.is_some(),
        lobbies: live
            .joining
            .as_ref()
            .map(|j| j.lobbies())
            .unwrap_or_default(),
        number: live.number,
        table: live.table().map(Table::snapshot),
    })
}

/// How a player wants their lobby.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lobby {
    name: String,
    on_lan: bool,
    time_limit: Option<TimeLimit>,
    /// Seconds a player who dropped out has to come back.
    wait: u32,
}

/// The open game as it is offered to others.
fn offer(state: &PlayerState, id: &str, game: Arc<OnlineGame>) -> Cmd<Offer> {
    Ok(Offer {
        game,
        file: state.library.package_path(id)?,
        publisher: state.library.get(id)?.publisher,
        terms: Terms::default(),
        name: String::new(),
        face: Face::default(),
        on_lan: false,
        relay: relay(state),
        keep_in: Some(match_folder(state, id)),
    })
}

/// Whether the game has an unfinished online match.
pub(crate) fn has_saved(state: &PlayerState, id: &str) -> bool {
    saved(&match_folder(state, id)).is_some()
}

/// A new match would take the place of the saved one.
fn nothing_saved(state: &PlayerState, id: &str) -> Cmd<()> {
    match saved(&match_folder(state, id)) {
        Some(m) => Err(CoreError::Validation(format!(
            "you have an unfinished match with {}; go on with it or give it up first",
            m.opponent
        ))),
        None => Ok(()),
    }
}

/// The open game's unfinished match.
#[tauri::command]
pub async fn online_saved(state: State<'_, PlayerState>) -> Cmd<Option<SavedMatch>> {
    state.with_game(|id, _| Ok(saved(&match_folder(&state, id))))
}

/// Go on with it. `code` is a newer invite code of the same match, if the
/// host sent one.
#[tauri::command]
pub async fn online_resume(
    app: AppHandle,
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    code: Option<String>,
) -> Cmd<()> {
    let (id, game) = open_game(&state)?;
    let dir = match_folder(&state, &id);
    let kept = saved(&dir).ok_or_else(|| refuse("there is no saved match any more"))?;
    if kept.hosting {
        let me = identity(&state)?;
        let offer = offer(&state, &id, game)?;
        online.leave().await;
        let hosting = Hosting::resume(&me, offer, tell(&app)).await.map_err(net)?;
        seated(&hosting.table).await?;
        let mut live = online.live.lock().await;
        live.hosting = Some(hosting);
        live.number += 1;
    } else {
        let newer = code
            .as_deref()
            .map(Invite::parse)
            .transpose()
            .map_err(net)?;
        online.leave().await;
        let j = joining(&app, &state, &online).await?;
        let table = j.resume(&dir, newer.as_ref(), game, tell(&app)).await;
        let table = table.map_err(net)?;
        seated(&table).await?;
        let mut live = online.live.lock().await;
        live.guest = Some((table, j));
        live.number += 1;
    }
    let _ = app.emit(CHANGED, ());
    Ok(())
}

/// Give the unfinished match up.
#[tauri::command]
pub async fn online_forget(state: State<'_, PlayerState>, online: State<'_, Online>) -> Cmd<()> {
    online.leave().await;
    state.with_game(|id, _| {
        forget(&match_folder(&state, id)).map_err(|e| CoreError::Validation(e.0))
    })
}

#[tauri::command]
pub async fn online_relay(state: State<'_, PlayerState>) -> Cmd<Relay> {
    Ok(relay(&state))
}

/// Choose the relay for the next lobby or match.
#[tauri::command]
pub async fn online_set_relay(
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    relay: Relay,
) -> Cmd<Relay> {
    let relay = relay.checked().map_err(net)?;
    let failed = |e: std::io::Error| CoreError::Validation(format!("that can't be saved: {e}"));
    std::fs::create_dir_all(folder(&state)).map_err(failed)?;
    let text = serde_json::to_vec(&relay).expect("a choice is plain data");
    std::fs::write(relay_file(&state), text).map_err(failed)?;
    // Whoever looks for lobbies starts again with it.
    online.live.lock().await.joining = None;
    Ok(relay)
}

/// Say that the other player has been gone too long.
#[tauri::command]
pub async fn online_claim(online: State<'_, Online>) -> Cmd<()> {
    let live = online.live.lock().await;
    let table = live
        .table()
        .ok_or_else(|| refuse("there is no online match"))?;
    table.claim().await.map_err(net)
}

/// Open a lobby and sit down with this deck; its format is what is played.
#[tauri::command]
pub async fn online_host(
    app: AppHandle,
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    looked: State<'_, Looked>,
    deck_id: String,
    secondary_id: Option<String>,
    lobby: Lobby,
) -> Cmd<()> {
    let (id, game) = open_game(&state)?;
    before_match(&state, &looked, &id).await?;
    let (deck, format) = submission(&state, &deck_id, secondary_id.as_deref())?;
    let playing = game
        .format(format.as_deref())
        .ok_or_else(|| refuse("this deck's format is not part of the game any more"))?;
    if playing.def.rules.players != 2 {
        return Err(refuse("online matches are for two players for now"));
    }
    playing
        .check_deck(&deck)
        .map_err(|e| CoreError::Validation(format!("your deck can't be used: {e}")))?;
    let terms = Terms {
        format,
        time_limit: lobby.time_limit,
        wait: lobby.wait,
    };
    let offer = Offer {
        terms,
        name: lobby.name,
        face: face(&state)?,
        on_lan: lobby.on_lan,
        ..offer(&state, &id, game)?
    };
    let me = identity(&state)?;
    online.leave().await;
    nothing_saved(&state, &id)?;
    let hosting = Hosting::open(&me, offer, tell(&app)).await.map_err(net)?;
    // The host's place is taken at once; choosing waits for it.
    seated(&hosting.table).await?;
    hosting.table.choose_deck(deck).await.map_err(net)?;
    let mut live = online.live.lock().await;
    live.hosting = Some(hosting);
    live.on_lan = lobby.on_lan;
    live.number += 1;
    tracing::info!(on_lan = lobby.on_lan, "lobby opened");
    drop(live);
    let _ = app.emit(CHANGED, ());
    Ok(())
}

/// Wait until the table has a seat, which needs the host's answer.
async fn seated(table: &Table) -> Cmd<()> {
    // The connection itself gives up earlier.
    for _ in 0..600 {
        let s = table.snapshot();
        match s.phase {
            Phase::Joining => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
            Phase::Closed => {
                let why = s.closed.map(|c| c.message).unwrap_or_default();
                return Err(CoreError::Validation(why));
            }
            _ => return Ok(()),
        }
    }
    Err(refuse("the host did not answer"))
}

async fn joining(app: &AppHandle, state: &PlayerState, online: &Online) -> Cmd<Arc<Joining>> {
    let mut live = online.live.lock().await;
    if let Some(j) = &live.joining {
        return Ok(j.clone());
    }
    let j = Joining::open(&identity(state)?, &relay(state), tell(app))
        .await
        .map_err(net)?;
    let j = Arc::new(j);
    live.joining = Some(j.clone());
    Ok(j)
}

/// Look for lobbies on this network.
#[tauri::command]
pub async fn online_look_around(
    app: AppHandle,
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
) -> Cmd<()> {
    joining(&app, &state, &online).await.map(|_| ())
}

/// The screen with the lobbies was closed. A match goes on.
#[tauri::command]
pub async fn online_stop_looking(online: State<'_, Online>) -> Cmd<()> {
    online.live.lock().await.joining = None;
    Ok(())
}

/// What an invite code leads to.
#[tauri::command]
pub async fn online_find(
    app: AppHandle,
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    code: String,
) -> Cmd<Found> {
    let invite = Invite::parse(&code).map_err(net)?;
    let j = joining(&app, &state, &online).await?;
    let info = j.look(&invite).await.map_err(net)?;
    let mine = state
        .library
        .list()?
        .into_iter()
        .find(|g| g.id == info.game.id);
    Ok(Found {
        have: match &mine {
            None => Have::Missing,
            Some(g) if g.package_hash == info.game.package_hash => Have::Same,
            Some(_) => Have::Other,
        },
        installed: mine.map(|g| g.version),
        info,
    })
}

/// Get the host's copy of the game. It is not installed yet: the player sees
/// who published it first.
#[tauri::command]
pub async fn online_fetch(
    app: AppHandle,
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    code: String,
) -> Cmd<Fetched> {
    let invite = Invite::parse(&code).map_err(net)?;
    let j = joining(&app, &state, &online).await?;
    let info = j.look(&invite).await.map_err(net)?;
    let dir = folder(&state);
    std::fs::create_dir_all(&dir).map_err(|e| CoreError::Validation(e.to_string()))?;
    let path = dir.join("received.cfgame");
    let told = AtomicU64::new(0);
    let progress = |got: u64, size: u64| {
        let part = got * 100 / size.max(1);
        if told.swap(part, Ordering::Relaxed) != part {
            let _ = app.emit(PROGRESS, Progress { got, size });
        }
    };
    let fetched = async {
        j.fetch(&invite, &path, progress).await.map_err(net)?;
        // The same check as for a file the player opens: signature included.
        let check = state.library.check(&path)?;
        if check.manifest.id != info.game.id || check.package_hash != info.game.package_hash {
            return Err(refuse("the host sent another game than the one they play"));
        }
        Ok(check)
    };
    match fetched.await {
        Ok(check) => Ok(Fetched { path, check }),
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            Err(e)
        }
    }
}

/// Install the game that was fetched.
#[tauri::command]
pub async fn online_install(app: AppHandle, state: State<'_, PlayerState>) -> Cmd<String> {
    let path = folder(&state).join("received.cfgame");
    let id = cardforge_core::publish::game::read(&path)?.manifest.id;
    close_if_open(&state, &id);
    state.require_terms()?;
    let g = state.library.install(&path, &crate::commands::sandbox()?)?;
    let _ = std::fs::remove_file(&path);
    tracing::info!(id = %g.id, version = %g.version, "game installed from a host");
    let _ = app.emit(CHANGED, ());
    Ok(g.id)
}

/// Sit down at the host's table with this deck. The open game has to be the
/// one the host plays.
#[tauri::command]
pub async fn online_join(
    app: AppHandle,
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    looked: State<'_, Looked>,
    code: String,
    name: String,
) -> Cmd<()> {
    let invite = Invite::parse(&code).map_err(net)?;
    let (id, game) = open_game(&state)?;
    before_match(&state, &looked, &id).await?;
    nothing_saved(&state, &id)?;
    let j = joining(&app, &state, &online).await?;
    let dir = match_folder(&state, &id);
    let face = face(&state)?;
    let table = j.join(&invite, game, &name, face, Some(&dir), tell(&app));
    let table = table.await.map_err(net)?;
    seated(&table).await?;
    let mut live = online.live.lock().await;
    live.guest = Some((table, j));
    live.number += 1;
    drop(live);
    let _ = app.emit(CHANGED, ());
    Ok(())
}

/// Bring this deck to the match that was joined.
#[tauri::command]
pub async fn online_deck(
    state: State<'_, PlayerState>,
    online: State<'_, Online>,
    deck_id: String,
    secondary_id: Option<String>,
) -> Cmd<()> {
    let (deck, format) = submission(&state, &deck_id, secondary_id.as_deref())?;
    let live = online.live.lock().await;
    let table = live
        .table()
        .ok_or_else(|| refuse("there is no online match"))?;
    if table.snapshot().terms.format != format {
        return Err(refuse(
            "the host plays another format; pick a deck built for it",
        ));
    }
    table.choose_deck(deck).await.map_err(net)
}

#[tauri::command]
pub async fn online_command(
    online: State<'_, Online>,
    version: usize,
    command: Command,
) -> Cmd<()> {
    let live = online.live.lock().await;
    let table = live
        .table()
        .ok_or_else(|| refuse("there is no online match"))?;
    table.command(version, command).await.map_err(net)
}

/// Leave the lobby or the match, and stop looking for others.
#[tauri::command]
pub async fn online_leave(app: AppHandle, online: State<'_, Online>) -> Cmd<()> {
    online.leave().await;
    let _ = app.emit(CHANGED, ());
    Ok(())
}
