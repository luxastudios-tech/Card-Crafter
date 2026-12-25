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
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Something new for the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// The player has a seat.
    Seated {
        seat: usize,
        terms: Terms,
    },
    /// Who sits where.
    Lobby(Vec<Option<String>>),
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
    },
    /// The match is over, and whether the host played fair.
    Finished(Verdict),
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
}

pub struct ClientSession {
    game: Arc<OnlineGame>,
    name: String,
    invite: String,
    welcomed: bool,
    opening: Option<Opening>,
    opened: bool,
    memory: Memory,
    version: usize,
    /// The match log so far; views bring only what is new.
    log: Vec<Value>,
    out: Vec<ClientMessage>,
}

impl ClientSession {
    /// Join a match; send what [`ClientSession::outgoing`] gives.
    pub fn new(game: Arc<OnlineGame>, name: &str, invite: &str) -> ClientSession {
        let mut c = ClientSession {
            game,
            name: name.to_string(),
            invite: invite.to_string(),
            welcomed: false,
            opening: None,
            opened: false,
            memory: Memory::default(),
            version: 0,
            log: vec![],
            out: vec![],
        };
        c.reconnected();
        c
    }

    /// There is a new connection to the same host.
    pub fn reconnected(&mut self) {
        self.out.push(ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            invite: self.invite.clone(),
            game: self.game.tag.clone(),
            name: self.name.clone(),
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
        self.memory.sent.push((self.version, command.clone()));
        self.out.push(ClientMessage::Command {
            version: self.version,
            command,
        });
    }

    /// Do something, chosen on the view numbered `version`, which newer ones
    /// may have followed since.
    pub fn command_on(&mut self, version: usize, command: Command) -> Result<(), String> {
        if !self.memory.shown.contains_key(&version) {
            return Err("the match has moved on; look again".into());
        }
        self.memory.sent.push((version, command.clone()));
        self.out.push(ClientMessage::Command { version, command });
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
                Some(Update::Seated { seat, terms })
            }
            HostMessage::Lobby { seats } => Some(Update::Lobby(seats)),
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
                self.version = version;
                Some(Update::View {
                    version,
                    to_act,
                    view,
                })
            }
            HostMessage::Refused { message } => Some(Update::Refused(message)),
            HostMessage::Connection { seat, connected } => {
                Some(Update::Connection { seat, connected })
            }
            HostMessage::Finished { disclosure } => {
                let own = self
                    .opening
                    .as_ref()
                    .filter(|_| self.opened)
                    .ok_or_else(|| dishonest("the host ended a match that never began"))?;
                Some(Update::Finished(verify::check(
                    &self.game,
                    &self.memory,
                    own,
                    &disclosure,
                )))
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
