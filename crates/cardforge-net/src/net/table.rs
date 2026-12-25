//! A player's place at an online match, kept up to date by itself. The
//! screen reads [`Snapshot`]s and calls [`Table`]'s functions; it is the
//! same for the host's own player and for one far away.

use super::{net_error, NetError, OnChange};
use crate::client::{ClientSession, Update};
use crate::protocol::{encode, CloseReason, DeckSubmission, Terms};
use crate::verify::Verdict;
use cardforge_core::engine::{Command, MatchRecord};
use serde::Serialize;
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// Not at the table yet.
    #[default]
    Joining,
    /// Waiting for players and their decks.
    Lobby,
    Playing,
    /// The match was played to its end.
    Finished,
    /// Turned away, called off, or left.
    Closed,
}

/// Everything the screen shows.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// Counts up with every change.
    pub change: u64,
    pub phase: Phase,
    pub seat: usize,
    pub terms: Terms,
    /// Who sits where; empty places are null.
    pub players: Vec<Option<String>>,
    /// Which of them have no connection to the host right now.
    pub away: Vec<usize>,
    /// This player has chosen a deck.
    pub ready: bool,
    /// The connection to the host is lost, and is being tried again.
    pub reconnecting: bool,
    pub version: usize,
    pub to_act: usize,
    /// The engine's view for this player.
    pub view: Option<Value>,
    /// Why the last command was not possible.
    pub refused: Option<String>,
    /// How many commands were refused, to tell two equal answers apart.
    pub refusals: u64,
    /// After the match: whether the host played fair; missing: no check.
    pub fair: Option<bool>,
    pub unfair_because: Option<String>,
    pub closed: Option<Closed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Closed {
    /// Missing: this app's own doing.
    pub reason: Option<CloseReason>,
    pub message: String,
}

/// Where messages to the host go.
pub(super) type ToHost = mpsc::Sender<Vec<u8>>;

pub(super) enum Event {
    /// There is a connection (again).
    Connected(ToHost),
    Message(Vec<u8>),
    /// The connection is gone; it is being tried again.
    Lost,
    /// There will be no other connection.
    GaveUp(String),
    Deck(Box<DeckSubmission>, oneshot::Sender<Result<(), String>>),
    Command(usize, Box<Command>),
    Leave,
}

/// Messages waiting for a player's app or the host before someone waits.
pub(super) const QUEUE: usize = 256;

struct Shared {
    snap: Mutex<Snapshot>,
    record: Mutex<Option<Box<MatchRecord>>>,
    on_change: OnChange,
}

impl Shared {
    fn snap(&self) -> MutexGuard<'_, Snapshot> {
        self.snap.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn change(&self, f: impl FnOnce(&mut Snapshot)) {
        {
            let mut s = self.snap();
            f(&mut s);
            s.change += 1;
        }
        (self.on_change)();
    }
}

/// A place at a match. Dropping it leaves the match.
pub struct Table {
    shared: Arc<Shared>,
    events: mpsc::Sender<Event>,
    /// The connection's task ends with the table.
    pub(super) task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Table {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Table {
    /// The session runs on its own thread: checking a long match again
    /// takes a while and must hold up nothing else.
    pub(super) fn start(
        session: ClientSession,
        on_change: OnChange,
    ) -> (Table, mpsc::Sender<Event>) {
        let (events, inbox) = mpsc::channel(QUEUE);
        let shared = Arc::new(Shared {
            snap: Mutex::default(),
            record: Mutex::default(),
            on_change,
        });
        let theirs = shared.clone();
        std::thread::Builder::new()
            .name("online-table".into())
            .spawn(move || run(session, inbox, &theirs))
            .expect("the system can start a thread");
        let table = Table {
            shared,
            events: events.clone(),
            task: None,
        };
        (table, events)
    }

    pub fn snapshot(&self) -> Snapshot {
        self.shared.snap().clone()
    }

    /// The finished match, if the host played fair: to keep and watch again.
    pub fn record(&self) -> Option<MatchRecord> {
        let r = self.shared.record.lock().unwrap_or_else(|p| p.into_inner());
        r.as_deref().cloned()
    }

    /// Bring this deck. It can be changed until everybody has one.
    pub async fn choose_deck(&self, deck: DeckSubmission) -> Result<(), NetError> {
        let gone = || net_error("this match is over");
        let (tell, told) = oneshot::channel();
        let ask = Event::Deck(Box::new(deck), tell);
        self.events.send(ask).await.map_err(|_| gone())?;
        told.await.map_err(|_| gone())?.map_err(NetError)
    }

    /// Do something, chosen on the view numbered `version`. What comes of
    /// it shows in the next snapshot.
    pub async fn command(&self, version: usize, command: Command) -> Result<(), NetError> {
        let ask = Event::Command(version, Box::new(command));
        let sent = self.events.send(ask).await;
        sent.map_err(|_| net_error("this match is over"))
    }

    pub fn leave(&self) {
        // A full queue still ends: the connection's task goes with it.
        let _ = self.events.try_send(Event::Leave);
        if let Some(task) = &self.task {
            let task = task.abort_handle();
            // What was said last, like giving up, still goes out.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                task.abort();
            });
        }
    }
}

fn run(mut session: ClientSession, mut inbox: mpsc::Receiver<Event>, shared: &Shared) {
    let mut host: Option<ToHost> = None;
    let mut first = true;
    while let Some(event) = inbox.blocking_recv() {
        match event {
            Event::Connected(to) => {
                host = Some(to);
                if !std::mem::take(&mut first) {
                    // Nothing asked on the old connection counts any more.
                    session.outgoing();
                    session.reconnected();
                }
            }
            Event::Lost => {
                host = None;
                shared.change(|s| s.reconnecting = true);
            }
            Event::GaveUp(message) => {
                if ended(shared) {
                    return;
                }
                return close(shared, None, message);
            }
            Event::Leave => {
                if ended(shared) {
                    return;
                }
                return close(shared, None, "you left the match".into());
            }
            Event::Deck(deck, tell) => {
                let result = session.choose_deck(*deck);
                let ready = result.is_ok();
                let _ = tell.send(result);
                if ready {
                    shared.change(|s| s.ready = true);
                }
            }
            Event::Command(version, command) => {
                if host.is_none() {
                    refuse(
                        shared,
                        "there is no connection to the host right now".into(),
                    );
                } else if let Err(why) = session.command_on(version, *command) {
                    refuse(shared, why);
                }
            }
            Event::Message(bytes) => match session.receive(&bytes) {
                Ok(Some(update)) => {
                    if let Update::Finished(Verdict::Fair(record)) = &update {
                        let mut r = shared.record.lock().unwrap_or_else(|p| p.into_inner());
                        *r = Some(record.clone());
                    }
                    let over = matches!(update, Update::Closed { .. });
                    if !over || !ended(shared) {
                        shared.change(|s| apply(s, update));
                    }
                    if over {
                        return;
                    }
                }
                Ok(None) => {}
                Err(e) => return close(shared, None, format!("you left the match because {e}")),
            },
        }
        let Some(to) = &host else { continue };
        for m in session.outgoing() {
            // An honest host reads much faster than a player plays.
            if to.try_send(encode(&m)).is_err() {
                host = None;
                break;
            }
        }
    }
}

/// The match was played to its end: what happens to the connection after
/// that does not matter.
fn ended(shared: &Shared) -> bool {
    shared.snap().phase == Phase::Finished
}

fn close(shared: &Shared, reason: Option<CloseReason>, message: String) {
    shared.change(|s| {
        s.phase = Phase::Closed;
        s.reconnecting = false;
        s.closed = Some(Closed { reason, message });
    });
}

fn refuse(shared: &Shared, why: String) {
    shared.change(|s| {
        s.refused = Some(why);
        s.refusals += 1;
    });
}

fn apply(s: &mut Snapshot, update: Update) {
    match update {
        Update::Seated { seat, terms } => {
            s.seat = seat;
            s.terms = terms;
            s.reconnecting = false;
            if matches!(s.phase, Phase::Joining | Phase::Lobby) {
                // A new seat in the lobby waits for a deck again.
                s.phase = Phase::Lobby;
                s.ready = false;
            }
        }
        Update::Lobby(players) => s.players = players,
        Update::View {
            version,
            to_act,
            view,
        } => {
            s.phase = Phase::Playing;
            s.version = version;
            s.to_act = to_act;
            s.view = Some(view);
            s.refused = None;
        }
        Update::Refused(why) => {
            s.refused = Some(why);
            s.refusals += 1;
        }
        Update::Connection { seat, connected } => {
            s.away.retain(|p| *p != seat);
            if !connected {
                s.away.push(seat);
            }
        }
        Update::Finished(verdict) => {
            s.phase = Phase::Finished;
            s.fair = Some(matches!(verdict, Verdict::Fair(_)));
            if let Verdict::Unfair(why) = verdict {
                s.unfair_because = Some(why);
            }
        }
        Update::Closed { reason, message } => {
            s.phase = Phase::Closed;
            s.reconnecting = false;
            s.closed = Some(Closed {
                reason: Some(reason),
                message,
            });
        }
    }
}
