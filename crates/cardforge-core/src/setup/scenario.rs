//! Scenarios: boards a creator sets up by hand (or saves from a test match)
//! and starts matches from.
//!
//! A scenario is a setup item holding the cards on the board, what each
//! player has and whose turn it is. The engine places all of it before the
//! match begins ([`crate::engine::MatchSetup::board`]); nothing here is
//! specific to one game, so zones, resources and card values are the
//! project's own.

use crate::engine::{
    Modifier, PlayerCostChange, PlayerReplacement, Remembered, Scheduled, Space, TeamPlay,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Most cards one scenario can place (copies counted).
pub const MAX_SCENARIO_CARDS: usize = 4_000;
const MAX_TURN: u32 = 9_999;
const MAX_PLAYERS: usize = 8;
const MAX_COUNTER_NAME: usize = 60;
const MAX_DESCRIPTION: usize = 4_000;
const MAX_HINT: usize = 1_000;
const MAX_AMOUNT: i64 = 1_000_000_000;

/// The stored document of a scenario (`SetupKind::Scenario`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ScenarioData {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The turn the match starts in, counting every player's turns.
    pub turn: u32,
    pub active_player: usize,
    /// The phase the match starts in, with everything that happens at its
    /// start already done. `None`: the turn begins as usual, so its start
    /// effects, resources and draws happen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// By player; players left out start with nothing changed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<ScenarioPlayer>,
    /// Every placed card. Within a zone, the first one is on top.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<ScenarioCard>,
    /// Values custom effects kept (`cardforge.state`), from a saved board.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub scratch: BTreeMap<String, Value>,
    /// Match-wide states by id, as the engine keeps them; the others start
    /// as the rules say.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, i64>,
    /// With `numbers` only: steps waiting for a later moment.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scheduled: Vec<Scheduled>,
    /// How each boss stood, on a board kept to go on from.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bosses: super::boss::Bosses,
    /// From a saved board: whose turns came and who is done, with teams.
    #[serde(default, skip_serializing_if = "TeamPlay::is_unused")]
    pub teams: TeamPlay,
    /// From a saved board: the secret phase it starts in was played already.
    #[serde(default, skip_serializing_if = "no")]
    pub secret_done: bool,
    /// Set for a board taken from the middle of a match whose later moves
    /// are played on it (card tests): every card keeps its number, its `key`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbers: Option<Numbers>,
    /// Players solve this board by winning before the turn ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub puzzle: Option<PuzzleData>,
    /// Leads new players through a match step by step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tutorial: Option<super::tutorial::TutorialData>,
}

/// What makes a scenario a puzzle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PuzzleData {
    /// Shown when the player asks for it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// Written by an export: the puzzle's place among the others. A project
    /// goes by the order of its list instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<u32>,
}

/// The next numbers the match would have given out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Numbers {
    pub instance: u32,
    pub id: u64,
}

impl Default for ScenarioData {
    fn default() -> Self {
        ScenarioData {
            description: String::new(),
            turn: 1,
            active_player: 0,
            phase: None,
            players: vec![],
            cards: vec![],
            scratch: BTreeMap::new(),
            states: BTreeMap::new(),
            scheduled: vec![],
            bosses: Default::default(),
            teams: TeamPlay::default(),
            secret_done: false,
            numbers: None,
            puzzle: None,
            tutorial: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ScenarioPlayer {
    /// Resource id -> amount; the others keep their starting amount.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub resources: BTreeMap<String, i64>,
    /// Element id -> amount in the player's pool.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pools: BTreeMap<String, i64>,
    /// A saved deck, shuffled under the cards placed in the deck zone.
    /// `None`: the deck picked when the match starts, unless cards are
    /// placed in the deck zone (then those are the whole deck).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_id: Option<String>,
    /// Cards drawn from the deck on top of the cards placed in the hand.
    #[serde(skip_serializing_if = "is_zero")]
    pub draw: u32,
    /// From a saved board: what the player already did this turn and the
    /// changes on them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plays_this_turn: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub uses: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cost_changes: Vec<PlayerCostChange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replacements: Vec<PlayerReplacement>,
    /// Cards they drew themselves this turn (games with manual draws).
    #[serde(skip_serializing_if = "is_zero")]
    pub turn_draws: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

fn one() -> u32 {
    1
}

fn no(b: &bool) -> bool {
    !*b
}

/// One placed card (or several identical ones).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScenarioCard {
    pub card_id: String,
    /// The player whose zone it is in (for a shared zone: its owner).
    #[serde(default)]
    pub player: usize,
    pub zone: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub copies: u32,
    /// Names the card inside the scenario, so others can be attached to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<u32>,
    /// The `key` of the card it is attached to (it goes to that card's zone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<u32>,
    /// Whose card it is, when that is not `player`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<usize>,
    /// Who controls it, when that is not `player`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<usize>,
    /// The card is its owner's leader.
    #[serde(default, skip_serializing_if = "no")]
    pub leader: bool,
    #[serde(default, skip_serializing_if = "no")]
    pub tapped: bool,
    #[serde(default, skip_serializing_if = "no")]
    pub face_down: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, i64>,
    /// Values that replace the printed ones (a damaged card's Health).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Value>,
    /// Its X, for cards played with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i64>,
    #[serde(default, skip_serializing_if = "no")]
    pub token: bool,
    /// From a saved board: changes effects made to it. Cards named inside
    /// are `key`s.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Modifier>,
    /// From a saved board: abilities it used this turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_base: Option<usize>,
    #[serde(default, skip_serializing_if = "no")]
    pub from_secondary: bool,
    /// A market's card that belongs to nobody. Cards placed in a market's
    /// zones always do.
    #[serde(default, skip_serializing_if = "no")]
    pub common: bool,
    /// From a saved board: what it remembers. Cards named inside are `key`s.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub memory: BTreeMap<String, Remembered>,
    /// The space of the board it stands on (the first copy, with several).
    /// Missing, or no longer there: the first free one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Space>,
    /// It came into play this turn, so with the combat system it can't
    /// attack yet.
    #[serde(default, skip_serializing_if = "no")]
    pub just_arrived: bool,
}

impl ScenarioCard {
    pub fn new(card_id: impl Into<String>, player: usize, zone: impl Into<String>) -> Self {
        ScenarioCard {
            card_id: card_id.into(),
            player,
            zone: zone.into(),
            copies: 1,
            key: None,
            attached_to: None,
            owner: None,
            controller: None,
            leader: false,
            tapped: false,
            face_down: false,
            counters: BTreeMap::new(),
            values: BTreeMap::new(),
            x: None,
            token: false,
            changes: vec![],
            used: vec![],
            copied_from: None,
            control_base: None,
            from_secondary: false,
            common: false,
            memory: BTreeMap::new(),
            place: None,
            just_arrived: false,
        }
    }

    pub fn owner(&self) -> usize {
        self.owner.unwrap_or(self.player)
    }

    pub fn controller(&self) -> usize {
        self.controller.unwrap_or(self.player)
    }
}

/// A copy of a scenario kept with the match that started from it, so the
/// match replays the same after the scenario is edited or deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioSnapshot {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub data: ScenarioData,
}

/// Check the parts that do not depend on the project (its zones, cards and
/// resources are checked where they are used).
pub fn validate(d: &ScenarioData) -> Result<(), String> {
    if d.description.chars().count() > MAX_DESCRIPTION {
        return Err(format!(
            "the description can be at most {MAX_DESCRIPTION} characters"
        ));
    }
    if let Some(p) = &d.puzzle {
        if p.hint.chars().count() > MAX_HINT {
            return Err(format!("a hint can be at most {MAX_HINT} characters"));
        }
        // Everyone has to meet the same board.
        if d.players.iter().any(|x| x.deck_id.is_some()) {
            return Err(
                "a puzzle cannot use a saved deck; place the cards that matter in the deck instead"
                    .into(),
            );
        }
    }
    if let Some(t) = &d.tutorial {
        super::tutorial::validate(t)?;
        if d.puzzle.is_some() {
            return Err("a scenario is a puzzle or a tutorial, not both".into());
        }
        if d.players.iter().any(|x| x.deck_id.is_some()) {
            return Err(
                "a tutorial cannot use a saved deck, because the cards come in a fixed order; place them in the deck instead"
                    .into(),
            );
        }
    }
    if !(1..=MAX_TURN).contains(&d.turn) {
        return Err(format!("the turn must be 1 to {MAX_TURN}"));
    }
    if d.players.len() > MAX_PLAYERS || d.active_player >= MAX_PLAYERS {
        return Err(format!("a scenario has at most {MAX_PLAYERS} players"));
    }
    let amounts = d.players.iter().flat_map(|p| {
        p.resources
            .values()
            .chain(p.pools.values())
            .copied()
            .collect::<Vec<_>>()
    });
    if amounts
        .chain(d.cards.iter().flat_map(|c| c.counters.values().copied()))
        .any(|n| n.abs() > MAX_AMOUNT)
    {
        return Err("an amount is too large".into());
    }
    if d.players
        .iter()
        .any(|p| p.draw as usize > MAX_SCENARIO_CARDS)
    {
        return Err("a player draws too many cards".into());
    }
    let total: usize = d.cards.iter().map(|c| c.copies as usize).sum();
    if total > MAX_SCENARIO_CARDS {
        return Err(format!(
            "a scenario can place at most {MAX_SCENARIO_CARDS} cards"
        ));
    }
    if d.numbers.is_some() && d.cards.iter().any(|c| c.key.is_none()) {
        return Err("every card needs its number".into());
    }
    let mut hosts: HashMap<u32, Option<u32>> = HashMap::new();
    let mut leaders = HashSet::new();
    for c in &d.cards {
        if c.copies == 0 {
            return Err("a placed card needs at least 1 copy".into());
        }
        if c.copies > 1 && (c.key.is_some() || c.leader) {
            return Err("a leader, or a card others attach to, is placed one at a time".into());
        }
        if [Some(c.player), c.owner, c.controller, c.control_base]
            .iter()
            .flatten()
            .any(|p| *p >= MAX_PLAYERS)
        {
            return Err(format!("a scenario has at most {MAX_PLAYERS} players"));
        }
        if c.counters
            .keys()
            .any(|k| k.trim().is_empty() || k.chars().count() > MAX_COUNTER_NAME)
        {
            return Err(format!(
                "a counter needs a name of 1 to {MAX_COUNTER_NAME} characters"
            ));
        }
        if c.leader && !leaders.insert(c.owner()) {
            return Err(format!("player {} has two leaders", c.owner() + 1));
        }
        if let Some(k) = c.key {
            if hosts.insert(k, c.attached_to).is_some() {
                return Err("two placed cards have the same key".into());
            }
        }
    }
    for c in &d.cards {
        let mut at = c.attached_to;
        let mut steps = 0;
        while let Some(k) = at {
            at = match hosts.get(&k) {
                Some(next) => *next,
                None => return Err("a card is attached to one that is not in the scenario".into()),
            };
            steps += 1;
            if steps > hosts.len() {
                return Err("cards cannot be attached to each other in a circle".into());
            }
        }
    }
    Ok(())
}

/// Placed cards whose card was deleted or is in the trash.
pub(crate) fn missing_cards(d: &ScenarioData, state: &super::refs::State) -> usize {
    // Checks that loaded the setup without its cards cannot tell.
    if state.cards.is_empty() {
        return 0;
    }
    let live: HashSet<&str> = state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| c.id.as_str())
        .collect();
    d.cards
        .iter()
        .filter(|c| {
            let id = super::back::front_of(&c.card_id).unwrap_or(&c.card_id);
            !live.contains(id)
        })
        .count()
}
