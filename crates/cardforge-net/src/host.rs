//! The host's side of an online match. It alone runs the rules; players
//! send commands and get back their own view.
//!
//! Everything a connection sends is treated as if a program made for
//! cheating sent it: sizes are limited, commands only work for the sender's
//! own seat and only on cards the sender can see, and nothing a player
//! sends can stop the match for the others.

use crate::clock::Clock;
use crate::fair;
use crate::fresh::Fresh;
use crate::game::{Format, OnlineGame};
use crate::protocol::*;
use cardforge_core::engine::{Command, Game, Status, Viewer};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Duration;

/// Names a connection; the transport picks it.
pub type ConnId = u64;

/// Messages that make no sense before a connection is closed. An honest app
/// sends none; a few are forgiven because they can cross on the way.
const MAX_STRIKES: u32 = 20;

/// A message for one connection.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub to: ConnId,
    pub message: HostMessage,
    /// Close the connection once it is sent.
    pub close: bool,
}

struct SeatState {
    name: String,
    face: Face,
    /// The player's identity, proven by the transport.
    key: String,
    conn: Option<ConnId>,
    /// Since when there is no connection, by the session's time.
    away_since: Duration,
    strikes: u32,
    promise: Option<String>,
    opening: Option<Opening>,
    /// The cards the player's last view showed, which commands may name.
    seen: HashSet<u64>,
    /// The log the player's app has, to send only what is new.
    log: Vec<Value>,
}

enum Stage {
    /// Waiting for players and their promises.
    Lobby,
    /// The promises are fixed; waiting for the openings.
    Opening(Vec<SeatPromise>),
    Playing(Vec<SeatPromise>, Box<Game>),
    /// Called off.
    Closed,
}

pub struct HostSession {
    game: Arc<OnlineGame>,
    terms: Terms,
    invite: String,
    secret: String,
    seats: Vec<Option<SeatState>>,
    stage: Stage,
    fresh: Fresh,
    clock: Option<Clock>,
    /// How long the session has run, as told by [`HostSession::tick`].
    now: Duration,
    ended_by: Option<EndedBy>,
    notes: Vec<HostNote>,
    out: Vec<Outgoing>,
}

/// What the host has to keep to go on with a match after its app was
/// closed: this once, and every [`HostNote`] after it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostHeader {
    pub game: GameTag,
    pub terms: Terms,
    pub invite: String,
    pub secret: String,
    pub seats: Vec<SeatPromise>,
    pub openings: Vec<Opening>,
    /// How the players look, by seat.
    #[serde(default)]
    pub faces: Vec<Face>,
}

/// A command of the match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostNote {
    pub player: usize,
    pub command: Command,
    /// The time every player had left, with a time limit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_by: Option<EndedBy>,
}

impl HostSession {
    /// Open a lobby. `invite` is the secret players need to get in; an
    /// error means the game has no such format.
    pub fn new(game: Arc<OnlineGame>, terms: Terms, invite: String) -> Result<Self, String> {
        let players = game
            .format(terms.format.as_deref())
            .ok_or("that format is not part of the game")?
            .def
            .rules
            .players as usize;
        Ok(HostSession {
            game,
            terms: terms.sensible(),
            invite,
            secret: fair::new_secret(),
            seats: (0..players).map(|_| None).collect(),
            stage: Stage::Lobby,
            fresh: Fresh::new(players),
            clock: None,
            now: Duration::ZERO,
            ended_by: None,
            notes: vec![],
            out: vec![],
        })
    }

    /// Go on with a match from what was kept of it. Every player is away
    /// until they say hello again.
    pub fn restore(
        game: Arc<OnlineGame>,
        kept: HostHeader,
        notes: Vec<HostNote>,
    ) -> Result<Self, String> {
        if game.tag != kept.game {
            return Err(
                "this game, or Homebrew Player, was changed since; the match can't go on".into(),
            );
        }
        let mut host = HostSession::new(game, kept.terms, kept.invite)?;
        let damaged = || "the saved match is damaged".to_string();
        if kept.seats.len() != host.seats.len() || kept.openings.len() != host.seats.len() {
            return Err(damaged());
        }
        host.secret = kept.secret;
        host.seats = (kept.seats.iter().zip(&kept.openings).enumerate())
            .map(|(i, (s, opening))| {
                Some(SeatState {
                    name: s.name.clone(),
                    face: kept.faces.get(i).cloned().unwrap_or_default(),
                    key: s.key.clone(),
                    conn: None,
                    away_since: Duration::ZERO,
                    strikes: 0,
                    promise: Some(s.promise.clone()),
                    opening: Some(opening.clone()),
                    seen: HashSet::new(),
                    log: vec![],
                })
            })
            .collect();
        host.stage = Stage::Opening(kept.seats);
        host.start(kept.openings);
        for n in notes {
            let Stage::Playing(_, game) = &mut host.stage else {
                return Err(damaged());
            };
            host.fresh.before(game);
            catch_unwind(AssertUnwindSafe(|| game.apply(n.player, n.command)))
                .map_err(|_| damaged())?
                .map_err(|_| damaged())?;
            host.fresh.after(game, n.player);
            if let Some(clock) = &mut host.clock {
                clock.moved(game, None);
                clock.restore(&n.left);
            }
            host.ended_by = n.ended_by;
        }
        host.out.clear();
        match host.stage {
            Stage::Playing(..) => Ok(host),
            _ => Err(damaged()),
        }
    }

    /// What to keep first, once the match has begun.
    pub fn header(&self) -> Option<HostHeader> {
        let Stage::Playing(seats, _) = &self.stage else {
            return None;
        };
        Some(HostHeader {
            game: self.game.tag.clone(),
            terms: self.terms.clone(),
            invite: self.invite.clone(),
            secret: self.secret.clone(),
            seats: seats.clone(),
            openings: self.openings()?,
            faces: self.faces(),
        })
    }

    /// What to keep since the last call. It has to be safe before the
    /// messages made with it are sent, or players could see more of the
    /// match than the host remembers.
    pub fn take_notes(&mut self) -> Vec<HostNote> {
        std::mem::take(&mut self.notes)
    }

    /// Tell the session how long it has run. With a time limit it has to be
    /// called about every second.
    pub fn tick(&mut self, now: Duration) -> Vec<Outgoing> {
        let passed = now.saturating_sub(self.now);
        self.now = now;
        let someone_away = self.seats.iter().flatten().any(|s| s.conn.is_none());
        if !someone_away && !self.is_over() {
            let late = self.clock.as_mut().map(|c| c.pass(passed));
            for seat in late.unwrap_or_default() {
                self.out_of_time(seat);
            }
        }
        std::mem::take(&mut self.out)
    }

    /// For tests that need the same match every time.
    #[doc(hidden)]
    pub fn use_secret(&mut self, secret: String) {
        self.secret = secret;
    }

    fn format(&self) -> &Format {
        self.game
            .format(self.terms.format.as_deref())
            .expect("checked in new")
    }

    /// The running or finished match, with everything hidden in it: for
    /// saving it, never for a screen.
    pub fn game(&self) -> Option<&Game> {
        match &self.stage {
            Stage::Playing(_, g) => Some(g),
            _ => None,
        }
    }

    pub fn is_over(&self) -> bool {
        match &self.stage {
            Stage::Playing(_, g) => g.state().status != Status::Playing,
            Stage::Closed => true,
            _ => false,
        }
    }

    /// Handle one message from connection `conn`, whose player the
    /// transport knows as `key`.
    pub fn receive(&mut self, conn: ConnId, key: &str, bytes: &[u8]) -> Vec<Outgoing> {
        match decode::<ClientMessage>(bytes, MAX_FROM_CLIENT) {
            Ok(m) => self.handle(conn, key, m),
            Err(e) => {
                tracing::warn!(conn, error = %e, "unreadable message");
                self.strike(conn);
            }
        }
        std::mem::take(&mut self.out)
    }

    /// The connection is gone.
    pub fn disconnected(&mut self, conn: ConnId) -> Vec<Outgoing> {
        if let Some(seat) = self.seat_of(conn) {
            self.leave(seat);
        }
        std::mem::take(&mut self.out)
    }

    /// The host stops: a lobby is called off, and a match goes on when the
    /// host is back.
    pub fn end(&mut self) -> Vec<Outgoing> {
        if self.is_over() {
        } else if matches!(self.stage, Stage::Playing(..)) {
            for conn in self.conns() {
                self.turn_away(
                    conn,
                    CloseReason::Paused,
                    "the host left. The match is saved and can go on when they are back",
                );
            }
        } else {
            self.call_off(CloseReason::PlayerLeft, "the host closed the match");
        }
        std::mem::take(&mut self.out)
    }

    fn handle(&mut self, conn: ConnId, key: &str, message: ClientMessage) {
        let seat = self.seat_of(conn);
        match (message, seat) {
            (
                ClientMessage::Hello {
                    protocol,
                    invite,
                    game,
                    name,
                    face,
                },
                None,
            ) => {
                // Before anything about the match is told.
                if invite != self.invite {
                    return self.turn_away(
                        conn,
                        CloseReason::Invite,
                        "this invite code is not valid any more; ask the host for a new one",
                    );
                }
                self.hello(conn, key, protocol, &game, &name, face)
            }
            (ClientMessage::Commit { promise }, Some(seat)) => self.commit(conn, seat, promise),
            (ClientMessage::Open { opening }, Some(seat)) => self.open(conn, seat, opening),
            (ClientMessage::Command { version, command }, Some(seat)) => {
                self.command(conn, seat, version, command)
            }
            (ClientMessage::Claim, Some(seat)) => self.claim(conn, seat),
            _ => self.strike(conn),
        }
    }

    // ------------------------------------------------------------- lobby

    fn hello(
        &mut self,
        conn: ConnId,
        key: &str,
        protocol: u32,
        game: &GameTag,
        name: &str,
        face: Face,
    ) {
        if protocol != PROTOCOL_VERSION {
            return self.turn_away(
                conn,
                CloseReason::Version,
                "the two copies of Homebrew Player are different versions; update both",
            );
        }
        let name = clean_name(name);
        if let Some(why) = self.game.mismatch(game, &name) {
            return self.turn_away(conn, CloseReason::Version, &why);
        }
        let face = self.game.face(face);
        let taken = self
            .seats
            .iter()
            .position(|s| s.as_ref().is_some_and(|s| s.key == key));
        let seat = match (&self.stage, taken) {
            (Stage::Closed, _) => {
                return self.turn_away(conn, CloseReason::Failed, "this match was called off")
            }
            (Stage::Playing(..), Some(seat)) => {
                // Back again. An old connection that still looks alive goes.
                let s = self.seats[seat].as_mut().expect("the seat is taken");
                s.strikes = 0;
                s.log.clear();
                s.face = face;
                if let Some(old) = s.conn.replace(conn) {
                    self.turn_away(
                        old,
                        CloseReason::Full,
                        "you joined this match from somewhere else",
                    );
                }
                return self.welcome_back(conn, seat);
            }
            (_, Some(_)) => {
                return self.turn_away(conn, CloseReason::Full, "you are already in this match")
            }
            (Stage::Lobby, None) => self.seats.iter().position(|s| s.is_none()),
            _ => None,
        };
        let Some(seat) = seat else {
            return self.turn_away(conn, CloseReason::Full, "this match is full");
        };
        self.seats[seat] = Some(SeatState {
            name,
            face,
            key: key.to_string(),
            conn: Some(conn),
            away_since: Duration::ZERO,
            strikes: 0,
            promise: None,
            opening: None,
            seen: HashSet::new(),
            log: vec![],
        });
        self.welcome(conn, seat);
        self.tell_lobby();
    }

    fn welcome(&mut self, conn: ConnId, seat: usize) {
        let message = HostMessage::Welcome {
            seat,
            terms: self.terms.clone(),
            host_promise: fair::host_promise(&self.secret),
        };
        self.send(conn, message);
    }

    fn welcome_back(&mut self, conn: ConnId, seat: usize) {
        self.welcome(conn, seat);
        if let Stage::Playing(promises, _) = &self.stage {
            let seats = promises.clone();
            self.send(conn, HostMessage::Committed { seats });
        }
        self.tell_lobby();
        self.show(seat);
        if self.is_over() {
            self.disclose(conn);
        } else {
            self.tell_connection(seat);
            for other in 0..self.seats.len() {
                if other != seat && self.gone_for(other).is_some() {
                    let message = self.connection(other);
                    self.send(conn, message);
                }
            }
            self.tell_clock();
        }
    }

    /// How long a seat has been without its player.
    fn gone_for(&self, seat: usize) -> Option<Duration> {
        let s = self.seats[seat].as_ref()?;
        s.conn
            .is_none()
            .then(|| self.now.saturating_sub(s.away_since))
    }

    fn connection(&self, seat: usize) -> HostMessage {
        let gone = self.gone_for(seat);
        let wait = Duration::from_secs(self.terms.wait.into());
        HostMessage::Connection {
            seat,
            connected: gone.is_none(),
            claim_in: gone.map_or(0, |g| wait.saturating_sub(g).as_millis() as u64),
        }
    }

    fn tell_connection(&mut self, seat: usize) {
        self.tell_others(seat, self.connection(seat));
    }

    fn tell_clock(&mut self) {
        let Some(clock) = &self.clock else { return };
        let still = self.is_over() || self.seats.iter().flatten().any(|s| s.conn.is_none());
        self.tell_all(HostMessage::Clock {
            left: clock.left_ms(),
            running: if still { vec![] } else { clock.running() },
        });
    }

    fn tell_lobby(&mut self) {
        let seats = self
            .seats
            .iter()
            .map(|s| s.as_ref().map(|s| s.name.clone()))
            .collect();
        let faces = self.faces();
        self.tell_all(HostMessage::Lobby { seats, faces });
    }

    fn faces(&self) -> Vec<Face> {
        let face = |s: &Option<SeatState>| s.as_ref().map(|s| s.face.clone());
        let seats = self.seats.iter();
        seats.map(|s| face(s).unwrap_or_default()).collect()
    }

    fn commit(&mut self, conn: ConnId, seat: usize, promise: String) {
        if !matches!(self.stage, Stage::Lobby) || !fair::is_secret(&promise) {
            return self.strike(conn);
        }
        if let Some(s) = &mut self.seats[seat] {
            s.promise = Some(promise);
        }
        let promises: Option<Vec<SeatPromise>> = self
            .seats
            .iter()
            .map(|s| {
                let s = s.as_ref()?;
                Some(SeatPromise {
                    name: s.name.clone(),
                    key: s.key.clone(),
                    promise: s.promise.clone()?,
                })
            })
            .collect();
        if let Some(seats) = promises {
            self.stage = Stage::Opening(seats.clone());
            self.tell_all(HostMessage::Committed { seats });
        }
    }

    fn open(&mut self, conn: ConnId, seat: usize, opening: Opening) {
        let Stage::Opening(promises) = &self.stage else {
            return self.strike(conn);
        };
        let already = self.seats[seat]
            .as_ref()
            .is_some_and(|s| s.opening.is_some());
        if already
            || !fair::is_secret(&opening.secret)
            || fair::promise(&opening) != promises[seat].promise
        {
            return self.call_off(
                CloseReason::Misbehaved,
                &format!(
                    "{} did not keep to the deck they chose",
                    promises[seat].name
                ),
            );
        }
        if let Err(why) = self.format().check_deck(&opening.deck) {
            let text = format!("{}'s deck can't be used: {why}", promises[seat].name);
            return self.call_off(CloseReason::Deck, &text);
        }
        if let Some(s) = &mut self.seats[seat] {
            s.opening = Some(opening);
        }
        if let Some(openings) = self.openings() {
            self.start(openings);
        }
    }

    fn openings(&self) -> Option<Vec<Opening>> {
        self.seats
            .iter()
            .map(|s| s.as_ref()?.opening.clone())
            .collect()
    }

    fn start(&mut self, openings: Vec<Opening>) {
        let Stage::Opening(promises) = &self.stage else {
            return;
        };
        let promises = promises.clone();
        let def = self.format().def.clone();
        let setup = fair::match_setup(&def.rules, &self.terms, &self.secret, &promises, &openings);
        let started = catch_unwind(AssertUnwindSafe(|| Game::new(def, setup)));
        match started {
            Ok(Ok(mut game)) => {
                game.set_package_hash(&self.game.tag.package_hash);
                self.clock = self.terms.time_limit.map(|limit| {
                    let mut clock = Clock::new(limit, promises.len());
                    clock.moved(&game, None);
                    clock
                });
                self.stage = Stage::Playing(promises, Box::new(game));
                self.show_all();
                self.tell_clock();
            }
            Ok(Err(e)) => self.call_off(CloseReason::Failed, &e.to_string()),
            Err(_) => self.call_off(CloseReason::Failed, "the match could not be started"),
        }
    }

    // ------------------------------------------------------------- match

    fn command(&mut self, conn: ConnId, seat: usize, version: usize, command: Command) {
        let Stage::Playing(_, game) = &mut self.stage else {
            return self.strike(conn);
        };
        let Some(s) = &mut self.seats[seat] else {
            return;
        };
        // Developer commands change the match at will, and only the host
        // says when a player's time is up.
        if command.is_developer() || command == Command::TimeOut {
            return self.strike(conn);
        }
        let now = game.record().commands.len();
        if game.state().status != Status::Playing {
            return self.refuse(conn, "the match is over");
        }
        if version > now {
            return self.strike(conn);
        }
        // A late click must not do something on a board the player has not
        // seen.
        if !self.fresh.allows(seat, version, &command) {
            return self.refuse(conn, "the match has moved on; look again");
        }
        // Without this, the engine's different answers about a card the
        // player may not see would tell something about it.
        if !names_only(&command, &s.seen) {
            return self.refuse(conn, "you can't do that with this card");
        }
        if let Err(why) = self.apply(seat, command, None, true) {
            self.refuse(conn, &why);
        }
    }

    /// Do `command` for `seat`, whose player sent it (`own`) or whose time
    /// or absence made the host do it.
    fn apply(
        &mut self,
        seat: usize,
        command: Command,
        ended_by: Option<EndedBy>,
        own: bool,
    ) -> Result<(), String> {
        let Stage::Playing(_, game) = &mut self.stage else {
            return Err("there is no match".into());
        };
        self.fresh.before(game);
        // A command works on a copy of the match, so a crash in one leaves
        // the match as it was.
        match catch_unwind(AssertUnwindSafe(|| game.apply(seat, command.clone()))) {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return Err(e.to_string()),
            Err(_) => {
                tracing::error!(seat, "a command crashed the rules engine");
                return Err("that did not work".into());
            }
        }
        self.fresh.after(game, seat);
        if let Some(clock) = &mut self.clock {
            clock.moved(game, own.then_some(seat));
        }
        self.ended_by = ended_by;
        self.notes.push(HostNote {
            player: seat,
            command,
            left: self.clock.as_ref().map(Clock::left_ms).unwrap_or_default(),
            ended_by,
        });
        self.show_all();
        self.tell_clock();
        if self.is_over() {
            for conn in self.conns() {
                self.disclose(conn);
            }
        }
        Ok(())
    }

    /// The other player waited as long as agreed for whoever is gone.
    fn claim(&mut self, conn: ConnId, seat: usize) {
        if !matches!(self.stage, Stage::Playing(..)) || self.is_over() {
            return self.refuse(conn, "the match is over");
        }
        let wait = Duration::from_secs(self.terms.wait.into());
        let gone: Vec<usize> = (0..self.seats.len())
            .filter(|p| *p != seat && self.gone_for(*p).is_some_and(|g| g >= wait))
            .collect();
        if gone.is_empty() {
            return self.refuse(conn, "the other player can still come back");
        }
        for p in gone {
            let _ = self.apply(p, Command::Concede, Some(EndedBy::Away), false);
        }
    }

    /// Do what a player whose time ran out leaves undone.
    fn out_of_time(&mut self, seat: usize) {
        let lost = self.clock.as_mut().is_some_and(|c| c.missed(seat));
        if !lost {
            // The first of these the rules allow now.
            let mut ways = vec![
                Command::TimeOut,
                Command::Pass,
                Command::EndTurn,
                Command::NextPhase,
            ];
            ways.extend(self.last_in_hand(seat));
            for command in ways {
                if self.apply(seat, command, None, false).is_ok() {
                    return;
                }
            }
        }
        let _ = self.apply(seat, Command::Concede, Some(EndedBy::Time), false);
    }

    /// Too many cards in hand at the end of a turn: the last one goes.
    fn last_in_hand(&self, seat: usize) -> Option<Command> {
        let Stage::Playing(_, game) = &self.stage else {
            return None;
        };
        let view = serde_json::to_value(game.view(Viewer::Player(seat)).ok()?).ok()?;
        let hand = (view["zones"].as_array()?.iter())
            .find(|z| z["role"] == "hand" && z["owner"].as_u64() == Some(seat as u64))?;
        let last = hand["cards"].as_array()?.last()?["instance"].as_u64()?;
        Some(Command::Discard {
            instance: last.try_into().ok()?,
        })
    }

    fn show_all(&mut self) {
        for seat in 0..self.seats.len() {
            self.show(seat);
        }
    }

    /// Send a player their view.
    fn show(&mut self, seat: usize) {
        let Stage::Playing(_, game) = &self.stage else {
            return;
        };
        let Some(s) = &mut self.seats[seat] else {
            return;
        };
        let Some(conn) = s.conn else { return };
        let mut view = match game.view(Viewer::Player(seat)) {
            Ok(v) => serde_json::to_value(v).expect("a view is plain data"),
            Err(e) => {
                tracing::error!(seat, error = %e, "no view");
                return;
            }
        };
        s.seen = cards_in(&view);
        // Mostly lines are added, but one can lose a card's name later.
        let log_from = match view.get_mut("log") {
            Some(Value::Array(log)) => {
                let same = |(a, b): &(&Value, &Value)| a == b;
                let kept = s.log.iter().zip(log.iter()).take_while(same).count();
                let new = log.split_off(kept);
                s.log.truncate(kept);
                s.log.extend(new.iter().cloned());
                *log = new;
                kept
            }
            _ => 0,
        };
        let message = HostMessage::View {
            log_from,
            version: game.record().commands.len(),
            to_act: game.to_act(),
            view,
        };
        self.send(conn, message);
    }

    /// The match is over: show a player everything, to check it.
    fn disclose(&mut self, conn: ConnId) {
        let (Stage::Playing(_, game), Some(openings)) = (&self.stage, self.openings()) else {
            return;
        };
        let disclosure = Disclosure {
            host_secret: self.secret.clone(),
            openings,
            commands: game.record().commands.clone(),
            ended_by: self.ended_by,
        };
        self.send(conn, HostMessage::Finished { disclosure });
    }

    // ------------------------------------------------------- connections

    fn seat_of(&self, conn: ConnId) -> Option<usize> {
        self.seats
            .iter()
            .position(|s| s.as_ref().is_some_and(|s| s.conn == Some(conn)))
    }

    fn conns(&self) -> Vec<ConnId> {
        self.seats.iter().flatten().filter_map(|s| s.conn).collect()
    }

    fn leave(&mut self, seat: usize) {
        match &self.stage {
            Stage::Lobby => {
                self.seats[seat] = None;
                self.tell_lobby();
            }
            Stage::Opening(_) => {
                let name = self.seats[seat].take().map(|s| s.name).unwrap_or_default();
                self.call_off(
                    CloseReason::PlayerLeft,
                    &format!("{name} left before the match began"),
                );
            }
            Stage::Playing(..) => {
                if let Some(s) = &mut self.seats[seat] {
                    s.conn = None;
                    s.away_since = self.now;
                }
                self.tell_connection(seat);
                self.tell_clock();
            }
            Stage::Closed => {}
        }
    }

    fn call_off(&mut self, reason: CloseReason, why: &str) {
        for conn in self.conns() {
            self.turn_away(conn, reason, why);
        }
        self.stage = Stage::Closed;
        self.seats.iter_mut().for_each(|s| *s = None);
    }

    /// Something no honest app sends.
    fn strike(&mut self, conn: ConnId) {
        let Some(seat) = self.seat_of(conn) else {
            return self.turn_away(conn, CloseReason::Misbehaved, "that was not expected");
        };
        let Some(s) = &mut self.seats[seat] else {
            return;
        };
        s.strikes += 1;
        if s.strikes < MAX_STRIKES {
            return self.refuse(conn, "that was not expected");
        }
        s.strikes = 0;
        self.turn_away(conn, CloseReason::Misbehaved, "too many bad messages");
        self.leave(seat);
    }

    fn refuse(&mut self, conn: ConnId, why: &str) {
        let message = why.to_string();
        self.send(conn, HostMessage::Refused { message });
    }

    fn turn_away(&mut self, to: ConnId, reason: CloseReason, why: &str) {
        self.out.push(Outgoing {
            to,
            message: HostMessage::Closed {
                reason,
                message: why.to_string(),
            },
            close: true,
        });
    }

    fn send(&mut self, to: ConnId, message: HostMessage) {
        self.out.push(Outgoing {
            to,
            message,
            close: false,
        });
    }

    fn tell_all(&mut self, message: HostMessage) {
        for conn in self.conns() {
            self.send(conn, message.clone());
        }
    }

    fn tell_others(&mut self, seat: usize, message: HostMessage) {
        for conn in self.conns() {
            if self.seat_of(conn) != Some(seat) {
                self.send(conn, message.clone());
            }
        }
    }
}

/// A name fit to show: one line, no invisible characters, not too long.
pub(crate) fn clean_name(name: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let name: String = name.chars().filter(|c| !hidden(*c)).collect();
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    if name.is_empty() {
        "Player".into()
    } else {
        name
    }
}

/// Every card number a view shows. The log is left out: it keeps the
/// numbers of cards that have since gone where the player cannot see.
fn cards_in(view: &Value) -> HashSet<u64> {
    fn walk(v: &Value, out: &mut HashSet<u64>) {
        match v {
            Value::Array(list) => list.iter().for_each(|x| walk(x, out)),
            Value::Object(map) => {
                out.extend(map.get("instance").and_then(Value::as_u64));
                map.values().for_each(|x| walk(x, out));
            }
            _ => {}
        }
    }
    let mut out = HashSet::new();
    let parts = view.as_object().into_iter().flatten();
    for (_, part) in parts.filter(|(key, _)| *key != "log") {
        walk(part, &mut out);
    }
    out
}

/// Whether the command only names cards in `seen`.
fn names_only(command: &Command, seen: &HashSet<u64>) -> bool {
    let ok = |id: &u32| seen.contains(&u64::from(*id));
    match command {
        Command::PlayCard {
            instance,
            onto,
            payment,
            materials,
            ..
        } => {
            ok(instance)
                && onto.iter().all(ok)
                && payment.iter().all(ok)
                && materials.iter().all(ok)
        }
        Command::Activate {
            instance, payment, ..
        } => ok(instance) && payment.iter().all(ok),
        Command::TakeBack { instance }
        | Command::Reveal { instance }
        | Command::Buy { instance }
        | Command::Discard { instance } => ok(instance),
        Command::Attack { instance, target } => {
            ok(instance)
                && match target {
                    Some(cardforge_core::engine::TargetValue::Card { instance }) => ok(instance),
                    _ => true,
                }
        }
        Command::Block { instance, attacker } => ok(instance) && attacker.iter().all(ok),
        Command::SplitDamage { attacker, .. } => ok(attacker),
        Command::NextPhase
        | Command::EndTurn
        | Command::HandOver { .. }
        | Command::Pass
        | Command::DrawCard
        | Command::FightOn
        | Command::Choose { .. }
        | Command::TimeOut
        | Command::Concede => true,
        // Refused before they get here.
        Command::Draw { .. }
        | Command::MoveCard { .. }
        | Command::Shuffle { .. }
        | Command::AdjustResource { .. }
        | Command::AdjustPool { .. }
        | Command::SetCardState { .. }
        | Command::SetState { .. }
        | Command::SetValue { .. } => false,
    }
}
