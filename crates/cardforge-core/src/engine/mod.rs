//! The game engine: runs a match of a creator-defined game.
//!
//! The engine is data in, data out. A caller (the test bench, later the game
//! table or a network server) sends a [`Command`] for a player; the engine
//! checks it, applies it and returns the [`Event`]s that happened. Players
//! only ever see a [`view`] of the state, filtered by zone visibility, so
//! hidden information is enforced here rather than in the interface.
//!
//! A match is fully described by its game definition, its [`MatchSetup`]
//! (decks and seed) and the list of accepted commands, so it can be replayed
//! exactly. Nothing in this module knows about a particular game: zones,
//! phases, resources, costs and win conditions all come from the project.

mod def;
mod play;
mod rng;
mod types;
pub mod view;

pub use def::{GameDef, NamedResource};
pub use play::PlayPlan;
pub use types::*;
pub use view::{MatchView, Viewer};

use crate::setup::model::{WinCondition, ZoneRole};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Most cards a single command may move through state checks, as a guard
/// against rules that keep moving the same cards.
const MAX_STATE_CHECK_ROUNDS: usize = 100;
/// Most cards a player can start with in their deck.
pub const MAX_DECK_CARDS: usize = 2_000;

/// How a match starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchSetup {
    /// Seeds every shuffle and random choice. The same seed and commands
    /// always give the same match.
    pub seed: u64,
    /// Card ids per player, one entry per copy.
    pub decks: Vec<Vec<String>>,
    /// Who goes first; `None` follows the rules (random, or player 1 when
    /// the rules say the players choose).
    #[serde(default)]
    pub first_player: Option<usize>,
    /// Hotseat testing: allows developer commands and the all-seeing view.
    #[serde(default)]
    pub developer_mode: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedCommand {
    pub player: usize,
    pub command: Command,
}

/// Everything needed to replay a match on the same game definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchRecord {
    pub setup: MatchSetup,
    pub commands: Vec<RecordedCommand>,
}

pub struct Game {
    def: Arc<GameDef>,
    state: MatchState,
    record: MatchRecord,
}

impl Game {
    /// Start a match: build the zones, shuffle each deck, set starting
    /// resources, draw starting hands and begin the first turn.
    pub fn new(def: Arc<GameDef>, setup: MatchSetup) -> Result<Game, EngineError> {
        let players = def.rules.players as usize;
        if setup.decks.len() != players {
            return Err(EngineError::Setup(format!("this game is for {players} players, but {} decks were given", setup.decks.len())));
        }
        for (p, deck) in setup.decks.iter().enumerate() {
            if deck.len() > MAX_DECK_CARDS {
                return Err(EngineError::Setup(format!("player {}'s deck has more than {MAX_DECK_CARDS} cards", p + 1)));
            }
            for id in deck {
                let card = def
                    .cards
                    .get(id)
                    .ok_or_else(|| EngineError::Setup(format!("player {}'s deck names a card that does not exist ({id})", p + 1)))?;
                if !def.card_types.contains_key(&card.card_type_id) {
                    return Err(EngineError::Setup(format!("card \"{}\" has a card type that no longer exists", card.name)));
                }
            }
        }
        if let Some(f) = setup.first_player {
            if f >= players {
                return Err(EngineError::Setup(format!("there is no player {}", f + 1)));
            }
        }

        let mut zones = vec![];
        for z in &def.rules.zones {
            if z.shared {
                zones.push(ZoneState { zone_id: z.id.clone(), owner: None, cards: vec![] });
            } else {
                for p in 0..players {
                    zones.push(ZoneState { zone_id: z.id.clone(), owner: Some(p), cards: vec![] });
                }
            }
        }
        let state = MatchState {
            players: (0..players)
                .map(|index| PlayerState {
                    index,
                    resources: def.resources.iter().map(|r| (r.id.clone(), clamp(&r.data, r.data.starting_value))).collect(),
                    pools: def.elements.iter().map(|(id, _)| (id.clone(), 0)).collect(),
                    outcome: None,
                })
                .collect(),
            zones,
            instances: BTreeMap::new(),
            next_instance: 1,
            turn: 0,
            active_player: 0,
            first_player: 0,
            phase: 0,
            status: Status::Playing,
            developer_mode: setup.developer_mode,
            rng: rng::seed(setup.seed),
            log: vec![],
        };
        let mut game = Game { def, state, record: MatchRecord { setup: setup.clone(), commands: vec![] } };
        game.start(&setup)?;
        Ok(game)
    }

    /// Rebuild a match from its record. Fails if any command is refused,
    /// which means the definition or the engine changed since it was played.
    pub fn replay(def: Arc<GameDef>, record: &MatchRecord) -> Result<Game, EngineError> {
        let mut g = Game::new(def, record.setup.clone())?;
        for (index, c) in record.commands.iter().enumerate() {
            g.apply(c.player, c.command.clone()).map_err(|e| EngineError::Replay { index, message: e.to_string() })?;
        }
        Ok(g)
    }

    pub fn def(&self) -> &GameDef {
        &self.def
    }

    /// The full state, including hidden cards. Do not show it to players.
    pub fn state(&self) -> &MatchState {
        &self.state
    }

    pub fn record(&self) -> &MatchRecord {
        &self.record
    }

    /// SHA-256 of the full state; equal hashes mean identical matches.
    pub fn state_hash(&self) -> String {
        let bytes = serde_json::to_vec(&self.state).unwrap_or_default();
        hex::encode(Sha256::digest(bytes))
    }

    /// What `viewer` may see. The developer view needs a developer match.
    pub fn view(&self, viewer: Viewer) -> Result<MatchView, EngineError> {
        if viewer == Viewer::Developer && !self.state.developer_mode {
            return Err(EngineError::DeveloperOnly);
        }
        if let Viewer::Player(p) = viewer {
            if p >= self.state.players.len() {
                return Err(EngineError::Invalid(format!("there is no player {}", p + 1)));
            }
        }
        Ok(view::build(&self.def, &self.state, viewer))
    }

    /// Check whether `player` could play a card now, without playing it.
    pub fn check_play(&self, player: usize, instance: InstanceId, zone: Option<&str>) -> Result<PlayPlan, EngineError> {
        let mut scratch = Runner { def: &self.def, s: self.state.clone(), events: vec![] };
        scratch.plan_play(player, instance, zone)
    }

    /// Apply a command for `player`. On error nothing changes. Accepted
    /// commands are added to the match record.
    pub fn apply(&mut self, player: usize, command: Command) -> Result<Vec<Event>, EngineError> {
        if self.state.status != Status::Playing {
            return Err(EngineError::MatchOver);
        }
        if player >= self.state.players.len() {
            return Err(EngineError::Invalid(format!("there is no player {}", player + 1)));
        }
        if command.is_developer() && !self.state.developer_mode {
            return Err(EngineError::DeveloperOnly);
        }
        let mut r = Runner { def: &self.def, s: self.state.clone(), events: vec![] };
        r.command(player, &command)?;
        r.after_action();
        let Runner { s, events, .. } = r;
        self.state = s;
        self.record.commands.push(RecordedCommand { player, command });
        Ok(events)
    }

    fn start(&mut self, setup: &MatchSetup) -> Result<(), EngineError> {
        let mut r = Runner { def: &self.def, s: self.state.clone(), events: vec![] };
        r.setup(setup)?;
        r.after_action();
        self.state = r.s;
        Ok(())
    }
}

fn clamp(r: &crate::setup::model::ResourceData, v: i64) -> i64 {
    let v = v.max(r.min_value);
    match r.max_value {
        Some(m) => v.min(m.max(r.min_value)),
        None => v,
    }
}

/// Applies one command to a working copy of the state and collects events.
pub(crate) struct Runner<'a> {
    pub def: &'a GameDef,
    pub s: MatchState,
    pub events: Vec<Event>,
}

impl Runner<'_> {
    pub fn emit(&mut self, event: Event) {
        let seq = self.s.log.len() as u32 + 1;
        self.s.log.push(LogEntry { seq, turn: self.s.turn, event: event.clone() });
        self.events.push(event);
    }

    fn note(&mut self, text: impl Into<String>) {
        self.emit(Event::Note { text: text.into() });
    }

    // ------------------------------------------------------------ zones

    /// Index of a zone for a player: their own copy, or the shared one.
    pub fn zone_index(&self, zone_id: &str, owner: Option<usize>) -> Option<usize> {
        let z = self.def.zone(zone_id)?;
        let owner = if z.shared { None } else { owner };
        self.s.zones.iter().position(|x| x.zone_id == zone_id && x.owner == owner)
    }

    fn player_zone(&self, zone_id: &str, player: usize) -> Result<usize, EngineError> {
        self.zone_index(zone_id, Some(player))
            .ok_or_else(|| EngineError::Invalid(format!("zone \"{zone_id}\" is not part of this game")))
    }

    pub fn zone_ref(&self, index: usize) -> ZoneRef {
        let z = &self.s.zones[index];
        ZoneRef { zone: z.zone_id.clone(), owner: z.owner }
    }

    fn instance(&self, id: InstanceId) -> Result<&CardInstance, EngineError> {
        self.s.instances.get(&id).ok_or_else(|| EngineError::Invalid(format!("there is no card {id} in this match")))
    }

    /// Move a card between zones, keeping instance and zone in step.
    pub fn move_card(&mut self, id: InstanceId, to: usize, position: Position, cause: MoveCause) {
        let Some(inst) = self.s.instances.get(&id) else { return };
        let from = inst.zone;
        self.s.zones[from].cards.retain(|c| *c != id);
        let len = self.s.zones[to].cards.len();
        let at = match position {
            Position::Top => 0,
            Position::Bottom => len,
            Position::Random => rng::below(&mut self.s.rng, len as u64 + 1) as usize,
        };
        self.s.zones[to].cards.insert(at, id);
        let card_id = {
            let inst = self.s.instances.get_mut(&id).expect("instance exists");
            inst.zone = to;
            inst.card_id.clone()
        };
        let (from, to) = (self.zone_ref(from), self.zone_ref(to));
        self.emit(Event::CardMoved { instance: Some(id), card_id: Some(card_id), from, to, cause });
    }

    fn shuffle(&mut self, zone: usize) {
        let cards = &mut self.s.zones[zone].cards;
        rng::shuffle(&mut self.s.rng, cards);
        let zone = self.zone_ref(zone);
        self.emit(Event::Shuffled { zone });
    }

    pub fn set_resource(&mut self, player: usize, resource: &str, value: i64) {
        let Some(r) = self.def.resource(resource) else { return };
        let value = clamp(&r.data, value);
        let from = self.s.players[player].resources.get(resource).copied().unwrap_or(0);
        if from == value {
            return;
        }
        self.s.players[player].resources.insert(resource.to_string(), value);
        self.emit(Event::ResourceChanged { player, resource: resource.to_string(), from, to: value });
    }

    fn set_pool(&mut self, player: usize, element: &str, value: i64) {
        let value = value.max(0);
        let from = self.s.players[player].pools.get(element).copied().unwrap_or(0);
        if from == value {
            return;
        }
        self.s.players[player].pools.insert(element.to_string(), value);
        self.emit(Event::PoolChanged { player, element: element.to_string(), from, to: value });
    }

    /// A card's current value for a field: its override, else its printed value.
    pub fn value(&self, inst: &CardInstance, field: &str) -> Option<Value> {
        if let Some(v) = inst.overrides.get(field) {
            return Some(v.clone());
        }
        self.def.cards.get(&inst.card_id).and_then(|c| c.values.get(field)).cloned()
    }

    // ------------------------------------------------------------ setup and turns

    fn setup(&mut self, setup: &MatchSetup) -> Result<(), EngineError> {
        let deck_zone = self.def.deck_zone.clone();
        for (p, deck) in setup.decks.iter().enumerate() {
            let zone = self.player_zone(&deck_zone, p)?;
            // Shuffle the list before numbering, so instance ids say nothing
            // about which card is where.
            let mut cards = deck.clone();
            rng::shuffle(&mut self.s.rng, &mut cards);
            for card_id in cards {
                let id = self.s.next_instance;
                self.s.next_instance += 1;
                self.s.instances.insert(
                    id,
                    CardInstance { id, card_id, owner: p, controller: p, zone, overrides: BTreeMap::new() },
                );
                self.s.zones[zone].cards.push(id);
            }
        }
        let players = self.s.players.len();
        self.s.first_player = match setup.first_player {
            Some(f) => f,
            None => match self.def.rules.setup.first_player {
                crate::setup::model::FirstPlayer::Random => rng::below(&mut self.s.rng, players as u64) as usize,
                crate::setup::model::FirstPlayer::Choose => 0,
            },
        };
        self.emit(Event::MatchStarted { first_player: self.s.first_player });
        for p in 0..players {
            let hand = self.def.rules.setup.starting_hand;
            self.draw(p, hand, MoveCause::Setup);
        }
        let first = self.s.first_player;
        self.start_turn(first);
        Ok(())
    }

    fn start_turn(&mut self, player: usize) {
        self.s.turn += 1;
        self.s.active_player = player;
        self.emit(Event::TurnStarted { player, turn: self.s.turn });
        self.enter_phase(0);
    }

    fn enter_phase(&mut self, index: usize) {
        let phases = self.def.phase_ids();
        self.s.phase = index;
        let phase = phases[index].clone();
        let player = self.s.active_player;
        self.emit(Event::PhaseStarted { player, phase: phase.clone() });
        let matches = |p: &str| p == phase || (p.is_empty() && index == 0);

        for r in &self.def.resources {
            let g = &r.data.generation;
            if !matches(&g.phase) || (g.per_turn == 0 && !g.reset_each_turn) {
                continue;
            }
            let current = self.s.players[player].resources.get(&r.id).copied().unwrap_or(0);
            let base = if g.reset_each_turn { r.data.min_value } else { current };
            let id = r.id.clone();
            self.set_resource(player, &id, base + g.per_turn);
        }

        if matches(&self.def.rules.turn.draw_phase) {
            let skip = self.s.turn == 1 && !self.def.rules.setup.first_turn_draw;
            if skip {
                self.note("The first player does not draw on the first turn.");
            } else {
                self.draw(player, self.def.rules.turn.draw_per_turn, MoveCause::Draw);
            }
        }
    }

    fn next_phase(&mut self, player: usize) -> Result<(), EngineError> {
        let count = self.def.phase_ids().len();
        if self.s.phase + 1 < count {
            self.enter_phase(self.s.phase + 1);
            return Ok(());
        }
        if let Some(max) = self.def.rules.turn.max_hand_size {
            let hand = self.player_zone(&self.def.hand_zone.clone(), player)?;
            let n = self.s.zones[hand].cards.len();
            if n > max as usize {
                return Err(EngineError::Invalid(format!(
                    "discard down to {max} cards before ending the turn (the hand has {n})"
                )));
            }
        }
        let players = self.s.players.len();
        let mut next = self.s.active_player;
        for _ in 0..players {
            next = (next + 1) % players;
            if self.s.players[next].outcome.is_none() {
                break;
            }
        }
        self.start_turn(next);
        Ok(())
    }

    /// Draw `count` cards from the player's deck. Drawing from an empty deck
    /// loses the game if a win condition says so, otherwise nothing happens.
    fn draw(&mut self, player: usize, count: u32, cause: MoveCause) {
        let (Ok(deck), Ok(hand)) =
            (self.player_zone(&self.def.deck_zone.clone(), player), self.player_zone(&self.def.hand_zone.clone(), player))
        else {
            return;
        };
        for _ in 0..count {
            let Some(&top) = self.s.zones[deck].cards.first() else {
                self.emit(Event::DrawFailed { player });
                let loses = self.def.rules.win_conditions.iter().any(|w| matches!(w, WinCondition::EmptyZoneDraw { zone } if *zone == self.def.deck_zone));
                if loses && self.s.players[player].outcome.is_none() {
                    let reason = format!("had to draw from an empty {}", self.def.zone_name(&self.def.deck_zone));
                    self.lose(player, reason);
                }
                return;
            };
            self.move_card(top, hand, Position::Bottom, cause);
        }
    }

    fn lose(&mut self, player: usize, reason: String) {
        self.s.players[player].outcome = Some(Outcome::Lost { reason: reason.clone() });
        self.emit(Event::PlayerLost { player, reason });
    }

    fn win(&mut self, player: usize, reason: String) {
        self.s.players[player].outcome = Some(Outcome::Won { reason: reason.clone() });
        self.emit(Event::PlayerWon { player, reason });
    }

    // ------------------------------------------------------------ commands

    fn own_turn(&self, player: usize) -> Result<(), EngineError> {
        if player != self.s.active_player && !self.s.developer_mode {
            return Err(EngineError::NotYourTurn);
        }
        Ok(())
    }

    fn command(&mut self, player: usize, command: &Command) -> Result<(), EngineError> {
        match command {
            Command::NextPhase => {
                self.own_turn(player)?;
                self.next_phase(self.s.active_player)
            }
            Command::EndTurn => {
                self.own_turn(player)?;
                let turn = self.s.turn;
                let active = self.s.active_player;
                while self.s.turn == turn {
                    self.next_phase(active)?;
                }
                Ok(())
            }
            Command::PlayCard { instance, zone } => {
                let plan = self.plan_play(player, *instance, zone.as_deref())?;
                self.execute_play(player, *instance, plan);
                Ok(())
            }
            Command::Discard { instance } => {
                self.own_turn(player)?;
                let inst = self.instance(*instance)?.clone();
                let hand = self.player_zone(&self.def.hand_zone.clone(), player)?;
                if inst.zone != hand {
                    return Err(EngineError::Invalid("only cards in your hand can be discarded".into()));
                }
                let max = self.def.rules.turn.max_hand_size;
                if !max.is_some_and(|m| self.s.zones[hand].cards.len() > m as usize) {
                    return Err(EngineError::Invalid("you can only discard while your hand is over the maximum size".into()));
                }
                let discard = self.discard_zone(player)?;
                self.move_card(*instance, discard, Position::Top, MoveCause::Discard);
                Ok(())
            }
            Command::Concede => {
                self.lose(player, "conceded".into());
                Ok(())
            }
            Command::Draw { player: p, count } => {
                self.check_player(*p)?;
                self.draw(*p, (*count).min(100), MoveCause::Developer);
                Ok(())
            }
            Command::MoveCard { instance, zone, owner, position } => {
                self.instance(*instance)?;
                if let Some(o) = owner {
                    self.check_player(*o)?;
                }
                let z = self.def.zone(zone).ok_or_else(|| EngineError::Invalid(format!("zone \"{zone}\" is not part of this game")))?;
                let owner = if z.shared { None } else { Some(owner.unwrap_or(self.s.instances[instance].owner)) };
                let to = self.zone_index(zone, owner).ok_or_else(|| EngineError::Invalid(format!("zone \"{zone}\" is not part of this game")))?;
                self.move_card(*instance, to, *position, MoveCause::Developer);
                Ok(())
            }
            Command::Shuffle { zone, owner } => {
                let to = self.zone_index(zone, *owner).ok_or_else(|| EngineError::Invalid(format!("zone \"{zone}\" is not part of this game")))?;
                self.shuffle(to);
                Ok(())
            }
            Command::AdjustResource { player: p, resource, amount } => {
                self.check_player(*p)?;
                if self.def.resource(resource).is_none() {
                    return Err(EngineError::Invalid(format!("resource {resource} is not part of this game")));
                }
                let now = self.s.players[*p].resources.get(resource).copied().unwrap_or(0);
                self.set_resource(*p, resource, now.saturating_add(*amount));
                Ok(())
            }
            Command::AdjustPool { player: p, element, amount } => {
                self.check_player(*p)?;
                if !self.def.elements.iter().any(|(id, _)| id == element) {
                    return Err(EngineError::Invalid(format!("element {element} is not part of this game")));
                }
                let now = self.s.players[*p].pools.get(element).copied().unwrap_or(0);
                self.set_pool(*p, element, now.saturating_add(*amount));
                Ok(())
            }
            Command::SetValue { instance, field, value } => {
                let inst = self.instance(*instance)?.clone();
                if !crate::setup::validate::is_slug(field) {
                    return Err(EngineError::Invalid(format!("\"{field}\" is not a field key")));
                }
                let from = self.value(&inst, field).unwrap_or(Value::Null);
                let entry = self.s.instances.get_mut(instance).expect("checked above");
                if value.is_null() {
                    entry.overrides.remove(field);
                } else {
                    entry.overrides.insert(field.clone(), value.clone());
                }
                let to = self.value(&self.s.instances[instance], field).unwrap_or(Value::Null);
                if from != to {
                    let card_id = Some(inst.card_id.clone());
                    self.emit(Event::ValueChanged { instance: Some(*instance), card_id, field: field.clone(), from, to });
                }
                Ok(())
            }
        }
    }

    fn check_player(&self, p: usize) -> Result<(), EngineError> {
        if p >= self.s.players.len() {
            return Err(EngineError::Invalid(format!("there is no player {}", p + 1)));
        }
        Ok(())
    }

    pub fn discard_zone(&self, player: usize) -> Result<usize, EngineError> {
        let id = self
            .def
            .rules
            .zones
            .iter()
            .find(|z| z.role == ZoneRole::Discard)
            .map(|z| z.id.clone())
            .ok_or_else(|| EngineError::Invalid("the game rules have no zone with the Discard role".into()))?;
        self.player_zone(&id, player)
    }

    // ------------------------------------------------------------ after each action

    /// State checks, then win conditions, then the end of the match.
    fn after_action(&mut self) {
        if self.s.status != Status::Playing {
            return;
        }
        self.state_checks();
        self.win_conditions();
        self.finish_if_decided();
    }

    fn state_checks(&mut self) {
        let checks = self.def.rules.state_checks.clone();
        if checks.is_empty() {
            return;
        }
        for _ in 0..MAX_STATE_CHECK_ROUNDS {
            let mut moves: Vec<(InstanceId, usize)> = vec![];
            for (id, inst) in &self.s.instances {
                let zone = &self.s.zones[inst.zone];
                if self.def.zone(&zone.zone_id).map(|z| z.role) != Some(ZoneRole::Play) {
                    continue;
                }
                for c in &checks {
                    let Some(v) = self.value(inst, &c.field).as_ref().and_then(def::number) else { continue };
                    if v <= c.at_or_below {
                        if let Some(to) = self.zone_index(&c.move_to, Some(inst.owner)) {
                            if to != inst.zone {
                                moves.push((*id, to));
                                break;
                            }
                        }
                    }
                }
            }
            if moves.is_empty() {
                return;
            }
            for (id, to) in moves {
                self.move_card(id, to, Position::Top, MoveCause::StateCheck);
            }
        }
        self.note("State checks stopped after 100 rounds; check the rules for checks that keep moving cards.");
    }

    fn win_conditions(&mut self) {
        let conditions = self.def.rules.win_conditions.clone();
        for p in 0..self.s.players.len() {
            if self.s.players[p].outcome.is_some() {
                continue;
            }
            for w in &conditions {
                match w {
                    WinCondition::ResourceAtOrBelow { resource_id, value } => {
                        if self.s.players[p].resources.get(resource_id).is_some_and(|v| v <= value) {
                            let reason = format!("{} reached {value}", self.def.resource_name(resource_id));
                            self.lose(p, reason);
                            break;
                        }
                    }
                    WinCondition::ResourceAtOrAbove { resource_id, value } => {
                        if self.s.players[p].resources.get(resource_id).is_some_and(|v| v >= value) {
                            let reason = format!("{} reached {value}", self.def.resource_name(resource_id));
                            self.win(p, reason);
                            break;
                        }
                    }
                    // Checked when a draw fails; custom conditions need effects.
                    WinCondition::EmptyZoneDraw { .. } | WinCondition::Custom { .. } => {}
                }
            }
        }
    }

    fn finish_if_decided(&mut self) {
        let players = &self.s.players;
        let winners: Vec<usize> = players.iter().filter(|p| matches!(p.outcome, Some(Outcome::Won { .. }))).map(|p| p.index).collect();
        let remaining: Vec<usize> = players.iter().filter(|p| p.outcome.is_none()).map(|p| p.index).collect();
        let (winners, reason) = if !winners.is_empty() {
            (winners, "a player met a win condition".to_string())
        } else if players.len() > 1 && remaining.len() == 1 {
            (remaining, "every other player lost".to_string())
        } else if remaining.is_empty() {
            (vec![], "no player is left".to_string())
        } else {
            return;
        };
        self.s.status = Status::Finished { winners: winners.clone(), reason: reason.clone() };
        self.emit(Event::MatchEnded { winners, reason });
    }
}
