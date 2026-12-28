//! A player's side of an online match. The host's own player uses one too,
//! so everyone goes through the same checks.
//!
//! It never works out rules: it passes the host's views on to the screen,
//! and remembers what it was shown and what it sent. When the match is over
//! it uses that to check that the host played fair.

use crate::fair;
use crate::game::OnlineGame;
use crate::protocol::*;
use crate::verify::{self, Verdict};
use cardforge_core::engine::Command;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// Something new for the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// The player has a seat.
    Seated {
        seat: usize,
        terms: Terms,
        /// The same seat as before the connection was lost.
        again: bool,
    },
    /// Who sits where, and how they look.
    Lobby {
        players: Vec<Option<String>>,
        faces: Vec<Face>,
    },
    /// The match as the player sees it now.
    View {
        version: usize,
        to_act: usize,
        view: Value,
    },
    /// The last command was not possible.
    Refused(String),
    Connection {
        seat: usize,
        connected: bool,
        /// How long until the win may be claimed.
        claim_in: Duration,
    },
    /// How long each player has left, and whose time runs.
    Clock { left: Vec<u64>, running: Vec<usize> },
    /// The match is over, and whether the host played fair.
    Finished(Verdict, Option<EndedBy>),
    Closed {
        reason: CloseReason,
        message: String,
    },
}

/// The host sent something an honest host never sends. The app should leave
/// the match and say so.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Dishonest(pub String);

fn dishonest(why: impl Into<String>) -> Dishonest {
    Dishonest(why.into())
}

/// What the player's app remembers of the match, for the check.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    pub seat: usize,
    pub terms: Terms,
    pub host_promise: String,
    pub seats: Vec<SeatPromise>,
    /// The digest of every view shown, by its number.
    pub shown: BTreeMap<usize, String>,
    /// Every command sent, with the view it was chosen on.
    pub sent: Vec<(usize, Command)>,
    /// When the host may have moved for this player.
    pub excused: Vec<Excuse>,
}

/// Between these two views the host may have done something for the player.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Excuse {
    pub from: usize,
    pub to: usize,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "camelCase")]
pub enum Why {
    /// The player's time ran out, as their own screen showed.
    Time,
    /// There was no connection for so many seconds; none: unknown, because
    /// the app was closed.
    Away { seconds: Option<u64> },
}

/// What a player's app has to keep to come back to a match after it was
/// closed: this once, and every [`ClientNote`] after it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientHeader {
    pub game: GameTag,
    pub name: String,
    #[serde(default)]
    pub face: Face,
    pub invite: String,
    pub opening: Opening,
    pub seat: usize,
    pub terms: Terms,
    pub host_promise: String,
    pub seats: Vec<SeatPromise>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "note", rename_all = "camelCase")]
pub enum ClientNote {
    Shown { version: usize, digest: String },
    Sent { version: usize, command: Command },
    Excused { excuse: Excuse },
}

pub struct ClientSession {
    game: Arc<OnlineGame>,
    name: String,
    face: Face,
    invite: String,
    welcomed: bool,
    opening: Option<Opening>,
    opened: bool,
    memory: Memory,
    version: usize,
    /// The match log so far; views bring only what is new.
    log: Vec<Value>,
    /// There is a new connection and no view on it yet; how long there was
    /// none.
    back_after: Option<Option<Duration>>,
    now: Duration,
    /// When this player's time is up, while it runs.
    time_up: Option<Duration>,
    notes: Vec<ClientNote>,
    out: Vec<ClientMessage>,
}

/// How much later than on the player's own computer a time limit may have
/// passed on the host's.
const LEEWAY: Duration = Duration::from_secs(2);

impl ClientSession {
    /// Join a match; send what [`ClientSession::outgoing`] gives.
    pub fn new(game: Arc<OnlineGame>, name: &str, face: Face, invite: &str) -> ClientSession {
        let mut c = ClientSession {
            game,
            name: name.to_string(),
            face,
            invite: invite.to_string(),
            welcomed: false,
            opening: None,
            opened: false,
            memory: Memory::default(),
            version: 0,
            log: vec![],
            back_after: None,
            now: Duration::ZERO,
            time_up: None,
            notes: vec![],
            out: vec![],
        };
        c.hello();
        c
    }

    /// Come back to a match from what was kept of it.
    pub fn restore(
        game: Arc<OnlineGame>,
        kept: ClientHeader,
        notes: Vec<ClientNote>,
    ) -> Result<ClientSession, String> {
        if game.tag != kept.game {
            return Err(
                "this game, or Homebrew Player, was changed since; the match can't go on".into(),
            );
        }
        let mut c = ClientSession::new(game, &kept.name, kept.face, &kept.invite);
        c.welcomed = true;
        c.opened = true;
        c.opening = Some(kept.opening);
        c.memory = Memory {
            seat: kept.seat,
            terms: kept.terms,
            host_promise: kept.host_promise,
            seats: kept.seats,
            ..Memory::default()
        };
        for n in notes {
            match n {
                ClientNote::Shown { version, digest } => {
                    c.version = c.version.max(version);
                    c.memory.shown.insert(version, digest);
                }
                ClientNote::Sent { version, command } => c.memory.sent.push((version, command)),
                ClientNote::Excused { excuse } => c.memory.excused.push(excuse),
            }
        }
        c.back_after = Some(None);
        Ok(c)
    }

    /// What to keep first, once the match has begun.
    pub fn header(&self) -> Option<ClientHeader> {
        if self.memory.shown.is_empty() {
            return None;
        }
        let m = &self.memory;
        Some(ClientHeader {
            game: self.game.tag.clone(),
            name: self.name.clone(),
            face: self.face.clone(),
            invite: self.invite.clone(),
            opening: self.opening.clone()?,
            seat: m.seat,
            terms: m.terms.clone(),
            host_promise: m.host_promise.clone(),
            seats: m.seats.clone(),
        })
    }

    /// What to keep since the last call. It has to be safe before the
    /// messages of [`ClientSession::outgoing`] are sent: a move the app
    /// forgot would look like one the host made up.
    pub fn take_notes(&mut self) -> Vec<ClientNote> {
        std::mem::take(&mut self.notes)
    }

    /// The same, without forgetting them.
    pub fn notes(&self) -> &[ClientNote] {
        &self.notes
    }

    /// Tell the session how long it has run, before anything else.
    pub fn set_now(&mut self, now: Duration) {
        self.now = now;
    }

    /// There is a new connection to the same host, after `away` without one.
    pub fn reconnected(&mut self, away: Duration) {
        self.back_after = Some(Some(away));
        self.time_up = None;
        self.hello();
    }

    fn hello(&mut self) {
        self.out.push(ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            invite: self.invite.clone(),
            game: self.game.tag.clone(),
            name: self.name.clone(),
            face: self.face.clone(),
        });
    }

    /// Messages to send to the host, oldest first.
    pub fn outgoing(&mut self) -> Vec<ClientMessage> {
        std::mem::take(&mut self.out)
    }

    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    /// Play with this deck. Until every player has chosen, it can be
    /// changed by calling this again.
    pub fn choose_deck(&mut self, deck: DeckSubmission) -> Result<(), String> {
        self.choose_deck_with(deck, fair::new_secret())
    }

    /// For tests that need the same match every time.
    #[doc(hidden)]
    pub fn choose_deck_with(&mut self, deck: DeckSubmission, secret: String) -> Result<(), String> {
        if !self.welcomed {
            return Err("there is no seat yet".into());
        }
        if !self.memory.seats.is_empty() {
            return Err("the decks are fixed already".into());
        }
        let format = self.game.format(self.memory.terms.format.as_deref());
        format
            .ok_or("the host picked a format that is not part of the game")?
            .check_deck(&deck)?;
        let opening = Opening { secret, deck };
        self.out.push(ClientMessage::Commit {
            promise: fair::promise(&opening),
        });
        self.opening = Some(opening);
        Ok(())
    }

    /// Do something, chosen on the view shown last.
    pub fn command(&mut self, command: Command) {
        self.send(self.version, command);
    }

    fn send(&mut self, version: usize, command: Command) {
        self.memory.sent.push((version, command.clone()));
        self.notes.push(ClientNote::Sent {
            version,
            command: command.clone(),
        });
        self.out.push(ClientMessage::Command { version, command });
    }

    /// The other player has been gone too long: ask the host to end it.
    pub fn claim(&mut self) {
        self.out.push(ClientMessage::Claim);
    }

    /// Do something, chosen on the view numbered `version`, which newer ones
    /// may have followed since.
    pub fn command_on(&mut self, version: usize, command: Command) -> Result<(), String> {
        if !self.memory.shown.contains_key(&version) {
            return Err("the match has moved on; look again".into());
        }
        self.send(version, command);
        Ok(())
    }

    /// Take in one message from the host.
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Option<Update>, Dishonest> {
        let message = decode::<HostMessage>(bytes, MAX_FROM_HOST)
            .map_err(|e| dishonest(format!("the host's app sent something wrong: {e}")))?;
        let m = &mut self.memory;
        Ok(match message {
            HostMessage::Welcome {
                seat,
                terms,
                host_promise,
            } => {
                let again = self.welcomed;
                if again && (m.seat, &m.terms, &m.host_promise) != (seat, &terms, &host_promise) {
                    return Err(dishonest("the host changed the match after it was agreed"));
                }
                if self.game.format(terms.format.as_deref()).is_none() {
                    return Err(dishonest(
                        "the host picked a format that is not part of the game",
                    ));
                }
                self.welcomed = true;
                m.seat = seat;
                m.terms = terms.clone();
                m.host_promise = host_promise;
                Some(Update::Seated { seat, terms, again })
            }
            HostMessage::Lobby { seats, faces } => Some(Update::Lobby {
                players: seats,
                faces: faces.into_iter().map(|f| self.game.face(f)).collect(),
            }),
            HostMessage::Committed { seats } => {
                self.committed(seats)?;
                None
            }
            HostMessage::View {
                version,
                to_act,
                log_from,
                mut view,
            } => {
                // Nobody's match can begin before they showed their deck.
                if !self.opened || version < self.version {
                    return Err(dishonest("the host showed a match that was not agreed"));
                }
                let Some(Value::Array(log)) = view.get_mut("log") else {
                    return Err(dishonest("the host sent a match without its log"));
                };
                if log_from > self.log.len() {
                    return Err(dishonest("the host left out a part of the log"));
                }
                self.log.truncate(log_from);
                self.log.append(log);
                *log = self.log.clone();
                let digest = verify::digest(&view);
                let first = m.shown.entry(version).or_insert_with(|| digest.clone());
                if *first != digest {
                    return Err(dishonest("the host showed the same moment in two ways"));
                }
                self.notes.push(ClientNote::Shown { version, digest });
                let why = match self.back_after.take() {
                    Some(away) => Some(Why::Away {
                        seconds: away.map(|d| d.as_secs()),
                    }),
                    None => (self.time_up)
                        .is_some_and(|t| self.now + LEEWAY >= t)
                        .then_some(Why::Time),
                };
                if let Some(why) = why.filter(|_| version > self.version) {
                    let excuse = Excuse {
                        from: self.version,
                        to: version,
                        why,
                    };
                    m.excused.push(excuse);
                    self.notes.push(ClientNote::Excused { excuse });
                }
                self.version = version;
                Some(Update::View {
                    version,
                    to_act,
                    view,
                })
            }
            HostMessage::Refused { message } => Some(Update::Refused(message)),
            HostMessage::Connection {
                seat,
                connected,
                claim_in,
            } => Some(Update::Connection {
                seat,
                connected,
                claim_in: Duration::from_millis(claim_in),
            }),
            HostMessage::Clock { left, running } => {
                self.time_up = (left.get(m.seat))
                    .filter(|_| running.contains(&m.seat))
                    .and_then(|ms| self.now.checked_add(Duration::from_millis(*ms)));
                Some(Update::Clock { left, running })
            }
            HostMessage::Finished { disclosure } => {
                let own = self
                    .opening
                    .as_ref()
                    .filter(|_| self.opened)
                    .ok_or_else(|| dishonest("the host ended a match that never began"))?;
                let verdict = verify::check(&self.game, &self.memory, own, &disclosure);
                Some(Update::Finished(verdict, disclosure.ended_by))
            }
            HostMessage::Closed { reason, message } => Some(Update::Closed { reason, message }),
        })
    }

    /// Show the deck and the secret, but only once everyone is bound.
    fn committed(&mut self, seats: Vec<SeatPromise>) -> Result<(), Dishonest> {
        let m = &mut self.memory;
        if !m.seats.is_empty() {
            return if m.seats == seats {
                Ok(())
            } else {
                Err(dishonest("the host changed the players or their decks"))
            };
        }
        let opening = self
            .opening
            .as_ref()
            .ok_or_else(|| dishonest("the host began before everyone had chosen a deck"))?;
        let own = seats.get(m.seat).map(|s| s.promise.as_str());
        if own != Some(fair::promise(opening).as_str()) {
            return Err(dishonest("the host changed your deck"));
        }
        m.seats = seats;
        self.opened = true;
        self.out.push(ClientMessage::Open {
            opening: opening.clone(),
        });
        Ok(())
    }
}
