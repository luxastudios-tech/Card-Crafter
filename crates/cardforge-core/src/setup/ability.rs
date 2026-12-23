//! Abilities: effects as structured data, attached to cards (through an
//! Abilities field) and to keywords (as their behavior).
//!
//! An ability says when it happens (trigger), whether it happens
//! (condition), what it costs (activated abilities), what it affects
//! (targets) and what it does (steps that call effects from the registry).
//! Nothing here knows about a particular game: zones, fields, resources and
//! elements are all named by the creator's own keys and ids.

use super::model::{Comparison, Condition, Owner, Speed};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const ABILITY_VERSION: u32 = 1;

fn version_one() -> u32 {
    ABILITY_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ability {
    #[serde(default = "version_one")]
    pub ability_version: u32,
    /// Stable within the card or keyword (the editor uses a UUID).
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub trigger: Trigger,
    /// Checked when the ability triggers or is activated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
    /// Activated abilities only.
    #[serde(default, skip_serializing_if = "AbilityCost::is_empty")]
    pub cost: AbilityCost,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<TargetSpec>,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// Tap the ability's card once the ability has resolved (whatever its
    /// trigger, and also when the card is already tapped).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tap_after: bool,
    /// Marks the ability as an attack, so the game rules' combat settings
    /// can allow or forbid it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<CombatRole>,
    /// Optional rules text written by the creator.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// How often it may be used or trigger (activated and triggered
    /// abilities).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<UseLimit>,
    /// Triggered abilities only: the zone this card must be in for the
    /// ability to trigger on other cards, turns, phases and resources, such
    /// as a leader zone. None: any Play zone. Abilities about this card
    /// itself work wherever it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub works_in: Option<String>,
    /// A copy of this shared ability (see `setup::linked`), kept equal to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// "Once per turn", "twice per game", "once per turn for all copies".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UseLimit {
    #[serde(default)]
    pub per: LimitPer,
    #[serde(default = "one")]
    pub count: u32,
    /// Counted for every copy of the card its controller has (by card
    /// name), not for each copy on its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_name: bool,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LimitPer {
    #[default]
    Turn,
    Game,
}

/// Which cards an event must be about. `who` is relative to the ability's
/// card ("this") and its controller.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SourceFilter {
    pub who: SourceWho,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_type_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword_id: Option<String>,
    /// A tag in any of the card's tag fields, such as a subtype
    /// (case-insensitive).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Only cards matching what the ability's card remembers ("a creature
    /// of the chosen element").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryTest>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceWho {
    /// The ability's own card.
    #[default]
    This,
    /// Any card the ability's controller controls (including this one).
    Mine,
    /// Any card an opponent controls.
    Opponents,
    Any,
    /// Any card a teammate controls.
    Allies,
    /// Any card the controller or a teammate controls.
    Team,
}

/// What "deals damage" counts: damage to cards, to players, or either.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DamageTo {
    #[default]
    Any,
    Cards,
    Players,
}

impl DamageTo {
    pub fn is_any(&self) -> bool {
        *self == DamageTo::Any
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "camelCase", deny_unknown_fields)]
pub enum Trigger {
    /// A card is played (by default: this card).
    Played {
        #[serde(default)]
        source: SourceFilter,
    },
    EntersZone {
        #[serde(default)]
        zone: Option<String>,
        #[serde(default)]
        source: SourceFilter,
    },
    LeavesZone {
        #[serde(default)]
        zone: Option<String>,
        #[serde(default)]
        source: SourceFilter,
    },
    Drawn {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A player buys a card from a market.
    Bought {
        #[serde(default)]
        source: SourceFilter,
    },
    /// Moves from a Play zone to a Discard zone.
    Destroyed {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A face-down card is turned face up (by default: this card).
    TurnedFaceUp {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A double-sided card flips (by default: this card), to either side or
    /// only to its back side (`toBack: true`) or its front (`false`).
    Flipped {
        #[serde(default)]
        source: SourceFilter,
        #[serde(default, rename = "toBack", skip_serializing_if = "Option::is_none")]
        to_back: Option<bool>,
    },
    TurnStarts {
        #[serde(default)]
        whose: Owner,
    },
    TurnEnds {
        #[serde(default)]
        whose: Owner,
    },
    PhaseStarts {
        phase: String,
        #[serde(default)]
        whose: Owner,
    },
    ValueChanged {
        field: String,
        #[serde(default)]
        source: SourceFilter,
    },
    /// Counters on a card change; `name` empty: any counter. `added`:
    /// only when counters are put on (true) or removed (false).
    CounterChanged {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        added: Option<bool>,
        #[serde(default)]
        source: SourceFilter,
    },
    #[serde(rename_all = "camelCase")]
    ResourceChanged {
        resource_id: String,
        #[serde(default)]
        whose: Owner,
    },
    /// A card (by default: this card) deals damage with "deal damage", to
    /// a card or a player. "trigger" is the damaged card.
    DealsDamage {
        #[serde(default)]
        source: SourceFilter,
        #[serde(default, skip_serializing_if = "DamageTo::is_any")]
        to: DamageTo,
    },
    /// A card (by default: this card) is dealt damage. "trigger" is the card
    /// that dealt it, when a card did.
    Damaged {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A card (by default: this card) attacks: one of its attack abilities
    /// goes on the stack. "trigger" is the card attacked, when it is a card.
    Attacks {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A card (by default: this card) is chosen to block. "trigger" is the
    /// attacking card.
    Blocks {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A card's attack (by default: this card's) is blocked. "trigger" is
    /// the blocking card.
    Blocked {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A card (by default: this card) moves to another space of the board.
    MovedOnBoard {
        #[serde(default)]
        source: SourceFilter,
    },
    /// A match-wide state changes: to any value, to one value, or (a
    /// number) up to `reaches` or past it.
    StateChanged {
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reaches: Option<i64>,
    },
    /// A player uses it. Works while the card is in `zone` (default: any Play zone).
    #[serde(rename_all = "camelCase")]
    Activated {
        #[serde(default)]
        once_per_turn: bool,
        #[serde(default)]
        zone: Option<String>,
        /// Response: may also be used in response (a "quick effect").
        #[serde(default, skip_serializing_if = "Speed::is_normal")]
        speed: Speed,
        /// May be used while the card is face down (a trap); using it turns
        /// the card face up first.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_face_down: bool,
    },
    /// No trigger: its steps apply continuously while the card is in `zone`
    /// (default: any Play zone). Only modifier effects are allowed.
    Ongoing {
        #[serde(default)]
        zone: Option<String>,
    },
}

impl Trigger {
    pub fn source(&self) -> Option<&SourceFilter> {
        match self {
            Trigger::Played { source }
            | Trigger::EntersZone { source, .. }
            | Trigger::LeavesZone { source, .. }
            | Trigger::Drawn { source }
            | Trigger::Bought { source }
            | Trigger::Destroyed { source }
            | Trigger::TurnedFaceUp { source }
            | Trigger::Flipped { source, .. }
            | Trigger::ValueChanged { source, .. }
            | Trigger::CounterChanged { source, .. }
            | Trigger::DealsDamage { source, .. }
            | Trigger::Damaged { source }
            | Trigger::Attacks { source }
            | Trigger::Blocks { source }
            | Trigger::Blocked { source }
            | Trigger::MovedOnBoard { source } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct AbilityCost {
    /// Resource id -> amount.
    pub resources: BTreeMap<String, i64>,
    /// Element id (or "any") -> amount, paid with the card type's payment method.
    pub elements: BTreeMap<String, i64>,
    /// Tap the ability's card (it must be untapped).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tap: bool,
    /// Pay X more of a resource or an element: the player picks X when
    /// using the ability, and its steps read it as `{"$x": "ability"}`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<XCost>,
}

impl AbilityCost {
    pub fn is_empty(&self) -> bool {
        self.resources.is_empty() && self.elements.is_empty() && !self.tap && self.x.is_none()
    }
}

/// "Pay X": an amount the player picks when using an ability, paid in one
/// resource or one element (or "any" element).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct XCost {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    /// Smallest X (default 0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    /// Largest X (default: what the player can pay, at most 99).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

/// Which cards a filter matches. Unset parts match anything.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardFilter {
    /// Zone key; unset means any Play zone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// Whose cards, relative to the ability's controller.
    #[serde(skip_serializing_if = "is_any")]
    pub owner: FilterOwner,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_type_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword_id: Option<String>,
    /// A specific card from the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_id: Option<String>,
    /// A tag in any of the card's tag fields (case-insensitive).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<FieldTest>,
    /// Leave out the ability's own card.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exclude_self: bool,
    /// Only tapped (true) or untapped (false) cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tapped: Option<bool>,
    /// Only face-down (true) or face-up (false) cards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face_down: Option<bool>,
    /// Only cards showing their back side (true) or their front (false).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flipped: Option<bool>,
    /// "Only if": a condition each matching card must also meet. Inside it,
    /// `candidate` names the card being considered, and `this` the
    /// ability's card, so a filter can compare the two (an attacker without
    /// Flying cannot pick a defender with Flying).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<Box<Condition>>,
    /// Only the top N cards of the zone (index 0 is the top), such as
    /// "look at the top 3 cards of your deck".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<u32>,
    /// Leave out cards chosen for these earlier target groups ("the rest").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// Only cards matching what the ability's card remembers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryTest>,
    /// Only cards standing here compared with another card (games with a
    /// board).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near: Option<super::board::NearTest>,
    /// Only cards in this lane or column, counted from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lane: Option<u32>,
}

fn is_any(o: &FilterOwner) -> bool {
    *o == FilterOwner::Any
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterOwner {
    #[serde(rename = "self")]
    Mine,
    Opponent,
    #[default]
    Any,
    /// Teammates, without the player themselves.
    Ally,
    /// The player and their teammates.
    Team,
}

impl From<FilterOwner> for Owner {
    fn from(o: FilterOwner) -> Owner {
        match o {
            FilterOwner::Mine => Owner::Mine,
            FilterOwner::Opponent => Owner::Opponent,
            FilterOwner::Any => Owner::Any,
            FilterOwner::Ally => Owner::Ally,
            FilterOwner::Team => Owner::Team,
        }
    }
}

impl From<Owner> for FilterOwner {
    fn from(o: Owner) -> FilterOwner {
        match o {
            Owner::Mine => FilterOwner::Mine,
            Owner::Opponent => FilterOwner::Opponent,
            Owner::Any => FilterOwner::Any,
            Owner::Ally => FilterOwner::Ally,
            Owner::Team => FilterOwner::Team,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldTest {
    pub field: String,
    #[serde(default)]
    pub comparison: Comparison,
    pub value: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetKind {
    #[default]
    Card,
    Player,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Chooser {
    /// The ability's controller picks.
    #[default]
    Controller,
    /// An opponent picks.
    Opponent,
    /// The engine picks at random (seeded).
    Random,
    /// Every matching card or player, no choice.
    All,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountRange {
    pub min: u32,
    pub max: u32,
}

impl Default for CountRange {
    fn default() -> Self {
        CountRange { min: 1, max: 1 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetSpec {
    /// Name steps use to refer to these targets (a-z, 0-9, _).
    pub key: String,
    #[serde(default)]
    pub kind: TargetKind,
    /// Card targets.
    #[serde(default)]
    pub filter: CardFilter,
    /// Player targets.
    #[serde(default)]
    pub player: FilterOwner,
    #[serde(default)]
    pub count: CountRange,
    #[serde(default)]
    pub chooser: Chooser,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt: String,
    /// The chosen card blocks an attack. When the game rules turn blocking
    /// off, this target has no candidates (nothing is chosen).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub block: bool,
    /// The chooser sees the cards offered, even in zones they may not see
    /// (searching a deck, looking at the top cards). Nobody else does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub see: bool,
}

/// What kind of attack an ability is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CombatRole {
    /// Attacks a card (a creature).
    AttackCard,
    /// Attacks a player directly.
    AttackPlayer,
}

/// A number parameter given as `{"$counters": "name", "of": "this"}`: how
/// many counters of that name the card has.
pub const COUNTERS_REF: &str = "$counters";

/// Names a step can use for what it acts on, besides target keys.
pub const REF_THIS: &str = "this";
pub const REF_CONTROLLER: &str = "controller";
pub const REF_OPPONENT: &str = "opponent";
/// The controller's teammates, and the whole team. No target key can be
/// spelled like these (keys have no capitals), so older abilities keep
/// their own "allies" and "team" groups.
pub const REF_ALLIES: &str = "yourAllies";
pub const REF_TEAM: &str = "yourTeam";
pub const REF_TRIGGER: &str = "trigger";
pub const REF_TRIGGER_PLAYER: &str = "triggerPlayer";
pub const REF_EACH: &str = "each";
/// Inside a card filter's condition: the card the filter is looking at.
pub const REF_CANDIDATE: &str = "candidate";
pub const RESERVED_REFS: [&str; 9] = [
    REF_THIS,
    REF_CONTROLLER,
    REF_OPPONENT,
    REF_ALLIES,
    REF_TEAM,
    REF_TRIGGER,
    REF_TRIGGER_PLAYER,
    REF_EACH,
    REF_CANDIDATE,
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub enum Step {
    /// Run an effect from the registry. Parameter values may be literals,
    /// `{"$param": "key"}` (a keyword parameter) or
    /// `{"$field": "key", "of": "this"}` (a card's current value).
    Effect {
        effect: String,
        #[serde(default)]
        params: Map<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    If {
        condition: Condition,
        #[serde(default)]
        then: Vec<Step>,
        #[serde(default, rename = "else", skip_serializing_if = "Vec::is_empty")]
        otherwise: Vec<Step>,
    },
    /// Run the steps once per target in `target`, which the steps call "each".
    ForEach { target: String, steps: Vec<Step> },
    /// "You may (pay a cost to) do this": the controller says yes or no
    /// before the ability goes on the stack, and pays the cost on yes. When
    /// the cost cannot be paid the answer is no. `else` runs on no.
    May {
        /// Stable name for the decision within the ability (a-z, 0-9, _).
        key: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
        #[serde(default, skip_serializing_if = "AbilityCost::is_empty")]
        cost: AbilityCost,
        #[serde(default)]
        steps: Vec<Step>,
        #[serde(default, rename = "else", skip_serializing_if = "Vec::is_empty")]
        otherwise: Vec<Step>,
    },
    /// Flip a coin when the ability resolves (seeded, so replays match).
    CoinFlip {
        #[serde(default)]
        heads: Vec<Step>,
        #[serde(default)]
        tails: Vec<Step>,
    },
    /// "Choose one": a player picks one option before the ability goes on
    /// the stack, and only that option's steps run.
    ChooseOne {
        key: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
        /// Controller, opponent or random (not "all").
        #[serde(default, skip_serializing_if = "is_controller")]
        chooser: Chooser,
        options: Vec<StepOption>,
    },
    /// Roll dice when the ability resolves (seeded, so replays match). The
    /// total can be used by later steps as `{"$result": "<key>"}` and in
    /// "result" conditions.
    RollDice {
        key: String,
        /// How many dice (a number or a number reference).
        #[serde(default = "value_one")]
        count: Value,
        /// Sides of each die.
        #[serde(default = "value_six")]
        sides: Value,
        /// Added to the total.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plus: Option<Value>,
        #[serde(default, skip_serializing_if = "DiceKeep::is_all")]
        keep: DiceKeep,
    },
    /// Draw one row from a weighted table when the ability resolves, and run
    /// its steps. With a key, later steps can use the row's number (from 1).
    RandomTable {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        key: String,
        rows: Vec<TableRow>,
    },
    /// Run the steps several times: a number of times, until a condition
    /// holds (checked after each time), or for as long as the controller
    /// says yes. With several of these, the first one reached stops it.
    #[serde(rename_all = "camelCase")]
    Repeat {
        /// Name for the number of the current time (from 1).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        times: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<Condition>,
        /// Also check `until` before the first time.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        check_first: bool,
        /// After each time, the controller may stop.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ask: bool,
        /// The most times it runs, whatever happens.
        #[serde(
            default = "default_repeats",
            skip_serializing_if = "is_default_repeats"
        )]
        max: u32,
        steps: Vec<Step>,
    },
    /// Do the steps later: they wait, and go on the stack as an ability of
    /// their own when the moment comes. They remember the targets, results
    /// and trigger of this ability.
    Later { when: LaterMoment, steps: Vec<Step> },
    /// The ability's card remembers something under a name, for its later
    /// abilities, until it comes into play again.
    Remember { key: String, what: RememberWhat },
    /// Change a match-wide state.
    SetState { state: String, change: StateChange },
    /// Target cards move to a free space of the board, picked while the
    /// ability resolves.
    #[serde(rename_all = "camelCase")]
    MoveOnBoard {
        #[serde(default = "this_target", skip_serializing_if = "is_this_target")]
        target: String,
        /// How far each may move (a number or a number reference). Missing:
        /// to any space.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spaces: Option<Value>,
        /// Who picks: controller, opponent or random (not "all").
        #[serde(default, skip_serializing_if = "is_controller")]
        chooser: Chooser,
        /// It may also change places with a card of the same controller.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        swap: bool,
        /// The player picking may also leave it where it is.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        optional: bool,
    },
    /// Players bid a resource while the ability resolves; the highest bid
    /// wins and is paid. `then` runs when somebody wins, and may name the
    /// winner as the target `<key>` and the other bidders as
    /// `<key>_others`; `else` runs when nobody does. The winning bid is the
    /// number `{"$result": "<key>"}`.
    #[serde(rename_all = "camelCase")]
    Bid {
        key: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
        resource: String,
        /// Who may bid, relative to the ability's controller.
        #[serde(default = "anyone", skip_serializing_if = "is_anyone")]
        who: Owner,
        /// Everyone bids once without seeing the others' bids. Otherwise
        /// they raise or pass in turn until one is left.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        secret: bool,
        /// The smallest bid that counts.
        #[serde(default = "value_one")]
        min: Value,
        /// Everyone pays their highest bid, not only the winner.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        all_pay: bool,
        #[serde(default, skip_serializing_if = "TieBreak::is_random")]
        tie: TieBreak,
        #[serde(default)]
        then: Vec<Step>,
        #[serde(default, rename = "else", skip_serializing_if = "Vec::is_empty")]
        otherwise: Vec<Step>,
    },
    /// Players each vote for an option while the ability resolves, and the
    /// steps of the one with most votes run. They may name the players who
    /// voted for it as the target `<key>`, and the number of votes it got
    /// is `{"$result": "<key>"}`.
    Vote {
        key: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
        #[serde(default = "anyone", skip_serializing_if = "is_anyone")]
        who: Owner,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        secret: bool,
        /// Nobody: no option wins.
        #[serde(default, skip_serializing_if = "TieBreak::is_random")]
        tie: TieBreak,
        options: Vec<StepOption>,
    },
    /// Players each secretly pick an option, a number or a card; all picks
    /// are shown together. With options, the steps of an option run once
    /// for every player who picked it, with that player as "each". With
    /// numbers and cards, `each` runs once per pick ("each" is the player,
    /// or the card they picked). `then` runs once afterwards. The number
    /// `{"$result": "<key>"}` and the target `<key>` are what
    /// [`SecretKind`] says.
    SecretPick {
        key: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
        #[serde(default = "anyone", skip_serializing_if = "is_anyone")]
        who: Owner,
        pick: SecretKind,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        each: Vec<Step>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Step>,
    },
}

/// What players pick in secret.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SecretKind {
    /// One of these. The result is how many different options were picked
    /// (1: everyone picked the same).
    Option { options: Vec<StepOption> },
    /// A number. Inside `each` the result is that player's number, in
    /// `then` all of them added up. The target is whoever picked the
    /// highest, `<key>_others` everybody else.
    Number {
        min: i64,
        max: i64,
        /// The target is whoever picked the lowest instead.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        lowest: bool,
    },
    /// One of their own cards (from their hand, unless the filter names a
    /// zone). The target is every card picked, the result how many.
    Card {
        #[serde(default)]
        filter: Box<CardFilter>,
        /// They may pick no card.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        optional: bool,
    },
}

/// Who wins when the highest bids or the most votes are equal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TieBreak {
    /// One of them, at random.
    #[default]
    Random,
    /// Bids: the ability's controller, or else the bidder next in turn
    /// order after them. Votes: the controller decides.
    Controller,
    Nobody,
}

impl TieBreak {
    pub fn is_random(&self) -> bool {
        *self == TieBreak::Random
    }
}

/// Added to a bid's name for the bidders who did not win.
pub const OTHERS_SUFFIX: &str = "_others";

fn this_target() -> String {
    REF_THIS.into()
}

fn is_this_target(s: &String) -> bool {
    s == REF_THIS
}

fn anyone() -> Owner {
    Owner::Any
}

fn is_anyone(o: &Owner) -> bool {
    *o == Owner::Any
}

/// How a step changes a match-wide state.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum StateChange {
    /// To this value.
    Value { value: String },
    /// To the next value in the list (after the last comes the first).
    Next,
    /// To a random value.
    Random,
    /// To this number.
    Number { value: Value },
    /// Add to (or take from) the number.
    Add { amount: Value },
}

fn value_one() -> Value {
    Value::from(1)
}

fn value_six() -> Value {
    Value::from(6)
}

/// Most times a "repeat" step may run its steps.
pub const MAX_REPEATS: u32 = 100;

fn default_repeats() -> u32 {
    20
}

fn is_default_repeats(n: &u32) -> bool {
    *n == default_repeats()
}

/// Which dice of a roll count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiceKeep {
    #[default]
    All,
    Highest,
    Lowest,
}

impl DiceKeep {
    pub fn is_all(&self) -> bool {
        *self == DiceKeep::All
    }
}

/// One row of a random table.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableRow {
    pub label: String,
    /// How likely it is, compared with the other rows.
    #[serde(default = "one")]
    pub weight: u32,
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// When a "later" step's steps happen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LaterMoment {
    pub event: LaterEvent,
    /// Phase starts: which phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// Whose turn, relative to the ability's controller.
    #[serde(default)]
    pub whose: Owner,
    /// Let this many such moments go by first (0: the next one).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub skip: u32,
    /// How many such moments in a row it happens on.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub times: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LaterEvent {
    TurnStarts,
    TurnEnds,
    PhaseStarts,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

/// What a "remember" step makes the ability's card remember.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum RememberWhat {
    /// Cards or players a name in the ability stands for (a target group,
    /// "trigger", "each"...).
    Targets { of: String },
    /// An element a player picks (no options: any element of the game).
    Element {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        options: Vec<String>,
        #[serde(default, skip_serializing_if = "is_controller")]
        chooser: Chooser,
    },
    /// A card type a player picks (no options: any card type).
    CardType {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        options: Vec<String>,
        #[serde(default, skip_serializing_if = "is_controller")]
        chooser: Chooser,
    },
    /// A number a player picks.
    Number {
        min: i64,
        max: i64,
        #[serde(default, skip_serializing_if = "is_controller")]
        chooser: Chooser,
    },
    /// A number worked out now.
    Value { value: Value },
    /// Forget what was remembered under this name.
    Nothing,
}

impl RememberWhat {
    /// Whether a player picks it while the ability resolves.
    pub fn is_picked(&self) -> bool {
        matches!(
            self,
            RememberWhat::Element { chooser, .. }
                | RememberWhat::CardType { chooser, .. }
                | RememberWhat::Number { chooser, .. } if *chooser != Chooser::Random
        )
    }
}

impl Step {
    /// The lists of steps inside this step, in order.
    pub fn inner(&self) -> Vec<&[Step]> {
        match self {
            Step::Effect { .. }
            | Step::RollDice { .. }
            | Step::Remember { .. }
            | Step::MoveOnBoard { .. }
            | Step::SetState { .. } => vec![],
            Step::If {
                then, otherwise, ..
            } => vec![then, otherwise],
            Step::May {
                steps, otherwise, ..
            } => vec![steps, otherwise],
            Step::CoinFlip { heads, tails } => vec![heads, tails],
            Step::ForEach { steps, .. }
            | Step::Repeat { steps, .. }
            | Step::Later { steps, .. } => vec![steps],
            Step::ChooseOne { options, .. } => options.iter().map(|o| o.steps.as_slice()).collect(),
            Step::RandomTable { rows, .. } => rows.iter().map(|r| r.steps.as_slice()).collect(),
            Step::Bid {
                then, otherwise, ..
            } => vec![then, otherwise],
            Step::Vote { options, .. } => options.iter().map(|o| o.steps.as_slice()).collect(),
            Step::SecretPick {
                pick, each, then, ..
            } => {
                let mut out: Vec<&[Step]> = match pick {
                    SecretKind::Option { options } => {
                        options.iter().map(|o| o.steps.as_slice()).collect()
                    }
                    _ => vec![],
                };
                out.extend([each.as_slice(), then.as_slice()]);
                out
            }
        }
    }

    /// Settings of this step itself (not of the steps inside it) that may
    /// hold a reference such as `{"$field": ...}`.
    pub fn values(&self) -> Vec<&Value> {
        match self {
            Step::Effect { params, .. } => params.values().collect(),
            Step::RollDice {
                count, sides, plus, ..
            } => [count, sides].into_iter().chain(plus).collect(),
            Step::Repeat { times, .. } => times.iter().collect(),
            Step::MoveOnBoard { spaces, .. } => spaces.iter().collect(),
            Step::Bid { min, .. } => vec![min],
            Step::Remember {
                what: RememberWhat::Value { value },
                ..
            }
            | Step::SetState {
                change: StateChange::Number { value } | StateChange::Add { amount: value },
                ..
            } => vec![value],
            _ => vec![],
        }
    }
}

/// Names of the numbers an ability's steps make (dice, tables, counters of
/// "repeat"), which `$result` and "result" conditions can use.
pub fn result_keys(list: &[Step]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for s in list {
        if let Step::RollDice { key, .. }
        | Step::RandomTable { key, .. }
        | Step::Repeat { key, .. }
        | Step::Bid { key, .. }
        | Step::Vote { key, .. }
        | Step::SecretPick { key, .. } = s
        {
            if !key.is_empty() && !out.contains(key) {
                out.push(key.clone());
            }
        }
        for l in s.inner() {
            for k in result_keys(l) {
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
    }
    out
}

/// A number made earlier in the same ability: `{"$result": "<key>"}`.
pub const RESULT_REF: &str = "$result";
/// Something the ability's card remembers: `{"$memory": "<key>"}` (a
/// number, an element or a card type).
pub const MEMORY_REF: &str = "$memory";
/// The number of a match-wide state (or the position of its value, from 1):
/// `{"$state": "<id>"}`.
pub const STATE_REF: &str = "$state";
/// Prefix of a step target naming remembered cards or players:
/// `memory:<key>`.
pub const MEMORY_TARGET: &str = "memory:";

/// A test against what the ability's card remembers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemoryTest {
    pub key: String,
    /// Remembered cards: any copy of them matches, not only those cards.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_name: bool,
}

fn is_controller(c: &Chooser) -> bool {
    *c == Chooser::Controller
}

/// One option of a "choose one" step.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StepOption {
    pub label: String,
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// The "you may" and "choose one" steps a player still has to decide, in
/// order, following branches that are already decided. Decisions are only
/// allowed at the top level of an ability and inside other decisions.
pub fn next_decision<'a>(list: &'a [Step], decided: &BTreeMap<String, usize>) -> Option<&'a Step> {
    for s in list {
        match s {
            Step::May {
                key,
                steps,
                otherwise,
                ..
            } => match decided.get(key) {
                None => return Some(s),
                Some(0) => {
                    if let Some(x) = next_decision(steps, decided) {
                        return Some(x);
                    }
                }
                Some(_) => {
                    if let Some(x) = next_decision(otherwise, decided) {
                        return Some(x);
                    }
                }
            },
            Step::ChooseOne { key, options, .. } => match decided.get(key) {
                None => return Some(s),
                Some(i) => {
                    if let Some(x) = options
                        .get(*i)
                        .and_then(|o| next_decision(&o.steps, decided))
                    {
                        return Some(x);
                    }
                }
            },
            _ => {}
        }
    }
    None
}

/// Parameter value meaning "X": `{"$x": "ability"}` is the X paid for the
/// ability (or, when it has none, its card's X); `{"$x": "this"}` (or
/// another card name) is that card's X, fixed when it was played.
pub const X_REF: &str = "$x";
/// A number parameter that is the damage past lethal dealt by the latest
/// "Deal damage" step: `{"$excess": true}`.
pub const EXCESS_REF: &str = "$excess";
/// `{"$damage": true}`: the damage dealt in the event that set off this
/// ability ("deals damage" and "is dealt damage" triggers), such as
/// lifelink healing that much.
pub const DAMAGE_REF: &str = "$damage";
/// Parameter value counting cards: `{"$count": <card filter>}`, relative to
/// the ability's controller ("for each Pirate you control").
pub const COUNT_REF: &str = "$count";
/// What `{"$x": ...}` names when it means the ability's own X.
pub const X_ABILITY: &str = "ability";
/// The decision key under which the X paid for an ability is kept.
pub const X_DECISION: &str = "$x";

/// The card filter of a `{"$count": ...}` value.
pub fn count_filter(v: &Value) -> Option<CardFilter> {
    v.as_object()?
        .get(COUNT_REF)
        .and_then(|f| serde_json::from_value(f.clone()).ok())
}

/// Parameter value meaning "one of this card's elements":
/// `{"$element": "this"}` (or another card name such as "trigger" or a
/// target key). When that card has several elements, its controller picks
/// one before the ability goes on the stack.
pub const ELEMENT_REF: &str = "$element";

/// The decision key under which the element picked for a card name is kept.
pub fn element_decision_key(of: &str) -> String {
    format!("{ELEMENT_REF}:{of}")
}

/// Parameter value meaning "an element the controller picks from a list":
/// `{"$chooseElement": ["<element id>", ...]}`. The list does not depend on
/// the card's own elements, so a Light card can offer Fire, Water or Earth.
/// The controller picks before the ability goes on the stack (no question
/// when the list has one element).
pub const ELEMENT_CHOICE_REF: &str = "$chooseElement";

/// The elements of a `{"$chooseElement": [...]}` value, in order, without
/// repeats.
pub fn element_choice(v: &Value) -> Option<Vec<String>> {
    let list = v.as_object()?.get(ELEMENT_CHOICE_REF)?.as_array()?;
    let mut out: Vec<String> = vec![];
    for e in list {
        let e = e.as_str()?;
        if !out.iter().any(|x| x == e) {
            out.push(e.to_string());
        }
    }
    Some(out)
}

/// The decision key under which the element picked from a list is kept.
/// Every setting offering the same list shares one pick.
pub fn element_choice_key(list: &[String]) -> String {
    format!("{ELEMENT_CHOICE_REF}:{}", list.join(","))
}

/// Every effect setting anywhere in the steps, in order.
fn walk_params<'a>(list: &'a [Step], f: &mut impl FnMut(&'a Value)) {
    for s in list {
        s.values().into_iter().for_each(&mut *f);
        s.inner().into_iter().for_each(|l| walk_params(l, f));
    }
}

/// The card names used with `$element` anywhere in the steps, in order,
/// without repeats.
pub fn element_refs(list: &[Step]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    walk_params(list, &mut |v| {
        if let Some(r) = v
            .as_object()
            .and_then(|o| o.get(ELEMENT_REF))
            .and_then(|r| r.as_str())
        {
            if !out.iter().any(|x| x == r) {
                out.push(r.to_string());
            }
        }
    });
    out
}

/// The element lists offered with `$chooseElement` anywhere in the steps,
/// in order, without repeats.
pub fn element_choices(list: &[Step]) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = vec![];
    walk_params(list, &mut |v| {
        if let Some(l) = element_choice(v) {
            if !out.contains(&l) {
                out.push(l);
            }
        }
    });
    out
}

/// How long a change made by an effect lasts.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Duration {
    #[default]
    Permanent,
    EndOfTurn,
    EndOfPhase,
    /// Until the end of this many turns (counting the current one).
    Turns {
        turns: u32,
    },
    /// While the ability's card stays in the zone it is in now.
    WhileSourceInZone,
}

// ------------------------------------------------------------- keyword params

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeywordParamKind {
    #[default]
    Number,
    Text,
    Choice,
    Element,
    Resource,
    CardType,
}

/// A value a keyword takes per card, such as the 2 in "Cheaper 2".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeywordParam {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: KeywordParamKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

/// One keyword entry in a card's keyword field: an id, or an id with values.
pub fn keyword_entries(v: &Value) -> Vec<(String, Map<String, Value>)> {
    let entry = |x: &Value| -> Option<(String, Map<String, Value>)> {
        match x {
            Value::String(s) => Some((s.clone(), Map::new())),
            Value::Object(o) => {
                let id = o.get("id")?.as_str()?.to_string();
                let values = o
                    .get("values")
                    .and_then(|v| v.as_object())
                    .cloned()
                    .unwrap_or_default();
                Some((id, values))
            }
            _ => None,
        }
    };
    match v {
        Value::Array(a) => a.iter().filter_map(entry).collect(),
        other => entry(other).into_iter().collect(),
    }
}

// ------------------------------------------------------------- element pools

/// How a player fills and empties their pool of one element.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PoolSettings {
    pub starting: i64,
    pub max: Option<i64>,
    /// Phase id at which the active player's pool empties; empty = never.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub empty_at_phase: String,
}

/// How element costs are paid. Set per card type, with a project default in
/// the rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "method", rename_all = "camelCase", deny_unknown_fields)]
pub enum ElementPayment {
    /// Spend from the player's element pools (or an element's backing resource).
    /// With `auto_tap`, when the pools are short the player's untapped cards
    /// whose ability only taps them to add to a pool (such as lands) are
    /// tapped for what is missing.
    #[serde(rename_all = "camelCase")]
    Pool {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        auto_tap: bool,
    },
    /// Move cards with the element from one zone to another, one per point,
    /// or as many points as a number field (such as level) says.
    #[serde(rename_all = "camelCase")]
    Sacrifice {
        from_zone: String,
        to_zone: String,
        #[serde(default)]
        by_field: Option<String>,
    },
    /// Cards with the element attached to the card (for abilities) or to the
    /// card it is placed on (for playing); optionally moved away.
    #[serde(rename_all = "camelCase")]
    Attached {
        #[serde(default)]
        consume: bool,
        #[serde(default)]
        to_zone: Option<String>,
    },
    /// Have that many cards with the element in a zone, without spending them.
    CountOnly { zone: String },
    /// Checked and paid by a custom effect (Lua, manifest kind "payment").
    /// Without an effect id it is only described and not checked.
    #[serde(rename_all = "camelCase")]
    Custom {
        description: String,
        #[serde(default)]
        effect_id: Option<String>,
        #[serde(default, skip_serializing_if = "Map::is_empty")]
        params: Map<String, Value>,
    },
}

impl Default for ElementPayment {
    fn default() -> Self {
        ElementPayment::Pool { auto_tap: false }
    }
}
