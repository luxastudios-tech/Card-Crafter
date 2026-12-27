//! The other side of the door: find lobbies on the network, ask what a host
//! plays, fetch the game, and sit down.

use super::host::{Answer, Question, LAN_MARK};
use super::saved::{self, Keeper};
use super::table::{Event, Keeping, QUEUE};
use super::{link, net_error, Identity, Invite, LobbyInfo, NetError, OnChange, Relay, Table};
use crate::client::ClientSession;
use crate::game::OnlineGame;
use crate::protocol::{encode, Face, MAX_FROM_HOST, MAX_NAME, PROTOCOL_VERSION};
use iroh::endpoint::{Connection, Endpoint, RecvStream};
use iroh::RelayConfig;
use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
use n0_future::StreamExt;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::time::{timeout, Instant};

/// Largest game file a player takes from a host.
const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;
/// Most lobbies listed; one network rarely has more than a few.
const MAX_LOBBIES: usize = 50;
/// How long a lost connection is tried again.
const TRY_AGAIN_FOR: Duration = Duration::from_secs(180);

/// A lobby on this network.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanLobby {
    /// Its invite code.
    pub code: String,
    pub info: LobbyInfo,
}

type Lobbies = Arc<Mutex<BTreeMap<String, LanLobby>>>;

/// This computer while its player looks for a match. Dropping it stops
/// looking and closes its connections.
pub struct Joining {
    endpoint: Endpoint,
    lobbies: Lobbies,
    looking: Option<tokio::task::JoinHandle<()>>,
    name_key: String,
    /// The player lets a relay help.
    relays: bool,
}

impl Joining {
    /// Contacts nothing on the internet until an invite code names a relay,
    /// and never with [`Relay::Off`].
    pub async fn open(
        identity: &Identity,
        relay: &Relay,
        on_change: OnChange,
    ) -> Result<Joining, NetError> {
        let builder = link::builder(&identity.key, relay.waiting());
        let endpoint = builder.bind().await.map_err(|e| {
            tracing::warn!(error = %e, "no endpoint");
            net_error("this computer has no network to play on")
        })?;
        let lobbies = Lobbies::default();
        // Looks, but does not tell the network that it is here.
        let mdns = MdnsAddressLookup::builder()
            .advertise(false)
            .build(endpoint.id());
        let looking = match mdns {
            Ok(mdns) => {
                if let Ok(services) = endpoint.address_lookup() {
                    services.add(mdns.clone());
                }
                let (endpoint, lobbies) = (endpoint.clone(), lobbies.clone());
                Some(tokio::spawn(look_around(
                    mdns, endpoint, lobbies, on_change,
                )))
            }
            Err(e) => {
                tracing::warn!(error = %e, "this network can't be searched for lobbies");
                None
            }
        };
        Ok(Joining {
            endpoint,
            lobbies,
            looking,
            name_key: identity.id(),
            relays: relay.is_on(),
        })
    }

    pub fn lobbies(&self) -> Vec<LanLobby> {
        let list = self.lobbies.lock().unwrap_or_else(|p| p.into_inner());
        list.values().cloned().collect()
    }

    /// What is played at the lobby of this invite.
    pub async fn look(&self, invite: &Invite) -> Result<LobbyInfo, NetError> {
        look(&self.endpoint, &self.usable(invite).await).await
    }

    /// The invite as this player's settings allow it.
    async fn usable(&self, invite: &Invite) -> Invite {
        let mut invite = invite.clone();
        if !self.relays {
            invite.relay = None;
        }
        if let Some(url) = &invite.relay {
            let config = Arc::new(RelayConfig::from(url.clone()));
            self.endpoint.insert_relay(url.clone(), config).await;
        }
        invite
    }

    /// Fetch the host's copy of the game into `dest`. It is checked like any
    /// other file when it is installed. `progress` gets the bytes so far.
    pub async fn fetch(
        &self,
        invite: &Invite,
        dest: &Path,
        progress: impl Fn(u64, u64),
    ) -> Result<(), NetError> {
        let (conn, info, mut from) = ask(&self.endpoint, &self.usable(invite).await, true).await?;
        if info.file_size > MAX_FILE {
            return Err(net_error("the host's game is too large to send"));
        }
        let full = |e: std::io::Error| net_error(format!("the game could not be saved: {e}"));
        let mut file = tokio::fs::File::create(dest).await.map_err(full)?;
        let mut got = 0u64;
        while got < info.file_size {
            let part = timeout(Duration::from_secs(60), from.read_chunk(256 * 1024)).await;
            let part = part.ok().and_then(Result::ok).flatten();
            let part = part.ok_or_else(|| {
                net_error("the connection was lost before the whole game arrived; try again")
            })?;
            got += part.len() as u64;
            if got > info.file_size {
                return Err(net_error("the host sent something other than its game"));
            }
            file.write_all(&part).await.map_err(full)?;
            progress(got, info.file_size);
        }
        file.sync_all().await.map_err(full)?;
        conn.close(0u32.into(), b"done");
        Ok(())
    }

    /// Sit down at the host's table. The table connects by itself, also
    /// again after the connection was lost. The match is kept in `keep_in`
    /// while it is played.
    pub async fn join(
        &self,
        invite: &Invite,
        game: Arc<OnlineGame>,
        name: &str,
        face: Face,
        keep_in: Option<&Path>,
        on_change: OnChange,
    ) -> Result<Table, NetError> {
        if invite.host.to_string() == self.name_key {
            return Err(net_error(
                "this is your own invite code; send it to the other player",
            ));
        }
        let session = ClientSession::new(game, name, face, &invite.password());
        let keeping = keep_in.map(|dir| Keeping {
            keeper: Keeper::place(dir),
            hosting: false,
            began: saved::now(),
            code: Some(invite.code()),
        });
        Ok(self.sit(session, invite, keeping, on_change).await)
    }

    /// Come back to the match kept in `dir`. `newer` is another code of the
    /// same match, if the host sent one.
    pub async fn resume(
        &self,
        dir: &Path,
        newer: Option<&Invite>,
        game: Arc<OnlineGame>,
        on_change: OnChange,
    ) -> Result<Table, NetError> {
        let none = || net_error("there is no saved match any more");
        let (mut p, notes, mut keeper) = saved::read_place(dir).ok_or_else(none)?.into_parts();
        let mut invite = Invite::parse(p.code.as_deref().ok_or_else(none)?)?;
        if let Some(newer) = newer {
            if !newer.same_lobby(&invite) {
                return Err(net_error("that invite code is of another match"));
            }
            invite = newer.clone();
            p.code = Some(invite.code());
            (keeper.replace(&p, &notes))
                .map_err(|e| net_error(format!("the new invite code can't be saved: {e}")))?;
        }
        let session = ClientSession::restore(game, p.place, notes).map_err(NetError)?;
        let keeping = Keeping {
            keeper,
            hosting: false,
            began: p.began,
            code: None,
        };
        Ok(self.sit(session, &invite, Some(keeping), on_change).await)
    }

    async fn sit(
        &self,
        session: ClientSession,
        invite: &Invite,
        keeping: Option<Keeping>,
        on_change: OnChange,
    ) -> Table {
        let invite = self.usable(invite).await;
        let (mut table, events) = Table::start(session, keeping, on_change);
        table.task = Some(tokio::spawn(stay(self.endpoint.clone(), invite, events)));
        table
    }
}

impl Drop for Joining {
    fn drop(&mut self) {
        if let Some(t) = &self.looking {
            t.abort();
        }
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let endpoint = self.endpoint.clone();
            rt.spawn(async move { endpoint.close().await });
        }
    }
}

async fn reach(endpoint: &Endpoint, invite: &Invite, what: &[u8]) -> Result<Connection, NetError> {
    let reached = timeout(link::REACH, endpoint.connect(invite.address(), what)).await;
    match reached {
        Ok(Ok(conn)) => return Ok(conn),
        Ok(Err(e)) => tracing::info!(error = %e, "the host can't be reached"),
        Err(_) => tracing::info!("the host did not answer in time"),
    }
    Err(net_error(
        "the host can't be reached. Check that their lobby is still open and that their firewall lets Homebrew Player through. An invite code made without the internet only works on the host's own network",
    ))
}

async fn ask(
    endpoint: &Endpoint,
    invite: &Invite,
    file: bool,
) -> Result<(Connection, LobbyInfo, RecvStream), NetError> {
    let conn = reach(endpoint, invite, link::LOBBY).await?;
    let question = async {
        let lost = |_| net_error("the connection was lost");
        let (mut to, mut from) = conn.open_bi().await.map_err(lost)?;
        let q = Question {
            invite: invite.password(),
            file,
        };
        link::write(&mut to, &encode(&q)).await?;
        let answer = link::read(&mut from, 64 * 1024).await?;
        Ok::<_, NetError>((from, answer))
    };
    let (from, answer) = timeout(link::ANSWER, question)
        .await
        .map_err(|_| net_error("the host did not answer"))??;
    match serde_json::from_slice(&answer) {
        Ok(Answer::Info { info }) => {
            let mut info = *info;
            if info.protocol != PROTOCOL_VERSION {
                return Err(net_error(
                    "the two copies of Homebrew Player are different versions; update both",
                ));
            }
            // Text from another computer: short, and on one line.
            info.host = crate::host::clean_name(&info.host);
            for text in [
                &mut info.game.name,
                &mut info.game.version,
                &mut info.publisher,
            ] {
                *text = tidy(text, 2 * MAX_NAME);
            }
            Ok((conn, info, from))
        }
        Ok(Answer::Refused { message }) => Err(NetError(tidy(&message, 200))),
        Err(_) => Err(net_error(
            "the two copies of Homebrew Player are different versions; update both",
        )),
    }
}

fn tidy(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect()
}

async fn look(endpoint: &Endpoint, invite: &Invite) -> Result<LobbyInfo, NetError> {
    let (conn, info, _) = ask(endpoint, invite, false).await?;
    conn.close(0u32.into(), b"done");
    Ok(info)
}

/// Keep the list of lobbies on this network.
async fn look_around(
    mdns: MdnsAddressLookup,
    endpoint: Endpoint,
    lobbies: Lobbies,
    on_change: OnChange,
) {
    let mut events = mdns.subscribe().await;
    // Ends with this task, and the questions being asked with it.
    let mut asking = tokio::task::JoinSet::new();
    while let Some(event) = events.next().await {
        while asking.try_join_next().is_some() {}
        match event {
            DiscoveryEvent::Discovered { endpoint_info, .. } => {
                let id = endpoint_info.endpoint_id;
                let secret = endpoint_info.data.user_data().and_then(|d| {
                    let mut s = [0u8; 16];
                    let text = d.as_ref().strip_prefix(LAN_MARK)?;
                    hex::decode_to_slice(text, &mut s).ok().map(|()| s)
                });
                let Some(secret) = secret else { continue };
                if asking.len() >= MAX_LOBBIES {
                    continue;
                }
                let addrs = endpoint_info.data.ip_addrs().copied();
                let at = iroh::EndpointAddr::from_parts(id, addrs.map(iroh::TransportAddr::Ip));
                let invite = Invite::new(id, secret, &at);
                let (endpoint, lobbies) = (endpoint.clone(), lobbies.clone());
                let on_change = on_change.clone();
                asking.spawn(async move {
                    let Ok(info) = look(&endpoint, &invite).await else {
                        return;
                    };
                    {
                        let mut list = lobbies.lock().unwrap_or_else(|p| p.into_inner());
                        if list.len() >= MAX_LOBBIES {
                            return;
                        }
                        let code = invite.code();
                        list.insert(id.to_string(), LanLobby { code, info });
                    }
                    on_change();
                });
            }
            DiscoveryEvent::Expired { endpoint_id } => {
                let gone = {
                    let mut list = lobbies.lock().unwrap_or_else(|p| p.into_inner());
                    list.remove(&endpoint_id.to_string()).is_some()
                };
                if gone {
                    on_change();
                }
            }
            _ => {}
        }
    }
}

/// Keep a table connected to its host.
async fn stay(endpoint: Endpoint, invite: Invite, events: mpsc::Sender<Event>) {
    let mut lost_at: Option<Instant> = None;
    let why = loop {
        match reach(&endpoint, &invite, link::MATCH).await {
            Ok(conn) => {
                let seated = carry(&conn, &events).await;
                conn.close(0u32.into(), b"done");
                if events.is_closed() {
                    return;
                }
                // A host that answers and hangs up at once is not tried for ever.
                if seated {
                    lost_at = None;
                }
            }
            Err(e) if lost_at.is_none() => break e.0,
            Err(_) => {}
        }
        let since = *lost_at.get_or_insert_with(Instant::now);
        if since.elapsed() > TRY_AGAIN_FOR {
            break "the connection to the host was lost".into();
        }
        if events.send(Event::Lost).await.is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    };
    let _ = events.send(Event::GaveUp(why)).await;
}

/// Carry messages until the connection ends. Whether the host said anything.
async fn carry(conn: &Connection, events: &mpsc::Sender<Event>) -> bool {
    let Ok((mut to, mut from)) = conn.open_bi().await else {
        return false;
    };
    let (say, mut said) = mpsc::channel::<Vec<u8>>(QUEUE);
    if events.send(Event::Connected(say)).await.is_err() {
        return false;
    }
    let mut heard = false;
    let hear = async {
        while let Ok(bytes) = link::read(&mut from, MAX_FROM_HOST).await {
            heard = true;
            if events.send(Event::Message(bytes)).await.is_err() {
                return;
            }
        }
    };
    let talk = async {
        while let Some(bytes) = said.recv().await {
            if link::write(&mut to, &bytes).await.is_err() {
                return;
            }
        }
        // The table is gone; what it said last still arrives.
        link::finish(conn, to).await;
    };
    tokio::select! { () = hear => {}, () = talk => {} }
    heard
}
