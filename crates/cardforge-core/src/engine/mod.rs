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

mod abilities;
pub mod actions;
pub mod advice;
pub mod ai;
pub mod bench;
pub mod board;
pub mod boss;
pub mod card_tests;
pub mod coach;
mod conditions;
mod contests;
mod def;
mod effects;
pub mod explain;
mod fight;
pub(crate) mod markets;
mod payment;
mod play;
mod priority;
pub mod puzzle;
pub mod quick;
pub mod recap;
pub mod report;
pub(crate) mod rng;
mod scripts;
pub mod secret;
mod spaces;
pub(crate) mod states;
mod steps;
pub mod talk;
mod teams;
pub mod theater;
pub mod try_ability;
pub mod tryout;
pub mod tutorial;
mod types;
pub mod values;
pub mod view;

pub use abilities::MAX_RESOLUTIONS;
pub use def::{match_keyword_token, GameDef, NamedResource};
use play::PlayArgs;
pub use play::PlayPlan;
pub use scripts::Script;
pub use steps::{MAX_DICE, MAX_NUMBER_OPTIONS, MAX_SIDES};
use teams::TeamMove;
pub use teams::TeamPlay;
pub use types::*;
pub use view::{MatchView, Viewer};

use crate::setup::model::{CardStateKind, DrawMode, PlayFace, Speed, WinCondition, ZoneRole};
use crate::setup::opponents::Handicap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Most cards a single command may move through state checks, as a guard
/// against rules that keep moving the same cards.
const MAX_STATE_CHECK_ROUNDS: usize = 100;
/// Choice key of the "keep or mulligan" question.
pub(crate) const MULLIGAN_KEY: &str = "__mulligan";
/// The choice key for ordering abilities that triggered together.
pub(crate) const ORDER_KEY: &str = "__order";
/// Prefix of the choice key for a decision asked while an ability resolves.
pub(crate) const RESOLVE_PREFIX: &str = "__resolve:";
/// Choosing which "instead" applies to a card moved by a state check.
pub(crate) const REPLACE_PREFIX: &str = "__replace:";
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
    /// Who sits in each seat, separate from the decks (online play adds a
    /// player key here). Empty: "Player 1", "Player 2"...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seats: Vec<Seat>,
    /// Turn off the rules' auto-pass for this match: every player is asked
    /// at every response window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always_ask: bool,
    /// Each player's leader card (games with a leader rule), by player.
    /// It starts the match in the leader rule's starting zone (else the
    /// hand) instead of being shuffled into the deck.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaders: Vec<Option<String>>,
    /// Each player's secondary deck (games with a secondary deck rule):
    /// card ids, one entry per copy. It starts in the rule's zone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secondary: Vec<Vec<String>>,
    /// Start from this board instead of dealing opening hands. Each
    /// player's deck above goes, shuffled, under the cards the board puts
    /// in their deck zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Box<crate::setup::scenario::ScenarioSnapshot>>,
    /// The format of the game the match is played in; none: the main one.
    /// Whoever builds the game definition reads it (see `bench::game_def`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// What the table looks like in this match; empty: the game's table.
    #[serde(
        default,
        skip_serializing_if = "crate::setup::hub::Backing::is_default"
    )]
    pub background: crate::setup::hub::Backing,
}

impl MatchSetup {
    /// Every card each player starts with: their deck, and what a scenario
    /// puts on the board for them (what a computer player studies).
    pub fn cards_by_player(&self) -> Vec<Vec<String>> {
        let mut out = self.decks.clone();
        for c in self.board.iter().flat_map(|b| &b.data.cards) {
            if let Some(cards) = out.get_mut(c.owner()) {
                cards.extend((0..c.copies).map(|_| c.card_id.clone()));
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seat {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Identifies the player online (see the `cardforge-net` crate). Unused
    /// in local play.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The computer plays this seat, at this level. The engine itself
    /// ignores it: the AI sends ordinary commands (see `engine::ai`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<ai::AiLevel>,
    /// A creator-made computer opponent plays this seat (a copy taken when
    /// the match started, so the record replays the same after the
    /// opponent is edited). Takes the place of `ai`'s level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opponent: Option<crate::setup::opponents::OpponentSnapshot>,
    /// Extra resources and cards for this seat, applied by the engine and
    /// shown in the log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handicap: Option<crate::setup::opponents::Handicap>,
    /// How this seat's deck looks (box, sleeves, card back, playmat). Only
    /// for the screen; the engine ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::setup::goals::DeckStyle>,
    /// Amounts this seat starts with instead of the usual ones (resource id
    /// -> amount), such as the health left from an earlier match.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub start: BTreeMap<String, i64>,
    /// Cards whose abilities work for this player all match long, by id
    /// (a run's upgrades). They lie in a place of their own ([`BOONS`]),
    /// where nothing can move, target or attack with them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boons: Vec<String>,
    /// This seat has upgrades, also when they only add resources or cards
    /// (`handicap`): the log then calls them that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub upgraded: bool,
    /// How this player's copies look: foils and card versions, by card id
    /// (see `setup::versions`). Only shown; no rule reads it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prints: crate::setup::versions::Prints,
    /// The same for the player's secondary deck.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secondary_prints: crate::setup::versions::Prints,
}

impl Seat {
    fn has_upgrades(&self) -> bool {
        self.upgraded || !self.boons.is_empty()
    }
}

/// The zone of the seats' [`Seat::boons`]. Only in matches that have some.
pub const BOONS: &str = "$boons";

/// Whether the card is one of a seat's boons.
pub(crate) fn is_boon(s: &MatchState, inst: &CardInstance) -> bool {
    s.zones.get(inst.zone).is_some_and(|z| z.zone_id == BOONS)
}

/// Whether an ability that works in `zone` (`None`: wherever cards are
/// played to) works where the card is now.
pub(crate) fn works_in(
    def: &GameDef,
    s: &MatchState,
    inst: &CardInstance,
    zone: &Option<String>,
) -> bool {
    let at = &s.zones[inst.zone].zone_id;
    is_boon(s, inst)
        || match zone {
            Some(z) => at == z,
            None => def.zone(at).is_some_and(|z| z.role == ZoneRole::Play),
        }
}

/// Whether `index` is the phase in which the turn's cards are drawn.
pub(crate) fn is_draw_phase(def: &GameDef, index: usize) -> bool {
    let p = &def.rules.turn.draw_phase;
    if p.is_empty() {
        return index == 0;
    }
    def.phase_ids().get(index) == Some(p)
}

/// Cards the active player may still draw themselves this turn (manual
/// draw), 0 outside their draw phase.
pub(crate) fn manual_draws_left(def: &GameDef, s: &MatchState) -> u32 {
    let t = &def.rules.turn;
    if t.draw_mode != DrawMode::Manual
        || s.status != Status::Playing
        || !is_draw_phase(def, s.phase)
    {
        return 0;
    }
    if s.turn == 1 && !def.rules.setup.first_turn_draw {
        return 0;
    }
    draw_per_turn(def, s, s.active_player).saturating_sub(s.turn_draws)
}

/// What `player`'s leader sets for them, when the game lets leaders set
/// player stats and their leader has any.
pub(crate) fn leader_stats<'a>(
    def: &'a GameDef,
    s: &MatchState,
    player: usize,
) -> Option<&'a crate::setup::leader::LeaderStats> {
    if def.leader_stats.is_empty() {
        return None;
    }
    let id = s.leaders.get(player).copied().flatten()?;
    let inst = s.instances.get(&id)?;
    def.leader_stats.get(&inst.card_id)
}

fn inst_owner(s: &MatchState, id: InstanceId) -> Option<usize> {
    s.instances.get(&id).map(|i| i.owner)
}

/// Cards `player` draws each turn: their leader's number, else the rules'.
pub(crate) fn draw_per_turn(def: &GameDef, s: &MatchState, player: usize) -> u32 {
    leader_stats(def, s, player)
        .and_then(|l| l.draw_per_turn)
        .unwrap_or(def.rules.turn.draw_per_turn)
}

/// A resource's numbers for `player`: the resource's own, with their
/// leader's starting amount, per-turn gain and maximum in place.
pub(crate) fn player_resource(
    def: &GameDef,
    s: &MatchState,
    player: usize,
    r: &crate::setup::model::ResourceData,
    id: &str,
) -> crate::setup::model::ResourceData {
    let mut d = r.clone();
    if let Some(o) = leader_stats(def, s, player).and_then(|l| l.resources.get(id)) {
        if let Some(v) = o.starting {
            d.starting_value = v;
        }
        if let Some(v) = o.per_turn {
            d.generation.per_turn = v;
        }
        if let Some(v) = o.max {
            d.max_value = Some(v);
        }
    }
    if let Some(b) = s.bosses.get(&player) {
        if def.bosses.get(&player).is_some_and(|x| x.resource == id) {
            d.max_value = d.max_value.map(|m| m.max(b.full));
        }
    }
    d
}

/// Whether a changed value is a number the card prints: what "damage
/// removed" takes back.
fn is_damage(printed: Option<&serde_json::Map<String, Value>>, field: &str, v: &Value) -> bool {
    v.is_number()
        && printed
            .and_then(|p| p.get(field))
            .is_some_and(|x| x.is_number())
}

/// Bumped whenever a rules change makes old match records replay
/// differently. Saved in every record.
pub const ENGINE_RULES_VERSION: u32 = 6;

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
    /// `ENGINE_RULES_VERSION` of the engine that played the match.
    #[serde(default)]
    pub rules_version: u32,
    /// SHA-256 of the published game package the match was played on
    /// (milestone 4); none for matches played in the editor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_hash: Option<String>,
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
        let def = boss::with_bosses(def, &setup);
        let players = def.rules.players as usize;
        if setup.decks.len() != players {
            return Err(EngineError::Setup(format!(
                "this game is for {players} players, but {} decks were given",
                setup.decks.len()
            )));
        }
        for (p, deck) in setup.decks.iter().enumerate() {
            if deck.len() > MAX_DECK_CARDS {
                return Err(EngineError::Setup(format!(
                    "player {}'s deck has more than {MAX_DECK_CARDS} cards",
                    p + 1
                )));
            }
            for id in deck {
                let card = def.cards.get(id).ok_or_else(|| {
                    EngineError::Setup(format!(
                        "player {}'s deck names a card that does not exist ({id})",
                        p + 1
                    ))
                })?;
                if !def.card_types.contains_key(&card.card_type_id) {
                    return Err(EngineError::Setup(format!(
                        "card \"{}\" has a card type that no longer exists",
                        card.name
                    )));
                }
            }
        }
        if setup.secondary.len() > players {
            return Err(EngineError::Setup(format!(
                "this game is for {players} players, but {} secondary decks were given",
                setup.secondary.len()
            )));
        }
        if setup.secondary.iter().any(|d| !d.is_empty()) {
            let zone = def
                .rules
                .deck
                .secondary
                .as_ref()
                .map(|r| r.zone.as_str())
                .unwrap_or_default();
            if def.zone(zone).is_none() {
                return Err(EngineError::Setup(
                    "secondary decks need a secondary deck rule with a zone (Game rules, Deck building)".into(),
                ));
            }
        }
        for (p, deck) in setup.secondary.iter().enumerate() {
            if deck.len() > MAX_DECK_CARDS {
                return Err(EngineError::Setup(format!(
                    "player {}'s secondary deck has more than {MAX_DECK_CARDS} cards",
                    p + 1
                )));
            }
            for id in deck {
                let card = def.cards.get(id).ok_or_else(|| {
                    EngineError::Setup(format!(
                        "player {}'s secondary deck names a card that does not exist ({id})",
                        p + 1
                    ))
                })?;
                if !def.card_types.contains_key(&card.card_type_id) {
                    return Err(EngineError::Setup(format!(
                        "card \"{}\" has a card type that no longer exists",
                        card.name
                    )));
                }
            }
        }
        if setup.leaders.len() > players {
            return Err(EngineError::Setup(format!(
                "this game is for {players} players, but {} leaders were given",
                setup.leaders.len()
            )));
        }
        for (p, id) in setup.leaders.iter().enumerate() {
            if let Some(id) = id {
                let card = def.cards.get(id).ok_or_else(|| {
                    EngineError::Setup(format!(
                        "player {}'s leader is a card that does not exist ({id})",
                        p + 1
                    ))
                })?;
                if !def.card_types.contains_key(&card.card_type_id) {
                    return Err(EngineError::Setup(format!(
                        "card \"{}\" has a card type that no longer exists",
                        card.name
                    )));
                }
            }
        }
        for id in setup.seats.iter().flat_map(|s| &s.boons) {
            if !def.cards.contains_key(id) {
                return Err(EngineError::Setup(format!(
                    "an upgrade is a card that does not exist ({id})"
                )));
            }
        }
        if let Some(f) = setup.first_player {
            if f >= players {
                return Err(EngineError::Setup(format!("there is no player {}", f + 1)));
            }
        }

        if let Some(b) = &setup.board {
            board::check(&def, &b.data).map_err(EngineError::Setup)?;
        }

        let mut zones = vec![];
        for z in &def.rules.zones {
            if z.shared {
                zones.push(ZoneState {
                    zone_id: z.id.clone(),
                    owner: None,
                    cards: vec![],
                });
            } else {
                for p in 0..players {
                    zones.push(ZoneState {
                        zone_id: z.id.clone(),
                        owner: Some(p),
                        cards: vec![],
                    });
                }
            }
        }
        // After the game's own zones, so their numbers stay the same.
        for (p, seat) in setup.seats.iter().enumerate().take(players) {
            if seat.has_upgrades() {
                zones.push(ZoneState {
                    zone_id: BOONS.to_string(),
                    owner: Some(p),
                    cards: vec![],
                });
            }
        }
        let state = MatchState {
            players: (0..players)
                .map(|index| PlayerState {
                    index,
                    resources: def
                        .resources
                        .iter()
                        .map(|r| (r.id.clone(), clamp(&r.data, r.data.starting_value)))
                        .collect(),
                    pools: def
                        .pools()
                        .iter()
                        .map(|(id, _)| {
                            let p = def.pool_settings(id).cloned().unwrap_or_default();
                            let start = p.starting.max(0);
                            (id.clone(), p.max.map_or(start, |m| start.min(m.max(0))))
                        })
                        .collect(),
                    outcome: None,
                    plays_this_turn: BTreeMap::new(),
                    cost_changes: vec![],
                    replacements: vec![],
                    uses: BTreeMap::new(),
                })
                .collect(),
            zones,
            instances: BTreeMap::new(),
            prints: BTreeMap::new(),
            next_instance: 1,
            turn: 0,
            active_player: 0,
            first_player: 0,
            phase: 0,
            status: Status::Playing,
            developer_mode: setup.developer_mode,
            always_ask: setup.always_ask,
            turn_draws: 0,
            rng: rng::seed(setup.seed),
            log: vec![],
            stack: vec![],
            pending_triggers: vec![],
            building: None,
            choice: None,
            next_id: 0,
            scanned: 0,
            next_turn: None,
            teams: Default::default(),
            secret: None,
            scratch: BTreeMap::new(),
            goto: None,
            extra_turns: vec![],
            extra_phases: vec![],
            phase_return: None,
            priority: None,
            resume: None,
            phase_window: None,
            leaders: vec![],
            mulligan: None,
            scheduled: vec![],
            states: states::at_start(&def),
            fight: None,
            handicaps: {
                let list: Vec<Handicap> = (0..players)
                    .map(|p| {
                        let own = setup.seats.get(p).and_then(|s| s.handicap.clone());
                        boss::handicap(&def, p, own.unwrap_or_default())
                    })
                    .collect();
                if list.iter().all(Handicap::is_empty) {
                    vec![]
                } else {
                    list
                }
            },
            bosses: BTreeMap::new(),
        };
        let mut game = Game {
            def,
            state,
            record: MatchRecord {
                setup: setup.clone(),
                commands: vec![],
                rules_version: ENGINE_RULES_VERSION,
                package_hash: None,
            },
        };
        game.start(&setup)?;
        Ok(game)
    }

    /// Rebuild a match from its record. Fails if any command is refused,
    /// which means the definition or the engine changed since it was played.
    pub fn replay(def: Arc<GameDef>, record: &MatchRecord) -> Result<Game, EngineError> {
        let mut g = Game::new(def, record.setup.clone())?;
        for (index, c) in record.commands.iter().enumerate() {
            g.apply(c.player, c.command.clone())
                .map_err(|e| EngineError::Replay {
                    index,
                    message: e.to_string(),
                })?;
        }
        Ok(g)
    }

    /// The shared game definition (cheap to clone).
    pub fn def_arc(&self) -> Arc<GameDef> {
        self.def.clone()
    }

    pub fn def(&self) -> &GameDef {
        &self.def
    }

    /// The shared game definition, to start another match on exactly the
    /// same rules and cards (undo and looking back on the test bench).
    pub fn shared_def(&self) -> Arc<GameDef> {
        self.def.clone()
    }

    /// The full state, including hidden cards. Do not show it to players.
    pub fn state(&self) -> &MatchState {
        &self.state
    }

    pub fn record(&self) -> &MatchRecord {
        &self.record
    }

    /// Note the published package the match is played on in its record.
    pub fn set_package_hash(&mut self, hash: &str) {
        self.record.package_hash = Some(hash.to_string());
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
                return Err(EngineError::Invalid(format!(
                    "there is no player {}",
                    p + 1
                )));
            }
        }
        let mut v = view::build(&self.def, &self.state, viewer);
        v.version = self.record.commands.len();
        for (p, seat) in v.players.iter_mut().zip(&self.record.setup.seats) {
            if !seat.name.is_empty() {
                p.name = Some(seat.name.clone());
            }
            p.style = seat.style.clone();
        }
        if let Viewer::Player(p) = viewer {
            v.actions = Some(actions::available(&self.def, &self.state, p));
        }
        Ok(v)
    }

    /// The player the match waits for (the first one, when several act at
    /// the same time). Public knowledge.
    pub fn to_act(&self) -> usize {
        bench::must_act(&self.state)
    }

    /// Whether `player` is picking cards in a secret phase, where players
    /// act at the same time.
    pub fn picks_secretly(&self, player: usize) -> bool {
        secret::picks(&self.state, player)
    }

    /// Check whether `player` could play a card now, without playing it.
    pub fn check_play(
        &self,
        player: usize,
        instance: InstanceId,
        zone: Option<&str>,
    ) -> Result<PlayPlan, EngineError> {
        self.check_play_with(player, instance, zone, None, &[])
    }

    /// Like [`Game::check_play`], with the card it is placed on and the
    /// cards chosen to pay its element cost.
    pub fn check_play_with(
        &self,
        player: usize,
        instance: InstanceId,
        zone: Option<&str>,
        onto: Option<InstanceId>,
        payment: &[InstanceId],
    ) -> Result<PlayPlan, EngineError> {
        if self.state.choice.is_some() {
            return Err(EngineError::Invalid("a choice has to be made first".into()));
        }
        let mut scratch = Runner::new(&self.def, self.state.trial_copy());
        scratch.plan_play(
            player,
            instance,
            PlayArgs {
                zone,
                onto,
                payment,
                pool_payment: None,
                ..Default::default()
            },
        )
    }

    /// Apply a command for `player`. On error nothing changes. Accepted
    /// commands are added to the match record.
    pub fn apply(&mut self, player: usize, command: Command) -> Result<Vec<Event>, EngineError> {
        self.apply_at(player, command, None)
    }

    /// Like `apply`, but refused when `version` (from the view the command
    /// was chosen on) is not the current one, so a late or repeated command
    /// never acts on a board the player has not seen.
    pub fn apply_at(
        &mut self,
        player: usize,
        command: Command,
        version: Option<usize>,
    ) -> Result<Vec<Event>, EngineError> {
        if let Some(v) = version {
            if v != self.record.commands.len() {
                return Err(EngineError::Stale {
                    expected: self.record.commands.len(),
                    got: v,
                });
            }
        }
        if self.state.status != Status::Playing {
            return Err(EngineError::MatchOver);
        }
        if player >= self.state.players.len() {
            return Err(EngineError::Invalid(format!(
                "there is no player {}",
                player + 1
            )));
        }
        if command.is_developer() && !self.state.developer_mode {
            return Err(EngineError::DeveloperOnly);
        }
        let mut r = Runner::new(&self.def, self.state.clone());
        r.command(player, &command)?;
        r.after_action();
        let Runner { s, events, .. } = r;
        self.state = s;
        self.record
            .commands
            .push(RecordedCommand { player, command });
        Ok(events)
    }

    fn start(&mut self, setup: &MatchSetup) -> Result<(), EngineError> {
        let mut r = Runner::new(&self.def, self.state.clone());
        r.setup(setup)?;
        r.after_action();
        self.state = r.s;
        Ok(())
    }
}

/// Where leaders start a match: the leader rule's zone, else the hand.
pub(crate) fn leader_zone(def: &GameDef) -> String {
    def.rules
        .deck
        .leader
        .as_ref()
        .map(|l| l.start_zone.clone())
        .filter(|z| !z.is_empty() && def.zone(z).is_some())
        .unwrap_or_else(|| def.hand_zone.clone())
}

/// Whether `id` is a leader that may not leave the zone it is in: the
/// leader rule says leaders never leave their starting zone, and it is
/// there.
pub(crate) fn leader_locked(def: &GameDef, s: &MatchState, id: InstanceId) -> bool {
    if !def.rules.deck.leader.as_ref().is_some_and(|l| l.stays) {
        return false;
    }
    if !s.leaders.contains(&Some(id)) {
        return false;
    }
    let zone = leader_zone(def);
    s.instances
        .get(&id)
        .is_some_and(|i| s.zones[i.zone].zone_id == zone)
}

/// The player's leader, when it is in its starting zone and the leader rule
/// lets it be played from there.
pub(crate) fn leader_playable_from_start(
    def: &GameDef,
    s: &MatchState,
    player: usize,
) -> Option<InstanceId> {
    if !def
        .rules
        .deck
        .leader
        .as_ref()
        .is_some_and(|l| l.playable_from_start)
    {
        return None;
    }
    let id = s.leaders.get(player).copied().flatten()?;
    let zone_id = leader_zone(def);
    let shared = def.zone(&zone_id).is_some_and(|z| z.shared);
    let owner = if shared { None } else { Some(player) };
    let zone = s
        .zones
        .iter()
        .position(|z| z.zone_id == zone_id && z.owner == owner)?;
    s.instances
        .get(&id)
        .filter(|i| i.zone == zone)
        .map(|i| i.id)
}

/// The secondary deck's zone, when the rule lets cards be played from it.
pub(crate) fn secondary_play_zone(def: &GameDef) -> Option<&str> {
    def.rules
        .deck
        .secondary
        .as_ref()
        .filter(|r| r.playable && def.zone(&r.zone).is_some_and(|z| z.role != ZoneRole::Play))
        .map(|r| r.zone.as_str())
}

/// Cards `player` may try to play: those in their hand, and their leader
/// while the leader rule lets it be played from its starting zone.
pub(crate) fn playable_sources(def: &GameDef, s: &MatchState, player: usize) -> Vec<InstanceId> {
    let mut out: Vec<InstanceId> = s
        .zones
        .iter()
        .find(|z| z.zone_id == def.hand_zone && z.owner == Some(player))
        .map(|z| z.cards.clone())
        .unwrap_or_default();
    if let Some(id) = leader_playable_from_start(def, s, player) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    // Cards in the secondary deck, when the rule lets them be played from
    // there.
    if let Some(zone) = secondary_play_zone(def) {
        if let Some(z) = s
            .zones
            .iter()
            .find(|z| z.zone_id == zone && (z.owner == Some(player) || z.owner.is_none()))
        {
            for id in &z.cards {
                if s.instances.get(id).is_some_and(|i| i.controller == player) && !out.contains(id)
                {
                    out.push(*id);
                }
            }
        }
    }
    // Cards an effect lets their controller play from another zone (such
    // as the discard pile), in zone order.
    for z in &s.zones {
        if def
            .zone(&z.zone_id)
            .is_some_and(|d| d.role == ZoneRole::Play)
        {
            continue;
        }
        for id in &z.cards {
            let Some(i) = s.instances.get(id) else {
                continue;
            };
            if i.controller == player
                && i.attached_to.is_none()
                && values::playable_here(i).is_some()
                && !leader_locked(def, s, *id)
                && !out.contains(id)
            {
                out.push(*id);
            }
        }
    }
    out
}

fn clamp(r: &crate::setup::model::ResourceData, v: i64) -> i64 {
    let v = v.max(r.min_value);
    match r.max_value {
        Some(m) => v.min(m.max(r.min_value)),
        None => v,
    }
}

/// What an "instead" change did to a move.
enum Replaced {
    No,
    Stays,
    To(usize),
}

/// Applies one command to a working copy of the state and collects events.
pub(crate) struct Runner<'a> {
    pub def: &'a GameDef,
    pub s: MatchState,
    pub events: Vec<Event>,
    /// Abilities resolved during this command (see [`MAX_RESOLUTIONS`]).
    pub resolved: usize,
    /// Lua state for custom effects, created when first needed.
    pub(crate) lua: scripts::LuaHost,
    /// Stack entries that were there before this command (fewer once some
    /// have resolved): what new entries respond to.
    pub(crate) stack_base: usize,
    /// While an ability resolves: steps may stop to ask a decision.
    pub(crate) resolving: bool,
    /// A decision reached while resolving that has no answer yet.
    pub(crate) pause: Option<effects::Paused>,
    /// Damage past lethal dealt by the latest "Deal damage" step of the
    /// ability resolving now (read by `{"$excess": true}`).
    pub(crate) last_excess: i64,
    /// Numbers made by the ability resolving now ("$result"), by name.
    pub(crate) results: BTreeMap<String, i64>,
    /// Dice, table rows and coins of the ability resolving now, in words,
    /// told to a player who is asked something while it resolves.
    pub(crate) luck: Vec<String>,
    /// Secret answers the resolving ability has shown to everybody.
    pub(crate) revealed: std::collections::BTreeSet<String>,
    /// How much more "repeat" steps may do in the ability resolving now.
    pub(crate) repeat_budget: u32,
    /// The ability resolving now, when it has steps to do later.
    pub(crate) scheduling: Option<StackEntry>,
}

impl<'a> Runner<'a> {
    fn new(def: &'a GameDef, s: MatchState) -> Runner<'a> {
        Runner {
            def,
            stack_base: s.stack.len(),
            s,
            events: vec![],
            resolved: 0,
            lua: scripts::LuaHost::default(),
            resolving: false,
            pause: None,
            last_excess: 0,
            results: BTreeMap::new(),
            luck: vec![],
            revealed: Default::default(),
            repeat_budget: 0,
            scheduling: None,
        }
    }
}

impl Runner<'_> {
    pub fn emit(&mut self, event: Event) {
        let seq = self.s.log.len() as u32 + 1;
        self.s.log.push(LogEntry {
            seq,
            turn: self.s.turn,
            event: event.clone(),
        });
        self.events.push(event);
    }

    pub(crate) fn note(&mut self, text: impl Into<String>) {
        self.emit(Event::Note { text: text.into() });
    }

    // ------------------------------------------------------------ zones

    /// Index of a zone for a player: their own copy, or the shared one.
    pub fn zone_index(&self, zone_id: &str, owner: Option<usize>) -> Option<usize> {
        let z = self.def.zone(zone_id)?;
        let owner = if z.shared { None } else { owner };
        self.s
            .zones
            .iter()
            .position(|x| x.zone_id == zone_id && x.owner == owner)
    }

    fn player_zone(&self, zone_id: &str, player: usize) -> Result<usize, EngineError> {
        self.zone_index(zone_id, Some(player)).ok_or_else(|| {
            EngineError::Invalid(format!("zone \"{zone_id}\" is not part of this game"))
        })
    }

    pub fn zone_ref(&self, index: usize) -> ZoneRef {
        let z = &self.s.zones[index];
        ZoneRef {
            zone: z.zone_id.clone(),
            owner: z.owner,
        }
    }

    fn instance(&self, id: InstanceId) -> Result<&CardInstance, EngineError> {
        self.s
            .instances
            .get(&id)
            .ok_or_else(|| EngineError::Invalid(format!("there is no card {id} in this match")))
    }

    /// The "instead" changes on a card that fit a move: (index in its
    /// modifiers, where it goes instead, once).
    pub(crate) fn fitting_replacements(
        &self,
        id: InstanceId,
        from: usize,
        to: usize,
    ) -> Vec<(usize, Option<String>, bool)> {
        let role = |z: usize| self.def.zone(&self.s.zones[z].zone_id).map(|d| d.role);
        let (fr, tr) = (role(from), role(to));
        let play = Some(ZoneRole::Play);
        let Some(inst) = self.s.instances.get(&id) else {
            return vec![];
        };
        inst.modifiers
            .iter()
            .enumerate()
            .filter_map(|(k, m)| match &m.kind {
                ModKind::Replace {
                    when,
                    instead,
                    once,
                } => {
                    let hit = match when {
                        ReplaceWhen::Destroyed => fr == play && tr == Some(ZoneRole::Discard),
                        ReplaceWhen::LeavesPlay => fr == play && tr != play,
                        ReplaceWhen::Discarded => {
                            fr == Some(ZoneRole::Hand) && tr == Some(ZoneRole::Discard)
                        }
                    };
                    hit.then(|| (k, instead.clone(), *once))
                }
                _ => None,
            })
            .collect()
    }

    /// Words for an "instead" option.
    pub(crate) fn replacement_label(&self, instead: &Option<String>) -> String {
        match instead {
            Some(z) => format!("Go to {} instead", self.def.zone_name(z)),
            None => "Stay in play (damage removed, tapped)".into(),
        }
    }

    /// Ask a card's controller which "instead" applies, when several fit a
    /// move from a state check. True when the match now waits for them.
    pub(crate) fn ask_replacement_choice(
        &mut self,
        id: InstanceId,
        from: usize,
        to: usize,
    ) -> bool {
        let fits = self.fitting_replacements(id, from, to);
        let Some(inst) = self.s.instances.get(&id) else {
            return false;
        };
        if fits.len() < 2
            || inst
                .replace_pick
                .is_some_and(|k| fits.iter().any(|f| f.0 == k))
        {
            return false;
        }
        let player = inst.controller;
        let name = self.public_name(id);
        let prompt =
            format!("Several \"instead\" effects apply to {name}. Choose the one that happens.");
        let labels = fits.iter().map(|f| self.replacement_label(&f.1)).collect();
        self.s.choice = Some(PendingChoice {
            player,
            prompt: prompt.clone(),
            options: vec![],
            min: 1,
            max: 1,
            key: format!("{REPLACE_PREFIX}{id}:{from}:{to}"),
            labels,
            see: false,
            secret: false,
            spaces: vec![],
        });
        self.emit(Event::ChoiceRequested { player, prompt });
        true
    }

    /// Whether the "instead" already used on this move keeps the card where
    /// it is and would change nothing now (a card at 0 Health that cannot
    /// leave play).
    fn stays_anyway(&self, id: InstanceId, from: usize, to: usize) -> bool {
        let inst = &self.s.instances[&id];
        let Some(pick) = inst.replace_pick else {
            return false;
        };
        let fits = self.fitting_replacements(id, from, to);
        let Some((_, instead, once)) = fits.iter().find(|f| f.0 == pick) else {
            return false;
        };
        !once
            && match instead {
                Some(z) => self.zone_index(z, Some(inst.owner)) == Some(from),
                None => {
                    let printed = self.def.cards.get(&inst.card_id).map(|c| &c.values);
                    inst.tapped && !inst.overrides.iter().any(|(f, v)| is_damage(printed, f, v))
                }
            }
    }

    /// Apply the "instead" change on the card that watches for this move
    /// (`cardforge.replace`): the one its controller picked when several
    /// fit, else the first.
    fn replacement(&mut self, id: InstanceId, from: usize, to: usize) -> Replaced {
        let fits = self.fitting_replacements(id, from, to);
        let Some(inst) = self.s.instances.get(&id) else {
            return Replaced::No;
        };
        let found = match inst.replace_pick {
            Some(k) => fits.iter().find(|f| f.0 == k).or(fits.first()).cloned(),
            None => fits.first().cloned(),
        };
        // One that keeps the card where it is stays picked, so the state
        // checks know that trying again changes nothing.
        let keeps = found.as_ref().is_some_and(|(_, instead, once)| {
            !once
                && match instead {
                    Some(z) => self.zone_index(z, Some(inst.owner)) == Some(from),
                    None => true,
                }
        });
        if let Some(i) = self.s.instances.get_mut(&id) {
            i.replace_pick = found.as_ref().filter(|_| keeps).map(|f| f.0);
        }
        let Some(inst) = self.s.instances.get(&id) else {
            return Replaced::No;
        };
        let Some((k, instead, once)) = found else {
            return Replaced::No;
        };
        let owner = inst.owner;
        let name = self.public_name(id);
        match instead {
            Some(zone) => {
                let Some(z) = self.zone_index(&zone, Some(owner)) else {
                    return Replaced::No;
                };
                if z == to {
                    return Replaced::No;
                }
                if z == from {
                    // "Instead, it stays where it is."
                    self.note(format!("{name} stayed where it was instead."));
                    if once {
                        self.s.instances.get_mut(&id).map(|i| i.modifiers.remove(k));
                    }
                    return Replaced::Stays;
                }
                self.note(format!(
                    "{name} went to {} instead.",
                    self.def.zone_name(&zone)
                ));
                Replaced::To(z)
            }
            None => {
                // Stays, with its damage healed, tapped (regeneration).
                let i = self.s.instances.get_mut(&id).expect("instance exists");
                if once {
                    i.modifiers.remove(k);
                }
                let printed = self.def.cards.get(&i.card_id).map(|c| c.values.clone());
                i.overrides
                    .retain(|f, v| !is_damage(printed.as_ref(), f, v));
                self.note(format!("{name} was saved and stays in play."));
                if !self.s.instances[&id].tapped {
                    self.set_card_state(id, CardStateKind::Tapped, true);
                }
                Replaced::Stays
            }
        }
    }

    /// With "tokens cease to exist": tokens that left play are removed from
    /// the match, once every ability about them (such as "when this is
    /// destroyed") has resolved. Tokens made straight into another zone (a
    /// hand, a deck) have not left play, so they stay.
    pub(crate) fn remove_vanished_tokens(&mut self) {
        if !self.def.rules.tokens_vanish {
            return;
        }
        let waiting = |id: InstanceId| {
            self.s
                .stack
                .iter()
                .chain(&self.s.pending_triggers)
                .chain(&self.s.building)
                .any(|e| {
                    e.source == Some(id)
                        || e.trigger_card == Some(id)
                        || e.targets
                            .values()
                            .flatten()
                            .any(|t| *t == TargetValue::Card { instance: id })
                })
        };
        let gone: Vec<InstanceId> = self
            .s
            .instances
            .values()
            .filter(|i| i.token && i.left_play && !self.is_play_zone(i.zone) && !waiting(i.id))
            .map(|i| i.id)
            .collect();
        for id in gone {
            let name = self.public_name(id);
            let zone = self.s.instances[&id].zone;
            self.s.zones[zone].cards.retain(|c| *c != id);
            self.s.instances.remove(&id);
            self.note(format!("{name} (a token) ceased to exist."));
        }
    }

    /// Give cards to the player a "gain control" change names, and back to
    /// their earlier controller when the change ends. A card in a play zone
    /// moves to the same zone of its new controller, without leaving play.
    pub(crate) fn sync_control(&mut self) {
        let mut changes: Vec<(InstanceId, usize, bool)> = vec![];
        for (id, inst) in &self.s.instances {
            let want = inst.modifiers.iter().rev().find_map(|m| match m.kind {
                ModKind::Control { player } => Some(player),
                _ => None,
            });
            match (want, inst.control_base) {
                (Some(p), _) if p != inst.controller => changes.push((*id, p, true)),
                (None, Some(b)) => changes.push((*id, b, false)),
                _ => {}
            }
        }
        for (id, player, gained) in changes {
            let Some(inst) = self.s.instances.get_mut(&id) else {
                continue;
            };
            if gained {
                if inst.control_base.is_none() {
                    inst.control_base = Some(inst.controller);
                }
            } else {
                inst.control_base = None;
            }
            if inst.controller == player || self.s.players.get(player).is_none() {
                continue;
            }
            inst.controller = player;
            let from = inst.zone;
            // An attached card stays on its card, wherever that is.
            let attached = inst.attached_to.is_some();
            let zone = &self.s.zones[from];
            if !attached && zone.owner.is_some() && zone.owner != Some(player) {
                let zone_id = zone.zone_id.clone();
                if let Some(to) = self.zone_index(&zone_id, Some(player)) {
                    // Cards attached to it come along (their own controller
                    // stays the same).
                    let mut moving = vec![id];
                    let mut k = 0;
                    while k < moving.len() {
                        let host = moving[k];
                        moving.extend(
                            self.s
                                .instances
                                .values()
                                .filter(|i| i.attached_to == Some(host) && i.zone == from)
                                .map(|i| i.id),
                        );
                        k += 1;
                    }
                    self.s.zones[from].cards.retain(|c| !moving.contains(c));
                    for (at, c) in moving.into_iter().enumerate() {
                        self.s.zones[to].cards.insert(at, c);
                        if let Some(i) = self.s.instances.get_mut(&c) {
                            i.zone = to;
                        }
                    }
                }
            }
            let name = self.public_name(id);
            self.note(if gained {
                format!("Player {} gained control of {name}.", player + 1)
            } else {
                format!("{name} went back to Player {}.", player + 1)
            });
        }
    }

    /// Move a card between zones, keeping instance and zone in step.
    pub fn move_card(&mut self, id: InstanceId, to: usize, position: Position, cause: MoveCause) {
        self.move_card_as(id, to, position, cause, false)
    }

    /// Move a card, face down or face up, to a zone.
    pub fn move_card_as(
        &mut self,
        id: InstanceId,
        to: usize,
        position: Position,
        cause: MoveCause,
        face_down: bool,
    ) {
        let Some(inst) = self.s.instances.get(&id) else {
            return;
        };
        let from = inst.zone;
        // A token that ceased to exist stays where it is until it is
        // removed: nothing brings it back.
        if self.def.rules.tokens_vanish && inst.left_play && from != to {
            return;
        }
        let mut to = to;
        if from != to
            && !matches!(cause, MoveCause::Developer | MoveCause::Setup)
            && (leader_locked(self.def, &self.s, id) || is_boon(&self.s, inst))
        {
            let name = self.public_name(id);
            self.note(format!(
                "{name} never leaves the {}.",
                self.def.zone_name(&self.s.zones[from].zone_id)
            ));
            return;
        }
        if from != to && cause != MoveCause::Play {
            match self.replacement(id, from, to) {
                Replaced::No => {}
                Replaced::Stays => return,
                Replaced::To(z) => to = z,
            }
        }
        if from != to
            && !matches!(cause, MoveCause::Developer | MoveCause::Setup)
            && self.def.zone(&self.s.zones[to].zone_id).map(|z| z.role) == Some(ZoneRole::Discard)
        {
            let owner = inst_owner(&self.s, id);
            if let Some((k, Some(zone), once)) =
                owner.and_then(|o| self.player_replacement(o, PlayerReplaceWhen::ToDiscard))
            {
                let owner = owner.expect("owner known");
                if let Some(z) = self.zone_index(&zone, Some(owner)).filter(|z| *z != to) {
                    if once {
                        self.s.players[owner].replacements.remove(k);
                    }
                    let name = self.public_name(id);
                    self.note(format!(
                        "{name} went to {} instead.",
                        self.def.zone_name(&zone)
                    ));
                    if z == from {
                        return;
                    }
                    to = z;
                }
            }
        }
        // Cards from the secondary deck go back to it instead of a discard
        // zone (Rules > Deck building > Second deck).
        let mut back_to_secondary = None;
        if from != to
            && !matches!(cause, MoveCause::Developer | MoveCause::Setup)
            && self.def.zone(&self.s.zones[to].zone_id).map(|z| z.role) == Some(ZoneRole::Discard)
        {
            if let (Some(rule), Some(inst)) = (
                self.def.rules.deck.secondary.as_ref(),
                self.s.instances.get(&id),
            ) {
                if rule.return_to_it && inst.from_secondary {
                    if let Some(z) = self.zone_index(&rule.zone, Some(inst.owner)) {
                        if z != from {
                            back_to_secondary = Some(rule.return_place);
                            let name = self.public_name(id);
                            self.note(format!(
                                "{name} went back to the {} instead.",
                                self.def.zone_name(&rule.zone)
                            ));
                            to = z;
                        }
                    }
                }
            }
        }
        let position = match back_to_secondary {
            Some(crate::setup::model::ReturnPlace::Bottom) => Position::Bottom,
            Some(crate::setup::model::ReturnPlace::Shuffle) => Position::Random,
            None => position,
        };
        // A card that moves on its own comes off the card it was attached to.
        if from != to && cause != MoveCause::Attached {
            self.detach(id);
        }
        self.s.zones[from].cards.retain(|c| *c != id);
        let len = self.s.zones[to].cards.len();
        let at = match position {
            Position::Top => 0,
            Position::Bottom => len,
            Position::Random => rng::below(&mut self.s.rng, len as u64 + 1) as usize,
        };
        self.s.zones[to].cards.insert(at, id);
        // A card that goes to a player's own zone outside play (their hand,
        // deck or discard) is theirs again, such as a stolen spell that
        // was played and went to its owner's discard. A card that goes into
        // play on a player's side is that player's too, unless it only
        // follows the card it is attached to.
        let keeper = self.s.zones[to]
            .owner
            .filter(|_| cause != MoveCause::Attached || !self.is_play_zone(to));
        let leaves_play = self.is_play_zone(from) && !self.is_play_zone(to);
        let arrives_in_play = !self.is_play_zone(from) && self.is_play_zone(to);
        // Cards of a market belong to nobody until they come to a player.
        let market = markets::is_market_zone(self.def, &self.s.zones[to].zone_id);
        let taker = self.s.zones[to]
            .owner
            .or(self.is_play_zone(to).then_some(self.s.active_player));
        let card_id = {
            let inst = self.s.instances.get_mut(&id).expect("instance exists");
            inst.zone = to;
            if market {
                inst.common = true;
                (inst.owner, inst.controller) = (0, 0);
            } else if inst.common {
                if let Some(p) = taker {
                    inst.common = false;
                    (inst.owner, inst.controller) = (p, p);
                }
            }
            if from != to {
                if let Some(o) = keeper {
                    inst.controller = o;
                }
                // A card that changes zone starts fresh, as what it is.
                if let Some(real) = inst.copied_from.take() {
                    inst.card_id = real;
                }
                // ...and front up, unless its back side stays flipped.
                if let Some(front) = crate::setup::back::front_of(&inst.card_id) {
                    if !self.def.stays_flipped(front) {
                        inst.card_id = front.to_string();
                    }
                }
                inst.overrides.clear();
                inst.modifiers.clear();
                inst.control_base = None;
                inst.left_play = inst.token && leaves_play;
                inst.counters.clear();
                inst.used_this_turn.clear();
                inst.tapped = false;
                inst.face_down = face_down;
                inst.x = None;
                inst.place = None;
                inst.arrived = None;
                if arrives_in_play {
                    inst.memory.clear();
                }
            }
            inst.card_id.clone()
        };
        let (from_ref, to_ref) = (self.zone_ref(from), self.zone_ref(to));
        let face_down = self.s.instances[&id].face_down;
        self.emit(Event::CardMoved {
            instance: Some(id),
            card_id: Some(card_id),
            from: from_ref,
            to: to_ref,
            cause,
            face_down,
        });
        if from == to {
            return;
        }
        // Attached cards go with their card; outside play they come off.
        let attached: Vec<InstanceId> = self
            .s
            .instances
            .values()
            .filter(|i| i.attached_to == Some(id))
            .map(|i| i.id)
            .collect();
        let stays_attached = self.is_play_zone(to);
        for a in attached {
            if !stays_attached {
                self.detach(a);
            }
            self.move_card(a, to, Position::Bottom, MoveCause::Attached);
            // A card that could not follow (a leader that never leaves its
            // zone, an "instead" effect) comes off.
            let here = self.s.instances.get(&id).map(|i| i.zone);
            if self.s.instances.get(&a).map(|i| i.zone) != here {
                self.detach(a);
            }
        }
    }

    /// Tap or untap a card, or turn it face down or up. Does nothing (and
    /// logs nothing) when it already is.
    pub(crate) fn set_card_state(
        &mut self,
        id: InstanceId,
        state: crate::setup::model::CardStateKind,
        value: bool,
    ) {
        use crate::setup::model::CardStateKind;
        if state == CardStateKind::Flipped {
            self.flip(id, value);
            return;
        }
        let Some(i) = self.s.instances.get_mut(&id) else {
            return;
        };
        let slot = match state {
            CardStateKind::Tapped => &mut i.tapped,
            CardStateKind::FaceDown => &mut i.face_down,
            CardStateKind::Flipped => return,
        };
        if *slot == value {
            return;
        }
        *slot = value;
        let card_id = Some(i.card_id.clone());
        self.emit(Event::CardStateChanged {
            instance: Some(id),
            card_id,
            state,
            value,
        });
    }

    /// Turn a double-sided card to its back side (`to_back`) or its front.
    /// Only cards whose back side is an other side can flip; anything else
    /// is left as it is. Everything that happened to the card stays.
    pub(crate) fn flip(&mut self, id: InstanceId, to_back: bool) {
        use crate::setup::back;
        let Some(i) = self.s.instances.get(&id) else {
            return;
        };
        let from = i.card_id.clone();
        let next = match (to_back, back::front_of(&from)) {
            (true, None) => {
                let b = back::back_id(&from);
                if !self.def.cards.contains_key(&b) {
                    return;
                }
                b
            }
            (false, Some(front)) if self.def.cards.contains_key(front) => front.to_string(),
            _ => return,
        };
        if let Some(i) = self.s.instances.get_mut(&id) {
            i.card_id = next;
        }
        self.emit(Event::CardStateChanged {
            instance: Some(id),
            card_id: Some(from),
            state: crate::setup::model::CardStateKind::Flipped,
            value: to_back,
        });
    }

    fn shuffle(&mut self, zone: usize) {
        let cards = &mut self.s.zones[zone].cards;
        rng::shuffle(&mut self.s.rng, cards);
        let zone = self.zone_ref(zone);
        self.emit(Event::Shuffled { zone });
    }

    pub fn set_resource(&mut self, player: usize, resource: &str, value: i64) {
        let Some(r) = self.def.resource(resource) else {
            return;
        };
        let value = clamp(
            &player_resource(self.def, &self.s, player, &r.data, &r.id),
            value,
        );
        let from = self.s.players[player]
            .resources
            .get(resource)
            .copied()
            .unwrap_or(0);
        if from == value {
            return;
        }
        self.s.players[player]
            .resources
            .insert(resource.to_string(), value);
        self.share(player, resource);
        self.emit(Event::ResourceChanged {
            player,
            resource: resource.to_string(),
            from,
            to: value,
        });
    }

    fn set_pool(&mut self, player: usize, element: &str, value: i64) {
        let mut value = value.max(0);
        if let Some(m) = self.def.pool_settings(element).and_then(|d| d.max) {
            value = value.min(m.max(0));
        }
        let from = self.s.players[player]
            .pools
            .get(element)
            .copied()
            .unwrap_or(0);
        if from == value {
            return;
        }
        self.s.players[player]
            .pools
            .insert(element.to_string(), value);
        self.emit(Event::PoolChanged {
            player,
            element: element.to_string(),
            from,
            to: value,
        });
    }

    /// A card's current value for a field, with effects applied.
    pub fn value(&self, inst: &CardInstance, field: &str) -> Option<Value> {
        values::value(self.def, inst, field)
    }

    // ------------------------------------------------------------ setup and turns

    pub(crate) fn leader_zone(&self) -> String {
        leader_zone(self.def)
    }

    /// Cards `player` may try to play: their hand, and their leader while
    /// the leader rule lets it be played from its starting zone.
    pub(crate) fn playable_sources(&self, player: usize) -> Vec<InstanceId> {
        playable_sources(self.def, &self.s, player)
    }

    /// Say which copies are foils or other versions. Which ones is chance,
    /// from a stream of its own: it must not change the match, and must not
    /// say where in the deck a copy is.
    fn assign_prints(&mut self, setup: &MatchSetup) {
        let mut r = rng::seed(setup.seed ^ 0x71c9_0d3b_66f2_a845);
        for (p, seat) in setup.seats.iter().enumerate() {
            for (secondary, prints) in [(false, &seat.prints), (true, &seat.secondary_prints)] {
                for (card_id, wanted) in prints {
                    let leader = self.s.leaders.get(p).copied().flatten();
                    let mut copies: Vec<InstanceId> = self
                        .s
                        .instances
                        .values()
                        .filter(|i| {
                            i.owner == p && i.card_id == *card_id && i.from_secondary == secondary
                        })
                        .map(|i| i.id)
                        .collect();
                    rng::shuffle(&mut r, &mut copies);
                    // The leader is always seen: it gets the first print.
                    copies.sort_by_key(|i| Some(*i) != leader);
                    let list = wanted
                        .iter()
                        .flat_map(|(k, n)| std::iter::repeat_n(k, *n as usize));
                    for (id, print) in copies.into_iter().zip(list) {
                        self.s.prints.insert(id, print.clone());
                    }
                }
            }
        }
    }

    fn setup(&mut self, setup: &MatchSetup) -> Result<(), EngineError> {
        let deck_zone = self.def.deck_zone.clone();
        let leader_zone = self.leader_zone();
        self.s.leaders = vec![None; setup.decks.len()];
        for (p, leader) in setup.leaders.iter().enumerate() {
            let Some(card_id) = leader else { continue };
            if board::places_leader(setup, p) {
                continue;
            }
            let zone = self.player_zone(&leader_zone, p)?;
            let id = self.s.next_instance;
            self.s.next_instance += 1;
            self.s
                .instances
                .insert(id, CardInstance::new(id, card_id.clone(), p, zone));
            self.s.zones[zone].cards.push(id);
            self.s.leaders[p] = Some(id);
        }
        self.apply_leader_resources();
        self.share_starts();
        for (p, seat) in setup.seats.iter().enumerate().take(setup.decks.len()) {
            for r in &self.def.resources {
                if let Some(n) = seat.start.get(&r.id) {
                    let d = player_resource(self.def, &self.s, p, &r.data, &r.id);
                    let v = clamp(&d, *n);
                    self.s.players[p].resources.insert(r.id.clone(), v);
                    self.share(p, &r.id);
                }
            }
        }
        // Numbered top to bottom, a card's number would tell when it was
        // drawn. A program made for cheating online could use that, so there
        // the numbered cards are shuffled again.
        let online = setup.seats.iter().any(|s| s.key.is_some());
        for (p, deck) in setup.decks.iter().enumerate() {
            let zone = self.player_zone(&deck_zone, p)?;
            // Shuffle the list before numbering, so instance ids say nothing
            // about which card is where.
            let mut cards = deck.clone();
            if let Some(ls) = leader_stats(self.def, &self.s, p) {
                for c in &ls.starting_cards {
                    if self.def.cards.contains_key(&c.card_id) {
                        cards.extend((0..c.count).map(|_| c.card_id.clone()));
                    }
                }
            }
            rng::shuffle(&mut self.s.rng, &mut cards);
            for card_id in cards {
                let id = self.s.next_instance;
                self.s.next_instance += 1;
                self.s
                    .instances
                    .insert(id, CardInstance::new(id, card_id, p, zone));
                self.s.zones[zone].cards.push(id);
            }
            if online {
                rng::shuffle(&mut self.s.rng, &mut self.s.zones[zone].cards);
            }
        }
        // Secondary decks, after the primary decks so that matches without
        // them shuffle exactly as before.
        if let Some(rule) = self.def.rules.deck.secondary.clone() {
            for (p, deck) in setup.secondary.iter().enumerate() {
                if deck.is_empty() {
                    continue;
                }
                let zone = self.player_zone(&rule.zone, p)?;
                let mut cards = deck.clone();
                if rule.shuffle {
                    rng::shuffle(&mut self.s.rng, &mut cards);
                }
                for card_id in cards {
                    let id = self.s.next_instance;
                    self.s.next_instance += 1;
                    self.s.instances.insert(
                        id,
                        CardInstance {
                            from_secondary: true,
                            ..CardInstance::new(id, card_id, p, zone)
                        },
                    );
                    self.s.zones[zone].cards.push(id);
                }
            }
        }
        if let Some(b) = &setup.board {
            self.assign_prints(setup);
            return self.start_from_board(b, setup);
        }
        self.place_boons(setup);
        self.open_markets(|_| true);
        self.assign_prints(setup);
        let players = self.s.players.len();
        self.s.first_player = match setup.first_player {
            Some(f) => f,
            None => match self.def.rules.setup.first_player {
                crate::setup::model::FirstPlayer::Random => {
                    rng::below(&mut self.s.rng, players as u64) as usize
                }
                crate::setup::model::FirstPlayer::Choose => 0,
            },
        };
        self.emit(Event::MatchStarted {
            first_player: self.s.first_player,
        });
        let first = self.s.first_player;
        for p in 0..players {
            let hand = self.opening_hand_size(p, 0);
            self.draw(p, hand, MoveCause::Setup);
        }
        if self.def.rules.setup.mulligan.is_some() {
            let order: Vec<usize> = (0..players).map(|i| (first + i) % players).collect();
            self.s.mulligan = Some(MulliganState {
                player: order[0],
                taken: vec![0; players],
                waiting: order[1..].to_vec(),
                bottom_left: 0,
            });
            self.ask_mulligan();
            return Ok(());
        }
        self.begin_first_turn();
        Ok(())
    }

    /// Lay out the cards that work for a player all match long.
    fn place_boons(&mut self, setup: &MatchSetup) {
        for (p, seat) in setup.seats.iter().enumerate() {
            let Some(zone) = self.zone_index(BOONS, Some(p)) else {
                continue;
            };
            for card_id in &seat.boons {
                let id = self.s.next_instance;
                self.s.next_instance += 1;
                let card = CardInstance::new(id, card_id.clone(), p, zone);
                self.s.instances.insert(id, card);
                self.s.zones[zone].cards.push(id);
            }
        }
    }

    /// Starting amounts and limits from each player's leader, and a log
    /// line saying what the leader sets (before the match starts, so no
    /// resource events).
    fn apply_leader_resources(&mut self) {
        for p in 0..self.s.players.len() {
            let Some(ls) = leader_stats(self.def, &self.s, p) else {
                continue;
            };
            let mut said = vec![];
            for r in &self.def.resources {
                let Some(o) = ls.resources.get(&r.id) else {
                    continue;
                };
                let d = player_resource(self.def, &self.s, p, &r.data, &r.id);
                let have = self.s.players[p].resources.get(&r.id).copied().unwrap_or(0);
                let v = clamp(
                    &d,
                    if o.starting.is_some() {
                        d.starting_value
                    } else {
                        have
                    },
                );
                self.s.players[p].resources.insert(r.id.clone(), v);
                let mut parts = vec![];
                if o.starting.is_some() {
                    parts.push(format!("{v}"));
                }
                if let Some(n) = o.per_turn {
                    parts.push(format!("{n:+} each turn"));
                }
                if let Some(m) = o.max {
                    parts.push(format!("at most {m}"));
                }
                said.push(format!("{} {}", r.name, parts.join(", ")));
            }
            if let Some(n) = ls.starting_hand {
                said.push(format!("starting hand {n}"));
            }
            if let Some(n) = ls.draw_per_turn {
                said.push(format!("draws {n} each turn"));
            }
            let extra: u32 = ls
                .starting_cards
                .iter()
                .filter(|c| self.def.cards.contains_key(&c.card_id))
                .map(|c| c.count)
                .sum();
            if extra > 0 {
                said.push(format!(
                    "{extra} starting card{} shuffled into the deck",
                    if extra == 1 { "" } else { "s" }
                ));
            }
            if !said.is_empty() {
                let label = self
                    .def
                    .rules
                    .deck
                    .leader
                    .as_ref()
                    .map(|l| l.label.clone())
                    .unwrap_or_else(|| "Leader".into());
                self.note(format!(
                    "Player {}'s {label} sets: {}.",
                    p + 1,
                    said.join("; ")
                ));
            }
        }
    }

    /// Cards in a player's opening hand after `mulligans` mulligans.
    fn opening_hand_size(&self, player: usize, mulligans: u32) -> u32 {
        let setup = &self.def.rules.setup;
        let mut n = leader_stats(self.def, &self.s, player)
            .and_then(|l| l.starting_hand)
            .unwrap_or(setup.starting_hand);
        if !self.goes_first(player) {
            n += setup.later_player_cards;
        }
        if let Some(m) = &setup.mulligan {
            let counted = if m.free_first {
                mulligans.saturating_sub(1)
            } else {
                mulligans
            };
            n = n.saturating_sub(counted.saturating_mul(m.fewer_each_time));
        }
        n
    }

    /// Offer the deciding player a mulligan, or keep their hand when they
    /// have none left.
    fn ask_mulligan(&mut self) {
        let Some(m) = self.s.mulligan.clone() else {
            return;
        };
        let max = self.def.rules.setup.mulligan.as_ref().map_or(0, |r| r.max);
        let taken = m.taken[m.player];
        if taken >= max {
            self.keep_hand(m.player);
            return;
        }
        let bottom = self.bottom_mulligan();
        let next = if bottom {
            self.opening_hand_size(m.player, 0)
        } else {
            self.opening_hand_size(m.player, taken + 1)
        };
        let prompt = if bottom {
            format!(
                "Keep this hand, or shuffle it into the {} and draw {next} new card{}, then put {} on the bottom? ({} of {max} mulligan{} left)",
                self.def.zone_name(&self.def.deck_zone),
                if next == 1 { "" } else { "s" },
                taken + 1,
                max - taken,
                if max == 1 { "" } else { "s" },
            )
        } else {
            format!(
            "Keep this hand, or shuffle it into the {} and draw {next} card{}? ({} of {max} mulligan{} left)",
            self.def.zone_name(&self.def.deck_zone),
            if next == 1 { "" } else { "s" },
            max - taken,
            if max == 1 { "" } else { "s" },
        )
        };
        self.s.choice = Some(PendingChoice {
            player: m.player,
            prompt: prompt.clone(),
            options: vec![],
            min: 1,
            max: 1,
            key: MULLIGAN_KEY.into(),
            labels: vec!["Keep".into(), format!("Mulligan (draw {next})")],
            see: false,
            secret: false,
            spaces: vec![],
        });
        self.emit(Event::ChoiceRequested {
            player: m.player,
            prompt,
        });
    }

    /// The deciding player answered: 0 keeps, 1 mulligans.
    pub(crate) fn answer_mulligan(&mut self, answer: usize) {
        let Some(mut m) = self.s.mulligan.clone() else {
            return;
        };
        let p = m.player;
        if m.bottom_left > 0 {
            self.put_mulligan_card_on_bottom(answer);
            return;
        }
        if answer == 0 {
            self.note(format!("Player {} keeps their hand.", p + 1));
            self.keep_hand(p);
            return;
        }
        m.taken[p] += 1;
        let size = if self.bottom_mulligan() {
            self.opening_hand_size(p, 0)
        } else {
            self.opening_hand_size(p, m.taken[p])
        };
        self.s.mulligan = Some(m);
        let (Ok(deck), Ok(hand)) = (
            self.player_zone(&self.def.deck_zone.clone(), p),
            self.player_zone(&self.def.hand_zone.clone(), p),
        ) else {
            self.next_mulligan_player();
            return;
        };
        let cards = self.s.zones[hand].cards.clone();
        for id in cards {
            self.move_card(id, deck, Position::Top, MoveCause::Setup);
        }
        self.shuffle(deck);
        self.note(format!(
            "Player {} takes a mulligan and draws {size} card{}.",
            p + 1,
            if size == 1 { "" } else { "s" }
        ));
        self.draw(p, size, MoveCause::Setup);
        self.ask_mulligan();
    }

    fn bottom_mulligan(&self) -> bool {
        self.def
            .rules
            .setup
            .mulligan
            .as_ref()
            .is_some_and(|m| m.style == crate::setup::model::MulliganStyle::Bottom)
    }

    /// A player keeps their hand: with bottom-style mulligans they first put
    /// a card on the bottom for each mulligan taken.
    fn keep_hand(&mut self, p: usize) {
        let Some(mut m) = self.s.mulligan.clone() else {
            return;
        };
        let hand_len = self
            .zone_index(&self.def.hand_zone, Some(p))
            .map_or(0, |h| self.s.zones[h].cards.len() as u32);
        let left = if self.bottom_mulligan() {
            m.taken[p].min(hand_len)
        } else {
            0
        };
        if left == 0 {
            self.next_mulligan_player();
            return;
        }
        m.bottom_left = left;
        self.s.mulligan = Some(m);
        self.ask_mulligan_bottom();
    }

    fn ask_mulligan_bottom(&mut self) {
        let Some(m) = self.s.mulligan.clone() else {
            return;
        };
        let p = m.player;
        let Some(hand) = self.zone_index(&self.def.hand_zone, Some(p)) else {
            self.next_mulligan_player();
            return;
        };
        let labels: Vec<String> = self.s.zones[hand]
            .cards
            .iter()
            .map(|c| self.def.card_name(&self.s.instances[c].card_id))
            .collect();
        let prompt = format!(
            "Choose a card to put on the bottom of your {} ({} left)",
            self.def.zone_name(&self.def.deck_zone),
            m.bottom_left
        );
        self.s.choice = Some(PendingChoice {
            player: p,
            prompt: prompt.clone(),
            options: vec![],
            min: 1,
            max: 1,
            key: MULLIGAN_KEY.into(),
            labels,
            see: false,
            secret: false,
            spaces: vec![],
        });
        self.emit(Event::ChoiceRequested { player: p, prompt });
    }

    fn put_mulligan_card_on_bottom(&mut self, index: usize) {
        let Some(mut m) = self.s.mulligan.clone() else {
            return;
        };
        let p = m.player;
        let (Some(hand), Ok(deck)) = (
            self.zone_index(&self.def.hand_zone, Some(p)),
            self.player_zone(&self.def.deck_zone.clone(), p),
        ) else {
            self.next_mulligan_player();
            return;
        };
        if let Some(&id) = self.s.zones[hand].cards.get(index) {
            self.move_card(id, deck, Position::Bottom, MoveCause::Setup);
            self.note(format!(
                "Player {} puts a card on the bottom of their {}.",
                p + 1,
                self.def.zone_name(&self.def.deck_zone)
            ));
        }
        m.bottom_left = m.bottom_left.saturating_sub(1);
        let done = m.bottom_left == 0 || self.s.zones[hand].cards.is_empty();
        if done {
            m.bottom_left = 0;
        }
        self.s.mulligan = Some(m);
        if done {
            self.next_mulligan_player();
        } else {
            self.ask_mulligan_bottom();
        }
    }

    fn next_mulligan_player(&mut self) {
        let Some(mut m) = self.s.mulligan.clone() else {
            return;
        };
        if m.waiting.is_empty() {
            self.s.mulligan = None;
            self.begin_first_turn();
            return;
        }
        m.player = m.waiting.remove(0);
        self.s.mulligan = Some(m);
        self.ask_mulligan();
    }

    /// After the opening hands are settled: opening deals, starting bonuses
    /// for later players, then the first turn.
    fn begin_first_turn(&mut self) {
        let players = self.s.players.len();
        let first = self.s.first_player;
        let deals = self.def.rules.setup.opening_deals.clone();
        let deck_zone = self.def.deck_zone.clone();
        for d in &deals {
            for p in 0..players {
                let (Ok(deck), Some(to)) = (
                    self.player_zone(&deck_zone, p),
                    self.zone_index(&d.zone, Some(p)),
                ) else {
                    continue;
                };
                for _ in 0..d.count {
                    let Some(&top) = self.s.zones[deck].cards.first() else {
                        break;
                    };
                    self.move_card_as(top, to, Position::Top, MoveCause::Setup, d.face_down);
                }
            }
        }
        let bonus = self.def.rules.setup.later_player_resources.clone();
        for p in (0..players)
            .filter(|p| !self.goes_first(*p))
            .collect::<Vec<_>>()
        {
            for (r, n) in &bonus {
                if self.shared_before(p, r) {
                    continue;
                }
                if let Some(&have) = self.s.players[p].resources.get(r) {
                    self.set_resource(p, r, have + n);
                }
            }
        }
        self.start_bosses();
        for p in 0..players {
            self.start_extras(p);
        }
        self.start_turn(first);
    }

    /// What a handicap or upgrades give at the start of the match.
    fn start_extras(&mut self, p: usize) {
        let Some(h) = self.s.handicaps.get(p).cloned() else {
            return;
        };
        if h.start.is_empty() && h.start_pools.is_empty() && h.start_cards == 0 {
            return;
        }
        self.note(match self.zone_index(BOONS, Some(p)) {
            Some(_) => format!("Player {}'s upgrades apply.", p + 1),
            None => format!("Player {}'s handicap applies.", p + 1),
        });
        self.add_resources(p, &h.start);
        self.add_pools(p, &h.start_pools);
        if h.start_cards > 0 {
            self.draw(p, h.start_cards, MoveCause::Setup);
        }
    }

    /// The handicap the player gets this turn, when its per-turn extras have
    /// begun (round `from_round` or later).
    fn turn_handicap(&self, player: usize) -> Option<crate::setup::opponents::Handicap> {
        let h = self.s.handicaps.get(player)?;
        let round = teams::round(&self.s);
        (round >= h.from_round.unwrap_or(1)).then(|| h.clone())
    }

    fn add_resources(&mut self, player: usize, add: &BTreeMap<String, i64>) {
        for (r, n) in add {
            if let Some(&have) = self.s.players[player].resources.get(r) {
                self.set_resource(player, r, have.saturating_add(*n));
            }
        }
    }

    fn add_pools(&mut self, player: usize, add: &BTreeMap<String, i64>) {
        for (e, n) in add {
            if let Some(&have) = self.s.players[player].pools.get(e) {
                self.set_pool(player, e, have.saturating_add(*n));
            }
        }
    }

    /// Whether a resource is generated or reset during the turn (its
    /// per-turn handicap is added right after, so a reset does not wipe it).
    fn generates(&self, player: usize, resource: &str) -> bool {
        self.def.resource(resource).is_some_and(|r| {
            let d = player_resource(self.def, &self.s, player, &r.data, &r.id);
            d.generation.per_turn != 0 || d.generation.reset_each_turn
        })
    }

    /// Whether an element pool empties during the turn.
    fn pool_empties(&self, element: &str) -> bool {
        self.def
            .pool_settings(element)
            .is_some_and(|d| !d.empty_at_phase.is_empty())
    }

    fn start_turn(&mut self, player: usize) {
        self.s.turn += 1;
        self.s.extra_phases.clear();
        self.s.phase_return = None;
        self.s.turn_draws = 0;
        for p in &mut self.s.players {
            p.plays_this_turn.clear();
            p.uses.retain(|k, _| !k.starts_with("turn:"));
        }
        let before = std::mem::replace(&mut self.s.active_player, player);
        self.emit(Event::TurnStarted {
            player,
            turn: self.s.turn,
        });
        let round = self.def.rules.teams.is_some() && self.team_turn_starts(player, before);
        self.advance_states(before, round);
        self.turn_markets();
        let members = teams::turn_members(self.def, &self.s);
        for &player in &members {
            let Some(h) = self.turn_handicap(player) else {
                continue;
            };
            // Resources and pools that nothing resets this turn get their
            // extra now; the others right after they are made or emptied.
            let res: BTreeMap<String, i64> = h
                .per_turn
                .into_iter()
                .filter(|(r, _)| !self.generates(player, r))
                .collect();
            let pools: BTreeMap<String, i64> = h
                .per_turn_pools
                .into_iter()
                .filter(|(e, _)| !self.pool_empties(e))
                .collect();
            self.add_resources(player, &res);
            self.add_pools(player, &pools);
        }
        if self.def.rules.turn.untap_each_turn {
            let tapped: Vec<InstanceId> = self
                .s
                .instances
                .values()
                .filter(|i| i.tapped && members.contains(&i.controller))
                .map(|i| i.id)
                .collect();
            for id in tapped {
                self.set_card_state(id, crate::setup::model::CardStateKind::Tapped, false);
            }
        }
        self.enter_phase(0);
    }

    /// Whether the rules skip phase `index` on this turn (a phase skipped on
    /// the first turn). The last phase of a turn is never skipped here.
    fn skips_phase(&self, index: usize) -> bool {
        use crate::setup::model::FirstTurnSkip;
        let Some(p) = self.def.rules.phases.get(index) else {
            return false;
        };
        if index + 1 >= self.def.phase_ids().len() {
            return false;
        }
        match p.skip_first_turn {
            None => false,
            Some(FirstTurnSkip::FirstPlayer) => self.s.turn == 1,
            Some(FirstTurnSkip::EveryPlayer) if self.def.rules.teams.is_some() => {
                !self.s.teams.went.contains(&self.s.active_player)
            }
            Some(FirstTurnSkip::EveryPlayer) => self.s.turn as usize <= self.s.players.len(),
        }
    }

    fn enter_phase(&mut self, index: usize) {
        let phases = self.def.phase_ids();
        if self.skips_phase(index) {
            self.note(format!(
                "The {} phase is skipped on the first turn.",
                self.def.phase_name(&phases[index])
            ));
            self.enter_phase(index + 1);
            return;
        }
        self.begin_phase(index);
    }

    /// Start phase `index` (also for an extra phase, which is never skipped).
    fn begin_phase(&mut self, index: usize) {
        let phases = self.def.phase_ids();
        self.s.phase = index;
        let phase = phases[index].clone();
        let player = self.s.active_player;
        self.emit(Event::PhaseStarted {
            player,
            phase: phase.clone(),
        });
        for player in teams::turn_members(self.def, &self.s) {
            self.phase_income(player, &phase);
        }
        self.team_phase_starts();
        self.start_secret();
    }

    /// What a phase gives a player whose turn it is: emptied pools, new
    /// resources and cards.
    fn phase_income(&mut self, player: usize, phase: &str) {
        let first = self.def.phase_ids().first().is_some_and(|p| p == phase);
        let matches = |p: &str| p == phase || (p.is_empty() && first);

        let empty: Vec<String> = self
            .def
            .pools()
            .into_iter()
            .filter(|(id, _)| {
                self.def
                    .pool_settings(id)
                    .is_some_and(|d| !d.empty_at_phase.is_empty() && d.empty_at_phase == phase)
            })
            .map(|(id, _)| id)
            .collect();
        let handicap = self.turn_handicap(player);
        for e in empty {
            self.set_pool(player, &e, 0);
            if let Some(n) = handicap.as_ref().and_then(|h| h.per_turn_pools.get(&e)) {
                self.set_pool(player, &e, *n);
            }
        }

        for r in &self.def.resources {
            let d = player_resource(self.def, &self.s, player, &r.data, &r.id);
            let g = &d.generation;
            if !matches(&g.phase)
                || (g.per_turn == 0 && !g.reset_each_turn)
                || (self.def.team_turns() && self.shared_before(player, &r.id))
            {
                continue;
            }
            let current = self.s.players[player]
                .resources
                .get(&r.id)
                .copied()
                .unwrap_or(0);
            let base = if g.reset_each_turn {
                d.min_value
            } else {
                current
            };
            let id = r.id.clone();
            let extra = handicap
                .as_ref()
                .and_then(|h| h.per_turn.get(&id))
                .copied()
                .unwrap_or(0);
            self.set_resource(player, &id, (base + g.per_turn).saturating_add(extra));
        }

        if matches(&self.def.rules.turn.draw_phase) {
            let skip = self.s.turn == 1 && !self.def.rules.setup.first_turn_draw;
            if skip {
                self.note("The first player does not draw on the first turn.");
            } else if self.def.rules.turn.draw_mode == DrawMode::Automatic {
                self.draw(
                    player,
                    draw_per_turn(self.def, &self.s, player),
                    MoveCause::Draw,
                );
            }
            if let Some(n) = handicap
                .as_ref()
                .map(|h| h.cards_per_turn)
                .filter(|n| *n > 0)
            {
                self.note(format!("Player {} draws {n} extra (handicap).", player + 1));
                self.draw(player, n, MoveCause::Draw);
            }
        }
    }

    /// Whether a card is played face down: its card type and keywords decide,
    /// and the player's wish counts only when they leave it to the player.
    fn played_face_down(&self, id: InstanceId, wish: bool) -> Result<bool, EngineError> {
        let inst = self.instance(id)?;
        match values::play_face(self.def, inst) {
            PlayFace::Down => Ok(true),
            PlayFace::Choice => Ok(wish),
            PlayFace::Up if wish => {
                let ty = self
                    .def
                    .cards
                    .get(&inst.card_id)
                    .map(|c| self.def.type_name(&c.card_type_id))
                    .unwrap_or_default();
                Err(EngineError::Invalid(if self.def.rules.face_down.enabled {
                    format!("{ty} cards are played face up")
                } else {
                    "this game has no face-down cards".into()
                }))
            }
            PlayFace::Up => Ok(false),
        }
    }

    pub(crate) fn is_draw_phase(&self, index: usize) -> bool {
        is_draw_phase(self.def, index)
    }

    pub(crate) fn manual_draws_left(&self) -> u32 {
        manual_draws_left(self.def, &self.s)
    }

    /// Leaving the draw phase with manual draw: draw what is left, when the
    /// rules say the draw is required.
    fn finish_manual_draw(&mut self) {
        let left = self.manual_draws_left();
        if left == 0 || !self.def.rules.turn.draw_required {
            return;
        }
        let player = self.s.active_player;
        self.note(format!(
            "Player {} draws the {} card{} left for this turn.",
            player + 1,
            left,
            if left == 1 { "" } else { "s" }
        ));
        self.s.turn_draws += left;
        self.draw(player, left, MoveCause::Draw);
    }

    /// `finish_manual_draw` for everyone whose turn it is.
    fn finish_draws(&mut self) {
        let active = self.s.active_player;
        for p in teams::turn_members(self.def, &self.s) {
            self.hand_over(p);
            self.finish_manual_draw();
        }
        self.hand_over(active);
    }

    fn next_phase(&mut self, player: usize) -> Result<(), EngineError> {
        let count = self.def.phase_ids().len();
        if self.s.next_turn.is_some() {
            return Err(EngineError::Invalid("the turn is already ending".into()));
        }
        // Extra phases first, then on from where the turn was.
        if !self.s.extra_phases.is_empty() {
            let extra = self.s.extra_phases.remove(0);
            if self.s.phase_return.is_none() {
                self.s.phase_return = Some(self.s.phase + 1);
            }
            self.finish_draws();
            self.expire_phase(self.s.phase);
            self.note(format!(
                "An extra {} phase begins.",
                self.def.phase_name(&self.def.phase_ids()[extra])
            ));
            // Its response window opens again.
            self.s.phase_window = None;
            self.begin_phase(extra);
            return Ok(());
        }
        let following = self.s.phase_return.take().unwrap_or(self.s.phase + 1);
        if following < count {
            self.finish_draws();
            self.expire_phase(self.s.phase);
            self.enter_phase(following);
            return Ok(());
        }
        self.end_turn_now(player)
    }

    /// "Go to phase": jump forward to a later phase of this turn, skipping
    /// the phases between, or (with `None`) end the turn.
    fn skip_to(&mut self, phase: Option<usize>) -> Result<(), EngineError> {
        self.s.extra_phases.clear();
        self.s.phase_return = None;
        match phase {
            Some(i) if i > self.s.phase && i < self.def.phase_ids().len() => {
                self.finish_draws();
                self.expire_phase(self.s.phase);
                self.enter_phase(i);
                Ok(())
            }
            Some(_) => Ok(()),
            None => self.end_turn_now(self.s.active_player),
        }
    }

    /// End the active player's turn from whatever phase it is in.
    fn end_turn_now(&mut self, player: usize) -> Result<(), EngineError> {
        self.finish_draws();
        if self.def.team_turns() {
            // A teammate who already finished may have drawn since: they get
            // to act again instead of the turn being stuck.
            let over = teams::turn_members(self.def, &self.s)
                .into_iter()
                .find(|p| self.check_hand(*p).is_err());
            if let Some(p) = over {
                self.s.teams.ended.retain(|x| *x != p);
                self.s.teams.ready.retain(|x| *x != p);
                self.hand_over(p);
                self.note(format!(
                    "Player {} has too many cards to end the turn and acts now.",
                    p + 1
                ));
                return Ok(());
            }
        } else {
            self.check_hand(player)?;
        }
        if self.def.rules.teams.is_some() {
            self.team_turn_ends();
        }
        let mut next = self.player_after_turn();
        // Extra turns come first, for players still in the match.
        while !self.s.extra_turns.is_empty() {
            let p = self.s.extra_turns.remove(0);
            if self.s.players.get(p).is_some_and(|x| x.outcome.is_none()) {
                self.note(format!("Player {} takes an extra turn.", p + 1));
                next = p;
                break;
            }
        }
        self.expire_phase(self.s.phase);
        self.emit(Event::TurnEnded {
            player: self.s.active_player,
            turn: self.s.turn,
        });
        self.expire_turn();
        // The next turn starts once "end of turn" abilities have resolved.
        self.s.next_turn = Some(next);
        self.turn_limit();
        Ok(())
    }

    /// Whether the player's hand is small enough to end the turn.
    fn check_hand(&self, player: usize) -> Result<(), EngineError> {
        let Some(max) = self.def.rules.turn.max_hand_size else {
            return Ok(());
        };
        if self.def.rules.teams.is_some() && self.s.players[player].outcome.is_some() {
            return Ok(());
        }
        let hand = self.player_zone(&self.def.hand_zone, player)?;
        let n = self.s.zones[hand].cards.len();
        if n > max as usize {
            return Err(EngineError::Invalid(format!(
                "discard down to {max} cards before ending the turn (the hand has {n})"
            )));
        }
        Ok(())
    }

    /// A turn limit: once that many turns have ended, the player with the
    /// most of the resource wins (nobody on a tie or without a resource).
    fn turn_limit(&mut self) {
        let limit = self.def.rules.win_conditions.iter().find_map(|w| match w {
            WinCondition::TurnLimit { turns, resource_id } => Some((*turns, resource_id.clone())),
            _ => None,
        });
        let Some((turns, resource)) = limit else {
            return;
        };
        if self.s.turn < turns || self.s.status != Status::Playing {
            return;
        }
        let alive: Vec<usize> = (0..self.s.players.len())
            .filter(|p| self.s.players[*p].outcome.is_none())
            .collect();
        let mut winners = vec![];
        if let Some(r) = &resource {
            let have = |p: usize| self.s.players[p].resources.get(r).copied().unwrap_or(0);
            // A team counts what its players have between them.
            let amount = |p: usize| {
                if self.def.is_shared(r) {
                    return have(p);
                }
                alive
                    .iter()
                    .filter(|q| self.def.allied(p, **q))
                    .map(|q| have(*q))
                    .sum::<i64>()
            };
            if let Some(best) = alive.iter().map(|p| amount(*p)).max() {
                let top: Vec<usize> = alive
                    .iter()
                    .copied()
                    .filter(|p| amount(*p) == best)
                    .collect();
                if top.iter().all(|p| self.def.allied(top[0], *p)) {
                    winners = top;
                }
            }
        }
        self.s.next_turn = None;
        let reason = match (&resource, winners.as_slice()) {
            (Some(r), [w, ..]) => {
                let reason = format!(
                    "the turn limit ({turns}) was reached with the most {}",
                    self.def.resource_name(r)
                );
                self.win(*w, reason.clone());
                reason
            }
            (Some(r), _) => format!(
                "the turn limit ({turns}) was reached with a tie for the most {}",
                self.def.resource_name(r)
            ),
            (None, _) => format!("the turn limit ({turns}) was reached"),
        };
        let winners = self.whole_teams(winners);
        self.s.status = Status::Finished {
            winners: winners.clone(),
            reason: reason.clone(),
        };
        self.emit(Event::MatchEnded { winners, reason });
    }

    /// Draw `count` cards from the player's deck. Drawing from an empty deck
    /// loses the game if a win condition says so, otherwise nothing happens.
    fn draw(&mut self, player: usize, count: u32, cause: MoveCause) {
        let (Ok(deck), Ok(hand)) = (
            self.player_zone(&self.def.deck_zone.clone(), player),
            self.player_zone(&self.def.hand_zone.clone(), player),
        ) else {
            return;
        };
        for _ in 0..count {
            let Some(&top) = self.s.zones[deck].cards.first() else {
                self.emit(Event::DrawFailed { player });
                let loses = self.def.rules.win_conditions.iter().any(|w| matches!(w, WinCondition::EmptyZoneDraw { zone } if *zone == self.def.deck_zone));
                if loses && self.s.players[player].outcome.is_none() {
                    let reason = format!(
                        "had to draw from an empty {}",
                        self.def.zone_name(&self.def.deck_zone)
                    );
                    self.lose(player, reason);
                }
                return;
            };
            if let Some((k, instead, once)) =
                self.player_replacement(player, PlayerReplaceWhen::Draw)
            {
                if once {
                    self.s.players[player].replacements.remove(k);
                }
                match instead.and_then(|z| self.zone_index(&z, Some(player)).map(|i| (z, i))) {
                    Some((z, to)) => {
                        self.note(format!(
                            "Player {} put the top card of their {} into their {} instead of drawing it.",
                            player + 1,
                            self.def.zone_name(&self.def.deck_zone),
                            self.def.zone_name(&z)
                        ));
                        self.move_card(top, to, Position::Top, MoveCause::Effect);
                    }
                    None => self.note(format!("Player {} drew nothing instead.", player + 1)),
                }
                continue;
            }
            self.move_card(top, hand, Position::Bottom, cause);
        }
    }

    /// The first player-wide "instead" of a player that watches for this.
    fn player_replacement(
        &self,
        player: usize,
        when: PlayerReplaceWhen,
    ) -> Option<(usize, Option<String>, bool)> {
        self.s
            .players
            .get(player)?
            .replacements
            .iter()
            .enumerate()
            .find_map(|(k, r)| (r.when == when).then(|| (k, r.instead.clone(), r.once)))
    }

    fn lose(&mut self, player: usize, reason: String) {
        self.s.players[player].outcome = Some(Outcome::Lost {
            reason: reason.clone(),
        });
        self.emit(Event::PlayerLost { player, reason });
    }

    fn win(&mut self, player: usize, reason: String) {
        self.s.players[player].outcome = Some(Outcome::Won {
            reason: reason.clone(),
        });
        self.emit(Event::PlayerWon { player, reason });
    }

    // ------------------------------------------------------------ commands

    fn own_turn(&self, player: usize) -> Result<(), EngineError> {
        if player != self.s.active_player && !self.s.developer_mode {
            return Err(EngineError::NotYourTurn);
        }
        Ok(())
    }

    /// Leave the phase, or go through the rest of the turn.
    fn go_on(&mut self, end: bool) -> Result<(), EngineError> {
        let turn = self.s.turn;
        if self.responses_on() {
            return self.advance_phase(if end {
                Resume::EndTurn { turn }
            } else {
                Resume::NextPhase { turn }
            });
        }
        let active = self.s.active_player;
        if !end {
            return self.next_phase(active);
        }
        // Abilities that trigger in each phase resolve as it starts. If one
        // needs a choice, the turn stops there.
        loop {
            self.next_phase(active)?;
            self.settle();
            if self.s.turn != turn
                || self.s.choice.is_some()
                || self.s.status != Status::Playing
                || self.s.secret.is_some()
                || self.team_waits()
            {
                break;
            }
        }
        Ok(())
    }

    fn command(&mut self, player: usize, command: &Command) -> Result<(), EngineError> {
        if let Some(c) = &self.s.choice {
            if !matches!(
                command,
                Command::Choose { .. } | Command::TimeOut | Command::Concede
            ) {
                return Err(EngineError::Invalid(format!(
                    "waiting for Player {} to choose: {}",
                    c.player + 1,
                    c.prompt
                )));
            }
        }
        if let Some(p) = &self.s.priority {
            if !matches!(
                command,
                Command::Pass
                    | Command::PlayCard { .. }
                    | Command::Activate { .. }
                    | Command::Choose { .. }
                    | Command::TimeOut
                    | Command::Concede
            ) && !command.is_developer()
            {
                return Err(EngineError::Invalid(format!(
                    "waiting for Player {} to respond or pass",
                    p.player + 1
                )));
            }
        }
        if self.s.fight.is_some()
            && self.s.choice.is_none()
            && self.s.priority.is_none()
            && !matches!(
                command,
                Command::Attack { .. }
                    | Command::Block { .. }
                    | Command::SplitDamage { .. }
                    | Command::FightOn
                    | Command::TimeOut
                    | Command::Concede
            )
            && !command.is_developer()
        {
            return Err(EngineError::Invalid("finish the attack first".into()));
        }
        self.check_secret(player, command)?;
        if secret::picks(&self.s, player) {
            match command {
                Command::PlayCard { .. } => return self.place_secretly(player, command),
                Command::TakeBack { instance } => return self.take_back(player, *instance),
                Command::Pass | Command::TimeOut => return self.done_placing(player),
                _ => {}
            }
        }
        match command {
            Command::TakeBack { .. } => {
                Err(EngineError::Invalid("no card is placed face down".into()))
            }
            Command::Pass => self.pass(player),
            Command::DrawCard => {
                self.check_timing(player, Speed::Normal)?;
                if player != self.s.active_player {
                    return Err(EngineError::NotYourTurn);
                }
                if self.def.rules.turn.draw_mode != DrawMode::Manual {
                    return Err(EngineError::Invalid(
                        "cards are drawn automatically in this game".into(),
                    ));
                }
                if !self.is_draw_phase(self.s.phase) {
                    let id = self.def.rules.turn.draw_phase.clone();
                    let name = if id.is_empty() {
                        self.def
                            .phase_ids()
                            .first()
                            .map(|p| self.def.phase_name(p))
                            .unwrap_or_else(|| "Turn".into())
                    } else {
                        self.def.phase_name(&id)
                    };
                    return Err(EngineError::Invalid(format!(
                        "cards can only be drawn in the {name} phase"
                    )));
                }
                if self.manual_draws_left() == 0 {
                    return Err(EngineError::Invalid(format!(
                        "you have drawn all you may this turn (the draw limit is {})",
                        if self.s.turn == 1 && !self.def.rules.setup.first_turn_draw {
                            0
                        } else {
                            draw_per_turn(self.def, &self.s, player)
                        }
                    )));
                }
                self.s.turn_draws += 1;
                self.draw(player, 1, MoveCause::Draw);
                Ok(())
            }
            Command::Reveal { instance } => {
                self.check_timing(player, Speed::Normal)?;
                if !self.def.rules.face_down.reveal {
                    return Err(EngineError::Invalid(
                        "face-down cards can only be turned face up by abilities in this game"
                            .into(),
                    ));
                }
                let inst = self.instance(*instance)?.clone();
                if inst.controller != player {
                    return Err(EngineError::Invalid("you do not control this card".into()));
                }
                if !inst.face_down {
                    return Err(EngineError::Invalid("this card is already face up".into()));
                }
                if !self.is_play_zone(inst.zone) {
                    return Err(EngineError::Invalid(
                        "only face-down cards in play can be revealed".into(),
                    ));
                }
                self.set_card_state(*instance, CardStateKind::FaceDown, false);
                Ok(())
            }
            Command::NextPhase | Command::EndTurn if self.def.team_turns() => {
                self.own_turn(player)?;
                match self.member_done(player, *command == Command::EndTurn)? {
                    TeamMove::Handed => Ok(()),
                    TeamMove::Phase => self.go_on(false),
                    TeamMove::Turn => self.go_on(true),
                }
            }
            Command::NextPhase | Command::EndTurn => {
                self.own_turn(player)?;
                self.go_on(*command == Command::EndTurn)
            }
            Command::HandOver { player: to } => {
                self.own_turn(player)?;
                if !teams::can_take_over(self.def, &self.s).contains(to) {
                    return Err(EngineError::Invalid(format!(
                        "Player {} is not a teammate who can act in this turn",
                        to + 1
                    )));
                }
                self.s.teams.ready.retain(|p| p != to);
                self.hand_over(*to);
                self.note(format!("Player {} acts now.", to + 1));
                Ok(())
            }
            Command::PlayCard {
                instance,
                zone,
                onto,
                payment,
                pool_payment,
                face_down,
                x,
                materials,
                space,
            } => {
                let args = PlayArgs {
                    space: *space,
                    zone: zone.as_deref(),
                    onto: *onto,
                    payment,
                    materials: (!materials.is_empty()).then_some(materials.as_slice()),
                    pool_payment: if pool_payment.is_empty() {
                        None
                    } else {
                        Some(pool_payment)
                    },
                    x: *x,
                    ..Default::default()
                };
                let plan = self.plan_play(player, *instance, args)?;
                let face_down = self.played_face_down(*instance, *face_down)?;
                self.execute_play(player, *instance, plan, face_down);
                // A response: everyone gets to answer it, so passing starts over.
                self.s.priority = None;
                Ok(())
            }
            Command::Activate {
                instance,
                ability,
                payment,
                pool_payment,
                x,
            } => {
                if self.s.priority.is_none() {
                    self.own_turn(player)?;
                }
                self.activate(player, *instance, ability, payment, pool_payment, *x)?;
                self.s.priority = None;
                Ok(())
            }
            Command::Buy { instance } => self.buy(player, *instance),
            Command::Attack { instance, target } => self.attack(player, *instance, *target),
            Command::Block { instance, attacker } => self.block(player, *instance, *attacker),
            Command::SplitDamage { attacker, amounts } => {
                self.split_damage(player, *attacker, amounts)
            }
            Command::FightOn => self.fight_on(player),
            Command::Choose { options } => self.choose(player, options),
            Command::TimeOut => self.time_out(player),
            Command::Discard { instance } => {
                self.own_turn(player)?;
                let inst = self.instance(*instance)?.clone();
                let hand = self.player_zone(&self.def.hand_zone.clone(), player)?;
                if inst.zone != hand {
                    return Err(EngineError::Invalid(
                        "only cards in your hand can be discarded".into(),
                    ));
                }
                let max = self.def.rules.turn.max_hand_size;
                if !max.is_some_and(|m| self.s.zones[hand].cards.len() > m as usize) {
                    return Err(EngineError::Invalid(
                        "you can only discard while your hand is over the maximum size".into(),
                    ));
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
            Command::MoveCard {
                instance,
                zone,
                owner,
                position,
            } => {
                self.instance(*instance)?;
                if let Some(o) = owner {
                    self.check_player(*o)?;
                }
                let z = self.def.zone(zone).ok_or_else(|| {
                    EngineError::Invalid(format!("zone \"{zone}\" is not part of this game"))
                })?;
                let owner = if z.shared {
                    None
                } else {
                    Some(owner.unwrap_or(self.s.instances[instance].owner))
                };
                let to = self.zone_index(zone, owner).ok_or_else(|| {
                    EngineError::Invalid(format!("zone \"{zone}\" is not part of this game"))
                })?;
                self.detach(*instance);
                self.move_card(*instance, to, *position, MoveCause::Developer);
                Ok(())
            }
            Command::Shuffle { zone, owner } => {
                let to = self.zone_index(zone, *owner).ok_or_else(|| {
                    EngineError::Invalid(format!("zone \"{zone}\" is not part of this game"))
                })?;
                self.shuffle(to);
                Ok(())
            }
            Command::AdjustResource {
                player: p,
                resource,
                amount,
            } => {
                self.check_player(*p)?;
                if self.def.resource(resource).is_none() {
                    return Err(EngineError::Invalid(format!(
                        "resource {resource} is not part of this game"
                    )));
                }
                let now = self.s.players[*p]
                    .resources
                    .get(resource)
                    .copied()
                    .unwrap_or(0);
                self.set_resource(*p, resource, now.saturating_add(*amount));
                Ok(())
            }
            Command::AdjustPool {
                player: p,
                element,
                amount,
            } => {
                self.check_player(*p)?;
                if !self.def.is_pool(element) {
                    return Err(EngineError::Invalid(format!(
                        "element {element} is not part of this game"
                    )));
                }
                let now = self.s.players[*p].pools.get(element).copied().unwrap_or(0);
                self.set_pool(*p, element, now.saturating_add(*amount));
                Ok(())
            }
            Command::SetCardState {
                instance,
                state,
                value,
            } => {
                self.instance(*instance)?;
                self.set_card_state(*instance, *state, *value);
                Ok(())
            }
            Command::SetState { state, value } => {
                if states::find(self.def, state).is_none() {
                    return Err(EngineError::Invalid(format!(
                        "match state \"{state}\" is not part of this game"
                    )));
                }
                self.change_state(state, *value);
                Ok(())
            }
            Command::SetValue {
                instance,
                field,
                value,
            } => {
                let inst = self.instance(*instance)?.clone();
                if !crate::setup::validate::is_slug(field) {
                    return Err(EngineError::Invalid(format!(
                        "\"{field}\" is not a field key"
                    )));
                }
                let from = self.value(&inst, field).unwrap_or(Value::Null);
                let entry = self.s.instances.get_mut(instance).expect("checked above");
                if value.is_null() {
                    entry.overrides.remove(field);
                } else {
                    entry.overrides.insert(field.clone(), value.clone());
                }
                let to = self
                    .value(&self.s.instances[instance], field)
                    .unwrap_or(Value::Null);
                if from != to {
                    let card_id = Some(inst.card_id.clone());
                    self.emit(Event::ValueChanged {
                        instance: Some(*instance),
                        card_id,
                        field: field.clone(),
                        from,
                        to,
                    });
                }
                Ok(())
            }
        }
    }

    fn check_player(&self, p: usize) -> Result<(), EngineError> {
        if p >= self.s.players.len() {
            return Err(EngineError::Invalid(format!(
                "there is no player {}",
                p + 1
            )));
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
            .ok_or_else(|| {
                EngineError::Invalid("the game rules have no zone with the Discard role".into())
            })?;
        self.player_zone(&id, player)
    }

    // ------------------------------------------------------------ after each action

    /// Everything that follows an action: ongoing abilities, state checks,
    /// triggered abilities and the stack, win conditions.
    fn after_action(&mut self) {
        self.settle();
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
                if inst.attached_to.is_some()
                    || self.def.zone(&zone.zone_id).map(|z| z.role) != Some(ZoneRole::Play)
                {
                    continue;
                }
                for c in &checks {
                    let Some(v) = self.value(inst, &c.field).as_ref().and_then(def::number) else {
                        continue;
                    };
                    if v <= c.at_or_below {
                        let to_discard =
                            self.def.zone(&c.move_to).map(|z| z.role) == Some(ZoneRole::Discard);
                        if to_discard {
                            match values::indestructible_for_checks(inst) {
                                Some(false) => continue,
                                // Stat changes still destroy it: only when the
                                // value is lethal with its damage taken away.
                                Some(true)
                                    if self.damage_on(inst, &c.field) + v > c.at_or_below =>
                                {
                                    continue
                                }
                                _ => {}
                            }
                        }
                        if let Some(to) = self.zone_index(&c.move_to, Some(inst.owner)) {
                            if to != inst.zone && !self.stays_anyway(*id, inst.zone, to) {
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
            for (id, to) in &moves {
                let from = self.s.instances[id].zone;
                if self.ask_replacement_choice(*id, from, *to) {
                    return;
                }
            }
            for (id, to) in moves {
                self.move_card(id, to, Position::Top, MoveCause::StateCheck);
            }
        }
        self.note("State checks stopped after 100 rounds; check the rules for checks that keep moving cards.");
    }

    /// The damage on a card's number field: how far its current base value
    /// is below the printed one.
    fn damage_on(&self, inst: &CardInstance, field: &str) -> i64 {
        let base = values::base_value(self.def, inst, field)
            .as_ref()
            .and_then(def::number);
        let printed = self
            .def
            .cards
            .get(&inst.card_id)
            .and_then(|c| c.values.get(field))
            .and_then(def::number);
        match (base, printed) {
            (Some(b), Some(p)) if b < p => p - b,
            _ => 0,
        }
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
                        if self.s.players[p]
                            .resources
                            .get(resource_id)
                            .is_some_and(|v| v <= value)
                        {
                            let reason =
                                format!("{} reached {value}", self.def.resource_name(resource_id));
                            self.lose(p, reason);
                            break;
                        }
                    }
                    WinCondition::ResourceAtOrAbove { resource_id, value } => {
                        if self.s.players[p]
                            .resources
                            .get(resource_id)
                            .is_some_and(|v| v >= value)
                        {
                            let reason =
                                format!("{} reached {value}", self.def.resource_name(resource_id));
                            self.win(p, reason);
                            break;
                        }
                    }
                    WinCondition::Condition {
                        condition,
                        result,
                        description,
                    } => {
                        // Not before the first turn (while mulligans are
                        // decided, nothing is on the table yet).
                        if self.s.turn == 0 {
                            continue;
                        }
                        let eval = conditions::Eval {
                            def: self.def,
                            s: &self.s,
                            ctx: conditions::Ctx {
                                controller: p,
                                ..Default::default()
                            },
                            lua: Some(&self.lua),
                        };
                        let (mut pay, mut fails, mut notes) = (BTreeMap::new(), vec![], vec![]);
                        if !eval.eval(condition, &mut pay, &mut fails, &mut notes) {
                            continue;
                        }
                        let reason = if description.trim().is_empty() {
                            eval.describe(condition)
                        } else {
                            description.trim().to_string()
                        };
                        match result {
                            crate::setup::model::WinResult::Win => self.win(p, reason),
                            crate::setup::model::WinResult::Lose => self.lose(p, reason),
                        }
                        break;
                    }
                    // Checked when a draw fails or a turn ends; custom
                    // conditions need effects.
                    WinCondition::EmptyZoneDraw { .. }
                    | WinCondition::Custom { .. }
                    | WinCondition::TurnLimit { .. } => {}
                }
            }
        }
    }

    /// A team wins together, also with players who are out.
    fn whole_teams(&self, winners: Vec<usize>) -> Vec<usize> {
        if self.def.rules.teams.is_none() {
            return winners;
        }
        (0..self.s.players.len())
            .filter(|p| winners.iter().any(|w| self.def.allied(*w, *p)))
            .collect()
    }

    fn finish_if_decided(&mut self) {
        let players = &self.s.players;
        let winners: Vec<usize> = players
            .iter()
            .filter(|p| matches!(p.outcome, Some(Outcome::Won { .. })))
            .map(|p| p.index)
            .collect();
        let remaining: Vec<usize> = players
            .iter()
            .filter(|p| p.outcome.is_none())
            .map(|p| p.index)
            .collect();
        let one_team = |p: &[usize]| p.iter().all(|x| self.def.allied(p[0], *x));
        let teams = self.def.rules.teams.is_some();
        let (winners, reason) = if !winners.is_empty() {
            (winners, "a player met a win condition".to_string())
        } else if teams && !remaining.is_empty() && one_team(&remaining) {
            (remaining, "every other team lost".to_string())
        } else if players.len() > 1 && remaining.len() == 1 {
            (remaining, "every other player lost".to_string())
        } else if remaining.is_empty() {
            (vec![], "no player is left".to_string())
        } else {
            return;
        };
        let winners = self.whole_teams(winners);
        self.s.status = Status::Finished {
            winners: winners.clone(),
            reason: reason.clone(),
        };
        self.emit(Event::MatchEnded { winners, reason });
    }
}
