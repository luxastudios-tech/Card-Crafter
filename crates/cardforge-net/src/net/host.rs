//! The host's door: it lets in who has the invite, answers what is played
//! here, sends the game's file, and carries messages to the match.

use super::invite::Invite;
use super::table::{Event, QUEUE};
use super::{link, net_error, Identity, LobbyInfo, NetError, OnChange, Table};
use crate::client::ClientSession;
use crate::game::OnlineGame;
use crate::host::{ConnId, HostSession, Outgoing};
use crate::protocol::{encode, Terms, MAX_FROM_CLIENT, PROTOCOL_VERSION};
use iroh::endpoint::{Connection, Endpoint, Incoming};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, Semaphore};
use tokio::time::{timeout, Instant};

/// Connections at the same time, wanted or not. A match needs two.
const MAX_CONNECTIONS: usize = 16;
/// Copies of the game sent at the same time.
const MAX_SENDING: usize = 2;
/// Messages a second a player may send for long, and how many at once.
const RATE: f64 = 20.0;
const BURST: f64 = 60.0;

/// The host's own player; guests are numbered from 1.
const OWN: ConnId = 0;

/// Marks a lobby in what the host tells its own network, before the secret.
pub(super) const LAN_MARK: &str = "homebrew1:";

/// What a host offers to play.
pub struct Offer {
    pub game: Arc<OnlineGame>,
    /// The game's `.cfgame`, for players who don't have it.
    pub file: PathBuf,
    pub publisher: String,
    pub terms: Terms,
    /// The host's name.
    pub name: String,
    /// List the lobby on the host's own network, where anyone can join it
    /// without the code.
    pub on_lan: bool,
}

/// An open lobby and its match. Dropping it ends both.
pub struct Hosting {
    invite: Invite,
    door: tokio::task::JoinHandle<()>,
    to_match: mpsc::Sender<ToMatch>,
    endpoint: Endpoint,
    /// The host's own place.
    pub table: Table,
}

enum ToMatch {
    Joined(ConnId, String, mpsc::Sender<ToPlayer>),
    Message(ConnId, Vec<u8>),
    Gone(ConnId),
    HangUp,
    Stop,
}

struct ToPlayer {
    bytes: Vec<u8>,
    close: bool,
}

struct Door {
    info: LobbyInfo,
    file: PathBuf,
    password: String,
    to_match: mpsc::Sender<ToMatch>,
    connections: Arc<Semaphore>,
    sending: Semaphore,
    next: AtomicU64,
}

/// A question before joining, with the lobby's secret.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Question {
    pub invite: String,
    /// Send the game's file after the answer.
    #[serde(default)]
    pub file: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(super) enum Answer {
    Info { info: Box<LobbyInfo> },
    Refused { message: String },
}

impl Hosting {
    pub async fn open(
        identity: &Identity,
        offer: Offer,
        on_change: OnChange,
    ) -> Result<Hosting, NetError> {
        let file_size = std::fs::metadata(&offer.file)
            .map_err(|e| net_error(format!("the game's file can't be read: {e}")))?
            .len();
        let secret = Invite::new_secret();
        let password = hex::encode(secret);
        let session = HostSession::new(offer.game.clone(), offer.terms.clone(), password.clone())
            .map_err(NetError)?;

        let mut builder =
            link::builder(&identity.key).alpns(vec![link::MATCH.to_vec(), link::LOBBY.to_vec()]);
        if offer.on_lan {
            let told = format!("{LAN_MARK}{password}");
            builder = builder.user_data_for_address_lookup(
                told.parse()
                    .map_err(|_| net_error("the lobby can't be listed"))?,
            );
        }
        let endpoint = builder.bind().await.map_err(|e| {
            tracing::warn!(error = %e, "no endpoint");
            net_error("this computer has no network to play on")
        })?;
        // Helps players find this computer when its address changes; without
        // it (some networks forbid it) the invite code still works.
        match MdnsAddressLookup::builder().build(endpoint.id()) {
            Ok(mdns) => {
                if let Ok(services) = endpoint.address_lookup() {
                    services.add(mdns);
                }
            }
            Err(e) => tracing::warn!(error = %e, "the lobby is not listed on the network"),
        }
        let invite = Invite::new(endpoint.id(), secret, &endpoint.addr());

        let (to_match, inbox) = mpsc::channel(QUEUE);
        std::thread::Builder::new()
            .name("online-host".into())
            .spawn(move || run(session, inbox))
            .expect("the system can start a thread");

        // The host's own player sits down first and goes the same way as
        // everybody else, only without a network in between.
        let own = ClientSession::new(offer.game.clone(), &offer.name, &password);
        let (mut table, events) = Table::start(own, on_change);
        table.task = Some(sit(events, to_match.clone(), identity.id()).await);

        let door = Arc::new(Door {
            info: LobbyInfo {
                protocol: PROTOCOL_VERSION,
                host: offer.name,
                game: offer.game.tag.clone(),
                publisher: offer.publisher,
                terms: offer.terms,
                file_size,
            },
            file: offer.file,
            password,
            to_match: to_match.clone(),
            connections: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            sending: Semaphore::new(MAX_SENDING),
            next: AtomicU64::new(1),
        });
        let listening = endpoint.clone();
        let door = tokio::spawn(async move {
            while let Some(incoming) = listening.accept().await {
                let Ok(place) = door.connections.clone().try_acquire_owned() else {
                    incoming.refuse();
                    continue;
                };
                let door = door.clone();
                tokio::spawn(async move {
                    door.answer(incoming).await;
                    drop(place);
                });
            }
        });
        Ok(Hosting {
            invite,
            door,
            to_match,
            endpoint,
            table,
        })
    }

    pub fn invite(&self) -> &Invite {
        &self.invite
    }

    /// For tests: every guest loses the connection.
    #[doc(hidden)]
    pub async fn hang_up(&self) {
        let _ = self.to_match.send(ToMatch::HangUp).await;
    }

    /// End the lobby or the match for everyone, and wait until they know.
    pub async fn close(self) {
        let _ = self.to_match.send(ToMatch::Stop).await;
        // Everybody hears why before the connections go.
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.endpoint.close().await;
    }
}

impl Drop for Hosting {
    fn drop(&mut self) {
        let _ = self.to_match.try_send(ToMatch::Stop);
        self.door.abort();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let endpoint = self.endpoint.clone();
            rt.spawn(async move { endpoint.close().await });
        }
    }
}

/// Connect the host's own table to the match.
async fn sit(
    events: mpsc::Sender<Event>,
    to_match: mpsc::Sender<ToMatch>,
    key: String,
) -> tokio::task::JoinHandle<()> {
    let (say, mut said) = mpsc::channel::<Vec<u8>>(QUEUE);
    let (tell, mut told) = mpsc::channel::<ToPlayer>(QUEUE);
    // In this order, so that the host always has the first seat.
    let _ = to_match.send(ToMatch::Joined(OWN, key, tell)).await;
    let _ = events.send(Event::Connected(say)).await;
    if let Some(hello) = said.recv().await {
        let _ = to_match.send(ToMatch::Message(OWN, hello)).await;
    }
    tokio::spawn(async move {
        loop {
            tokio::select! {
                bytes = said.recv() => match bytes {
                    Some(bytes) => {
                        let _ = to_match.send(ToMatch::Message(OWN, bytes)).await;
                    }
                    None => break,
                },
                m = told.recv() => match m {
                    Some(m) => {
                        let _ = events.send(Event::Message(m.bytes)).await;
                    }
                    None => break,
                },
            }
        }
        let _ = to_match.send(ToMatch::Gone(OWN)).await;
        let _ = events
            .send(Event::GaveUp("the match was closed".into()))
            .await;
    })
}

/// The match, on a thread of its own.
fn run(mut session: HostSession, mut inbox: mpsc::Receiver<ToMatch>) {
    let mut players: HashMap<ConnId, (String, mpsc::Sender<ToPlayer>)> = HashMap::new();
    while let Some(event) = inbox.blocking_recv() {
        let mut stop = false;
        let mut out = match event {
            ToMatch::Joined(conn, key, to) => {
                players.insert(conn, (key, to));
                vec![]
            }
            ToMatch::Message(conn, bytes) => match players.get(&conn) {
                Some((key, _)) => session.receive(conn, key, &bytes),
                None => vec![],
            },
            ToMatch::Gone(conn) => {
                players.remove(&conn);
                session.disconnected(conn)
            }
            ToMatch::HangUp => {
                let guests: Vec<ConnId> = players.keys().copied().filter(|c| *c != OWN).collect();
                guests
                    .into_iter()
                    .flat_map(|c| {
                        players.remove(&c);
                        session.disconnected(c)
                    })
                    .collect()
            }
            ToMatch::Stop => {
                stop = true;
                session.end()
            }
        };
        while !out.is_empty() {
            let mut more = vec![];
            for Outgoing { to, message, close } in out {
                let Some((_, player)) = players.get(&to) else {
                    continue;
                };
                let bytes = encode(&message);
                // Whoever does not read what is sent does not hold up the
                // match: the connection goes, and they can come back.
                let gone = player.try_send(ToPlayer { bytes, close }).is_err();
                if gone || close {
                    players.remove(&to);
                }
                if gone {
                    more.extend(session.disconnected(to));
                }
            }
            out = more;
        }
        if stop {
            return;
        }
    }
}

impl Door {
    async fn answer(&self, incoming: Incoming) {
        let Ok(Ok(conn)) = timeout(link::ANSWER, incoming).await else {
            return;
        };
        let result = match conn.alpn() {
            link::MATCH => self.play(&conn).await,
            _ => self.tell(&conn).await,
        };
        if let Err(e) = result {
            tracing::info!(player = %conn.remote_id().fmt_short(), error = %e, "connection ended");
            conn.close(1u32.into(), b"error");
        }
    }

    async fn play(&self, conn: &Connection) -> Result<(), NetError> {
        let lost = |_| net_error("the connection was lost");
        let open = timeout(link::ANSWER, conn.accept_bi()).await;
        let (mut to, mut from) = open
            .map_err(|_| net_error("nothing was said"))?
            .map_err(lost)?;
        // The first message has to come soon and be no surprise in size.
        let hello = timeout(link::ANSWER, link::read(&mut from, 64 * 1024)).await;
        let hello = hello.map_err(|_| net_error("nothing was said"))??;

        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tell, mut told) = mpsc::channel(QUEUE);
        let key = conn.remote_id().to_string();
        let _ = self.to_match.send(ToMatch::Joined(id, key, tell)).await;
        let _ = self.to_match.send(ToMatch::Message(id, hello)).await;

        let hear = async {
            let mut left = BURST;
            let mut before = Instant::now();
            loop {
                let bytes = link::read(&mut from, MAX_FROM_CLIENT).await?;
                let now = Instant::now();
                left = (left + (now - before).as_secs_f64() * RATE).min(BURST) - 1.0;
                before = now;
                if left < 0.0 {
                    tokio::time::sleep(Duration::from_secs_f64(1.0 / RATE)).await;
                }
                if self
                    .to_match
                    .send(ToMatch::Message(id, bytes))
                    .await
                    .is_err()
                {
                    return Ok(());
                }
            }
        };
        let say = async {
            while let Some(m) = told.recv().await {
                link::write(&mut to, &m.bytes).await?;
                if m.close {
                    break;
                }
            }
            link::finish(conn, to).await;
            Ok(())
        };
        let result = tokio::select! { r = hear => r, r = say => r };
        let _ = self.to_match.send(ToMatch::Gone(id)).await;
        result
    }

    /// What is played here, and the game's file, for who has the invite.
    async fn tell(&self, conn: &Connection) -> Result<(), NetError> {
        let lost = |_| net_error("the connection was lost");
        let ask = async {
            let (to, mut from) = conn.accept_bi().await.map_err(lost)?;
            Ok::<_, NetError>((to, link::read(&mut from, 4096).await?))
        };
        let (mut to, question) = timeout(link::ANSWER, ask)
            .await
            .map_err(|_| net_error("nothing was asked"))??;
        let q: Question =
            serde_json::from_slice(&question).map_err(|_| net_error("an unreadable question"))?;
        let refuse = |message: &str| Answer::Refused {
            message: message.into(),
        };
        if q.invite != self.password {
            let no = refuse("this invite code is not valid any more; ask the host for a new one");
            link::write(&mut to, &encode(&no)).await?;
            link::finish(conn, to).await;
            return Ok(());
        }
        let place = if q.file {
            match self.sending.try_acquire() {
                Ok(place) => Some(place),
                Err(_) => {
                    let no =
                        refuse("the host is sending the game to others; try again in a minute");
                    link::write(&mut to, &encode(&no)).await?;
                    link::finish(conn, to).await;
                    return Ok(());
                }
            }
        } else {
            None
        };
        let info = Box::new(self.info.clone());
        link::write(&mut to, &encode(&Answer::Info { info })).await?;
        if place.is_some() {
            let unreadable = |_| net_error("the game's file can't be read");
            let mut file = tokio::fs::File::open(&self.file)
                .await
                .map_err(unreadable)?;
            let mut part = vec![0u8; 256 * 1024];
            loop {
                let n = tokio::io::AsyncReadExt::read(&mut file, &mut part).await;
                let n = n.map_err(unreadable)?;
                if n == 0 {
                    break;
                }
                // Someone who stops reading does not keep the place.
                timeout(Duration::from_secs(60), to.write_all(&part[..n]))
                    .await
                    .map_err(|_| net_error("the file was not taken"))?
                    .map_err(|_| net_error("the connection was lost"))?;
            }
        }
        link::finish(conn, to).await;
        Ok(())
    }
}
