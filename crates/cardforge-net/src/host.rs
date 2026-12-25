//! The host's side of an online match. It alone runs the rules; players
//! send commands and get back their own view.
//!
//! Everything a connection sends is treated as if a program made for
//! cheating sent it: sizes are limited, commands only work for the sender's
//! own seat and only on cards the sender can see, and nothing a player
//! sends can stop the match for the others.

use crate::fair;
use crate::fresh::Fresh;
use crate::game::{Format, OnlineGame};
use crate::protocol::*;
use cardforge_core::engine::{Command, Game, Status, Viewer};
use serde_json::Value;
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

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
    /// The player's identity, proven by the transport.
    key: String,
    conn: Option<ConnId>,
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
    out: Vec<Outgoing>,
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
            terms,
            invite,
            secret: fair::new_secret(),
            seats: (0..players).map(|_| None).collect(),
            stage: Stage::Lobby,
            fresh: Fresh::new(players),
            out: vec![],
        })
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

    /// The host stops: nobody waits for a match that will not go on.
    pub fn end(&mut self) -> Vec<Outgoing> {
        if !self.is_over() {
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
                },
                None,
            ) => self.hello(conn, key, protocol, &invite, &game, &name),
            (ClientMessage::Commit { promise }, Some(seat)) => self.commit(conn, seat, promise),
            (ClientMessage::Open { opening }, Some(seat)) => self.open(conn, seat, opening),
            (ClientMessage::Command { version, command }, Some(seat)) => {
                self.command(conn, seat, version, command)
            }
            _ => self.strike(conn),
        }
    }

    // ------------------------------------------------------------- lobby

    fn hello(
        &mut self,
        conn: ConnId,
        key: &str,
        protocol: u32,
        invite: &str,
        game: &GameTag,
        name: &str,
    ) {
        // Before anything about the match is told.
        if invite != self.invite {
            return self.turn_away(
                conn,
                CloseReason::Invite,
                "this invite code is not valid any more; ask the host for a new one",
            );
        }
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
                s.log.clear();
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
            key: key.to_string(),
            conn: Some(conn),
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
        self.show(seat);
        if self.is_over() {
            self.disclose(conn);
        } else {
            self.tell_others(
                seat,
                HostMessage::Connection {
                    seat,
                    connected: true,
                },
            );
        }
    }

    fn tell_lobby(&mut self) {
        let seats = self
            .seats
            .iter()
            .map(|s| s.as_ref().map(|s| s.name.clone()))
            .collect();
        self.tell_all(HostMessage::Lobby { seats });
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
                self.stage = Stage::Playing(promises, Box::new(game));
                self.show_all();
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
        self.fresh.before(game);
        // A command works on a copy of the match, so a crash in one leaves
        // the match as it was.
        match catch_unwind(AssertUnwindSafe(|| game.apply(seat, command))) {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return self.refuse(conn, &e.to_string()),
            Err(_) => {
                tracing::error!(seat, "a command crashed the rules engine");
                return self.refuse(conn, "that did not work");
            }
        }
        self.fresh.after(game, seat);
        self.show_all();
        if self.is_over() {
            for conn in self.conns() {
                self.disclose(conn);
            }
        }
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
                }
                self.tell_others(
                    seat,
                    HostMessage::Connection {
                        seat,
                        connected: false,
                    },
                );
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
