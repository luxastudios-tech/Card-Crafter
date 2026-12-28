//! The host's door: it lets in who has the invite, answers what is played
//! here, sends the game's file, and carries messages to the match.

use super::invite::Invite;
use super::saved::{self, Keeper, MatchHeader};
use super::table::{Event, Keeping, QUEUE};
use super::{link, net_error, relay, Identity, LobbyInfo, NetError, OnChange, Relay, Table};
use crate::client::ClientSession;
use crate::game::OnlineGame;
use crate::host::{ConnId, HostSession, Outgoing};
use crate::protocol::{encode, Face, Terms, MAX_FROM_CLIENT, PROTOCOL_VERSION};
use iroh::endpoint::{Connection, Endpoint, Incoming};
use iroh::{RelayMode, RelayUrl};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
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
/// How long to look for a relay before the screen says there is none.
const RELAY: Duration = Duration::from_secs(8);
/// How often the match looks at the time.
const TICK: Duration = Duration::from_millis(500);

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
    /// The host's profile picture.
    pub face: Face,
    /// List the lobby on the host's own network, where anyone can join it
    /// without the code.
    pub on_lan: bool,
    pub relay: Relay,
    /// The folder to keep the match in while it is played.
    pub keep_in: Option<PathBuf>,
}

/// From where players can join.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reach {
    /// Only from this network, as the player wants it.
    Network,
    /// Still looking for a relay: the invite code is not complete yet.
    Connecting,
    Internet,
    /// Only from this network, because no relay answered. It is still tried.
    NoRelay,
}

struct Place {
    invite: Invite,
    reach: Reach,
}

type Shared = Arc<Mutex<Place>>;

fn lock(place: &Shared) -> MutexGuard<'_, Place> {
    place.lock().unwrap_or_else(|p| p.into_inner())
}

/// An open lobby and its match. Dropping it ends both.
pub struct Hosting {
    place: Shared,
    /// Lets players in, looks for a relay, and keeps the time.
    tasks: Vec<tokio::task::JoinHandle<()>>,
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
    Tick,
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
        let secret = Invite::new_secret();
        let password = hex::encode(secret);
        let session = HostSession::new(offer.game.clone(), offer.terms.clone(), password.clone())
            .map_err(NetError)?;
        // The host's own player sits down first and goes the same way as
        // everybody else, only without a network in between.
        let own = ClientSession::new(
            offer.game.clone(),
            &offer.name,
            offer.face.clone(),
            &password,
        );
        let start = Start {
            secret,
            session,
            own,
            relays: offer.relay.mode()?,
            port: None,
            keepers: offer
                .keep_in
                .as_deref()
                .map(|dir| (Keeper::of_match(dir), Keeper::place(dir), saved::now())),
        };
        Hosting::begin(identity, offer, start, on_change).await
    }

    /// Go on with the match kept in `offer.keep_in`; its terms and name are
    /// as they were.
    pub async fn resume(
        identity: &Identity,
        mut offer: Offer,
        on_change: OnChange,
    ) -> Result<Hosting, NetError> {
        let none = || net_error("there is no saved match any more");
        let dir = offer.keep_in.clone().ok_or_else(none)?;
        let (m, notes, keeper) = saved::read_match(&dir).ok_or_else(none)?.into_parts();
        let (p, place_notes, place) = saved::read_place(&dir).ok_or_else(none)?.into_parts();
        let mut secret = [0u8; 16];
        hex::decode_to_slice(&m.kept.invite, &mut secret).map_err(|_| none())?;
        offer.terms = m.kept.terms.clone();
        offer.name = m.name;
        offer.on_lan = m.on_lan;
        // Players come back with the code they have, so the same relay.
        let relays = match m.relay {
            Some(url) if offer.relay.is_on() => RelayMode::custom([relay::parse(&url)?]),
            _ => offer.relay.mode()?,
        };
        let session = HostSession::restore(offer.game.clone(), m.kept, notes).map_err(NetError)?;
        let own =
            ClientSession::restore(offer.game.clone(), p.place, place_notes).map_err(NetError)?;
        let start = Start {
            secret,
            session,
            own,
            relays,
            port: Some(m.port),
            keepers: Some((keeper, place, p.began)),
        };
        Hosting::begin(identity, offer, start, on_change).await
    }

    async fn begin(
        identity: &Identity,
        offer: Offer,
        start: Start,
        on_change: OnChange,
    ) -> Result<Hosting, NetError> {
        let file_size = std::fs::metadata(&offer.file)
            .map_err(|e| net_error(format!("the game's file can't be read: {e}")))?
            .len();
        let password = hex::encode(start.secret);
        let endpoint = bind(identity, &offer, &start, &password).await?;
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
        let looking = offer.relay.is_on();
        let place = Arc::new(Mutex::new(Place {
            invite: Invite::new(endpoint.id(), start.secret, &endpoint.addr()),
            reach: if looking {
                Reach::Connecting
            } else {
                Reach::Network
            },
        }));

        let (match_keeper, place_keeping) = match start.keepers {
            Some((of_match, keeper, began)) => (
                Some(of_match),
                Some(Keeping {
                    keeper,
                    hosting: true,
                    began,
                    code: None,
                }),
            ),
            None => (None, None),
        };
        let (to_match, inbox) = mpsc::channel(QUEUE);
        let about = About {
            place: place.clone(),
            port: port(&endpoint),
            name: offer.name.clone(),
            on_lan: offer.on_lan,
        };
        let session = start.session;
        std::thread::Builder::new()
            .name("online-host".into())
            .spawn(move || run(session, inbox, match_keeper, &about))
            .expect("the system can start a thread");

        let (mut table, events) = Table::start(start.own, place_keeping, on_change.clone());
        table.task = Some(sit(events, to_match.clone(), identity.id()).await);

        let door = Arc::new(Door {
            info: LobbyInfo {
                protocol: PROTOCOL_VERSION,
                host: offer.name,
                game: offer.game.tag.clone(),
                publisher: offer.publisher,
                terms: offer.terms.sensible(),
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
        let mut tasks = vec![tokio::spawn(async move {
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
        })];
        if looking {
            let relays = start.relays.relay_map().urls::<Vec<_>>();
            tasks.push(tokio::spawn(meet(
                endpoint.clone(),
                relays,
                place.clone(),
                on_change,
            )));
        }
        let clock = to_match.clone();
        tasks.push(tokio::spawn(async move {
            loop {
                tokio::time::sleep(TICK).await;
                if clock.send(ToMatch::Tick).await.is_err() {
                    return;
                }
            }
        }));
        Ok(Hosting {
            place,
            tasks,
            to_match,
            endpoint,
            table,
        })
    }

    pub fn invite(&self) -> Invite {
        lock(&self.place).invite.clone()
    }

    pub fn reach(&self) -> Reach {
        lock(&self.place).reach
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
        self.tasks.iter().for_each(|t| t.abort());
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let endpoint = self.endpoint.clone();
            rt.spawn(async move { endpoint.close().await });
        }
    }
}

/// A match as it is opened, new or saved.
struct Start {
    secret: [u8; 16],
    session: HostSession,
    own: ClientSession,
    relays: RelayMode,
    /// The port invite codes already name.
    port: Option<u16>,
    /// For the match and for the host's place, and when it began.
    keepers: Option<(Keeper, Keeper, u64)>,
}

/// What is kept of a match besides the match.
struct About {
    place: Shared,
    port: u16,
    name: String,
    on_lan: bool,
}

async fn bind(
    identity: &Identity,
    offer: &Offer,
    start: &Start,
    password: &str,
) -> Result<Endpoint, NetError> {
    let builder = || {
        let alpns = vec![link::MATCH.to_vec(), link::LOBBY.to_vec()];
        let builder = link::builder(&identity.key, start.relays.clone()).alpns(alpns);
        if !offer.on_lan {
            return Ok(builder);
        }
        let told = format!("{LAN_MARK}{password}").parse();
        let told = told.map_err(|_| net_error("the lobby can't be listed"))?;
        Ok(builder.user_data_for_address_lookup(told))
    };
    if let Some(port) = start.port {
        let at = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
        if let Ok(builder) = builder()?.bind_addr(at) {
            match builder.bind().await {
                Ok(endpoint) => return Ok(endpoint),
                Err(e) => tracing::info!(error = %e, port, "the match has to use another port"),
            }
        }
    }
    builder()?.bind().await.map_err(|e| {
        tracing::warn!(error = %e, "no endpoint");
        net_error("this computer has no network to play on")
    })
}

fn port(endpoint: &Endpoint) -> u16 {
    let sockets = endpoint.bound_sockets();
    let v4 = sockets.iter().find(|a| a.is_ipv4());
    v4.map(SocketAddr::port).unwrap_or_default()
}

/// Find the relay where players from other networks meet this computer, and
/// stay with it: the invite code names it.
async fn meet(endpoint: Endpoint, relays: Vec<RelayUrl>, place: Shared, on_change: OnChange) {
    if timeout(RELAY, endpoint.online()).await.is_err() {
        tracing::info!("no relay answers");
        lock(&place).reach = Reach::NoRelay;
        on_change();
        endpoint.online().await;
    }
    let addr = endpoint.addr();
    let Some(home) = addr.relay_urls().next().cloned() else {
        lock(&place).reach = Reach::NoRelay;
        return on_change();
    };
    for other in relays.iter().filter(|r| **r != home) {
        endpoint.remove_relay(other).await;
    }
    {
        let mut p = lock(&place);
        p.invite = Invite::new(endpoint.id(), p.invite.secret, &addr);
        p.reach = Reach::Internet;
    }
    on_change();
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
fn run(
    mut session: HostSession,
    mut inbox: mpsc::Receiver<ToMatch>,
    mut keeper: Option<Keeper>,
    about: &About,
) {
    let start = Instant::now();
    let mut kept = false;
    let mut players: HashMap<ConnId, (String, mpsc::Sender<ToPlayer>)> = HashMap::new();
    while let Some(event) = inbox.blocking_recv() {
        let mut stop = false;
        let mut out = session.tick(start.elapsed());
        out.extend(match event {
            ToMatch::Tick => vec![],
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
        });
        let notes = session.take_notes();
        if let Some(k) = &mut keeper {
            let header = || {
                let relay = lock(&about.place).invite.relay.clone();
                Some(MatchHeader {
                    port: about.port,
                    relay: relay.map(|r| r.to_string()),
                    name: about.name.clone(),
                    on_lan: about.on_lan,
                    kept: session.header()?,
                })
            };
            // Before the views are sent: see `HostSession::take_notes`.
            if !notes.is_empty() || (!kept && session.game().is_some()) {
                kept = true;
                k.keep(header, &notes);
            }
        }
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
            // A match in progress waits for the host to come back.
            if let Some(k) = keeper.as_mut().filter(|_| session.is_over()) {
                k.done();
            }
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
