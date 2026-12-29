//! Data model for a project's game setup.
//!
//! Every setup item is stored as core columns (id, name, order, demo flag)
//! plus a typed `data` document defined here. Nothing in this file encodes the
//! rules of a particular game: the structures only describe what a game
//! creator configured. Unknown fields are rejected so typos are caught.

use super::dates::Dates;
use super::goals::ProgressionRules;
use super::progression::{CraftRules, PullGuarantee};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use super::ability::*;
pub use super::frontend::FrontEnd;
pub use super::opponents::AiOpponentData;
pub use super::scenario::ScenarioData;
pub use super::sound::SoundRules;
pub use super::states::{MatchStateDef, StateAdvance, StateEvery, StateValue};
pub use super::visuals::*;

/// The kinds of setup item that live in their own table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SetupKind {
    CardType,
    Element,
    Resource,
    Keyword,
    Requirement,
    Rarity,
    Template,
    VisualEffect,
    AiOpponent,
    /// A set of cards released together (with its own symbol and packs).
    CardSet,
    /// A board set up by hand, to start matches from.
    Scenario,
}

impl SetupKind {
    /// In dependency order: an item only refers to kinds listed before it
    /// (card types name templates, so templates come first).
    pub const ALL: [SetupKind; 11] = [
        SetupKind::Template,
        SetupKind::Rarity,
        SetupKind::CardSet,
        SetupKind::Resource,
        SetupKind::Element,
        SetupKind::Keyword,
        SetupKind::Requirement,
        SetupKind::VisualEffect,
        SetupKind::CardType,
        SetupKind::AiOpponent,
        SetupKind::Scenario,
    ];

    pub fn table(self) -> &'static str {
        match self {
            SetupKind::CardType => "card_types",
            SetupKind::Element => "elements",
            SetupKind::Resource => "resources",
            SetupKind::Keyword => "keywords",
            SetupKind::Requirement => "requirements",
            SetupKind::Rarity => "rarities",
            SetupKind::Template => "templates",
            SetupKind::VisualEffect => "visual_effects",
            SetupKind::AiOpponent => "ai_opponents",
            SetupKind::CardSet => "card_sets",
            SetupKind::Scenario => "scenarios",
        }
    }

    /// Singular label used in messages.
    pub fn label(self) -> &'static str {
        match self {
            SetupKind::CardType => "card type",
            SetupKind::Element => "element",
            SetupKind::Resource => "resource",
            SetupKind::Keyword => "keyword",
            SetupKind::Requirement => "summoning requirement",
            SetupKind::Rarity => "rarity",
            SetupKind::Template => "template",
            SetupKind::VisualEffect => "visual effect",
            SetupKind::AiOpponent => "computer opponent",
            SetupKind::CardSet => "set",
            SetupKind::Scenario => "scenario",
        }
    }
}

/// A stored setup item. `data` holds the kind-specific document.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SetupItem {
    pub id: String,
    pub kind: SetupKind,
    pub name: String,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub is_demo: bool,
    pub data: serde_json::Value,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

// ---------------------------------------------------------------- card types

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardTypeData {
    pub description: String,
    /// `#rrggbb`, used for badges until templates exist.
    pub color: Option<String>,
    /// The fields cards of this type have, in display order.
    pub fields: Vec<FieldDef>,
    /// Summoning requirements every card of this type must meet to be played.
    pub requirement_ids: Vec<String>,
    pub restrictions: TypeRestrictions,
    /// Template new cards of this type are drawn with, unless a card picks
    /// another one.
    pub template_id: Option<String>,
    /// Template the back sides of these cards are drawn with, unless a card
    /// picks another one (double-sided cards).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back_template_id: Option<String>,
    /// How element costs of these cards are paid; `None` uses the rules' default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_payment: Option<ElementPayment>,
    /// Zone a played card moves to once its "when played" abilities have
    /// resolved (for one-time cards such as spells); `None` = it stays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_play: Option<String>,
    /// When cards of this type can be played (with responses on).
    #[serde(skip_serializing_if = "Speed::is_normal")]
    pub speed: Speed,
    /// Whether cards of this type are played face up, face down, or as the
    /// player chooses. A keyword on the card can change it.
    #[serde(skip_serializing_if = "PlayFace::is_up")]
    pub play_face: PlayFace,
    /// Innate abilities: every card of this type has them, on top of its
    /// own abilities and its keywords' behaviors (for example "Tap: add one
    /// of this card's element" on a Land, or how a Unit attacks and blocks).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<crate::setup::ability::Ability>,
    /// Using any activated ability of a card of this type taps the card, so
    /// it must be untapped to use one (each ability can also ask for it).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub abilities_tap: bool,
    /// Innate keywords: every card of this type has them (with their
    /// behaviors and rules), but they are not printed on the card. Same
    /// format as a Keywords field value: ids, or `{id, values}`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<serde_json::Value>,
    /// Default visual effects for cards of this type.
    #[serde(skip_serializing_if = "TypeVisuals::is_empty")]
    pub visuals: TypeVisuals,
}

/// How a card is put into play: face up, face down, or the player's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PlayFace {
    #[default]
    Up,
    Down,
    Choice,
}

impl PlayFace {
    pub fn is_up(&self) -> bool {
        *self == PlayFace::Up
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TypeRestrictions {
    /// Overrides the game's copy limit for cards of this type.
    pub max_copies_per_deck: Option<u32>,
    /// Zone ids cards of this type may be played to. Empty means no restriction.
    pub play_zones: Vec<String>,
    /// How many cards of this type each player may play per turn (such as
    /// one Land a turn). None: no limit. Effects that put cards into play
    /// without playing them do not count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_plays_per_turn: Option<u32>,
    /// Cards of this type only come up during a match (tokens): players
    /// cannot put them in decks or collect them. A single card can say so
    /// too (`cards::CARD_KEPT_OUT_KEY`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub kept_out: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Text,
    LongText,
    Number,
    Boolean,
    Choice,
    Tags,
    Image,
    Element,
    Keywords,
    Rarity,
    Cost,
    /// Extra summoning requirements for this one card.
    Requirements,
    /// A cost paid in elements: element id (or "any") -> amount.
    ElementCost,
    /// The card's abilities (effects as structured data).
    Abilities,
    /// How the card's X is worked out when it is played: chosen by the
    /// player, or counted from the board, a resource or a pool. Number
    /// fields and cost amounts can be "X".
    XValue,
    /// The set the card belongs to (a card set id).
    CardSet,
}

/// Key of the generic ("any element") amount in an element cost.
pub const ANY_ELEMENT: &str = "any";
/// A cost change that applies to every element of a cost.
pub const ALL_ELEMENTS: &str = "all";
/// The value written in a number field or cost amount that stands for the
/// card's X.
pub const X_VALUE: &str = "X";

/// Whether a card value is the dynamic value X.
pub fn is_x(v: &serde_json::Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case(X_VALUE))
}

/// Where a card's X comes from, set in a field of the X value kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum XSource {
    /// The player picks X when playing the card (bounded by what they can pay).
    #[default]
    Choose,
    /// The number of cards matching a filter when the card is played.
    Count,
    /// How much of a resource the player has when the card is played.
    Resource,
    /// How much is in one of the player's element pools.
    Pool,
}

/// How a card's X is worked out. X is fixed once the card is played and
/// stays with the card until it changes zone.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct XRule {
    pub source: XSource,
    /// Smallest X (choose). Default 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    /// Largest X (every source). Default: no limit beyond what can be paid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    /// Count: which cards, relative to the player of the card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<crate::setup::ability::CardFilter>,
    /// Resource: whose amount is used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    /// Pool: which element.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
}

/// Most X can ever be.
pub const MAX_X: i64 = 99;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldDef {
    /// Stable key used in card data; lowercase letters, digits and `_`.
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub help: String,
    /// Choices for `choice` fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// `choice` and `element` fields may hold several values.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multiple: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Text fields: hard character limit (below the built-in maximum).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    /// Text fields: suggested length; the editor warns above it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_length: Option<u32>,
}

// ------------------------------------------------------------------ elements

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ElementData {
    pub description: String,
    pub color: String,
    pub icon_asset_id: Option<String>,
    /// How this element interacts with others: other element id -> label
    /// (for example "strong", "weak", "immune" or any custom word). What a
    /// label does in play is decided by effects and rules, not here.
    pub relations: BTreeMap<String, String>,
    /// Each player's pool of this element.
    pub pool: PoolSettings,
    /// Pay this element with a resource instead of its pool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backing_resource_id: Option<String>,
}

// ----------------------------------------------------------------- resources

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ResourceData {
    pub description: String,
    pub color: String,
    pub icon_asset_id: Option<String>,
    pub starting_value: i64,
    pub min_value: i64,
    pub max_value: Option<i64>,
    pub generation: Generation,
}

impl Default for ResourceData {
    fn default() -> Self {
        Self {
            description: String::new(),
            color: "#6d4aff".into(),
            icon_asset_id: None,
            starting_value: 0,
            min_value: 0,
            max_value: None,
            generation: Generation::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Generation {
    /// Gained by a player at the start of each of their turns (0 = none).
    pub per_turn: i64,
    /// Phase id when the gain happens; empty means the first phase.
    pub phase: String,
    /// Unspent amount is lost before the turn's gain.
    pub reset_each_turn: bool,
}

// ------------------------------------------------------------------ keywords

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeywordKind {
    #[default]
    Passive,
    Triggered,
    Activated,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct KeywordData {
    pub description: String,
    /// Short text shown on cards, e.g. "(Can act the turn it is played.)".
    pub reminder_text: String,
    pub kind: KeywordKind,
    /// Values the keyword takes per card, such as an amount ("Cheaper 2").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<KeywordParam>,
    /// The abilities a card with this keyword has.
    pub behavior: Option<Vec<Ability>>,
    /// Cards with this keyword are played this way, whatever their card
    /// type says (for example "Hidden: played face down").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub play_face: Option<PlayFace>,
    /// Cards with this keyword may have more (or fewer) copies in a deck
    /// than the deck rules allow, such as "a deck can have any number of
    /// Rats".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_copies: Option<DeckCopies>,
    /// Statuses: keywords in the same group replace each other when an
    /// effect gives one ("asleep" and "confused" can't both apply).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status_group: String,
}

/// A keyword's copy limit for decks, replacing every other copy limit for
/// the cards that have it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DeckCopies {
    /// Copies allowed; `None` = no limit (up to the 99 copies any deck can
    /// hold).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copies: Option<u32>,
    /// A number parameter of the keyword that gives the limit per card
    /// (`{Swarm 20}`); when the card gives no value, `copies` is used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
}

// -------------------------------------------------------------- requirements

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RequirementData {
    #[serde(default)]
    pub description: String,
    pub condition: Condition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Owner {
    #[default]
    #[serde(rename = "self")]
    Mine,
    /// Everyone who is not on the same team (without teams: everyone else).
    Opponent,
    Any,
    /// Teammates, without the player themselves.
    Ally,
    /// The player and their teammates.
    Team,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Comparison {
    #[default]
    AtLeast,
    AtMost,
    Exactly,
}

/// A state a card in a match can be in, besides its values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CardStateKind {
    Tapped,
    FaceDown,
    /// Showing its back side (double-sided cards with an other side).
    Flipped,
}

fn yes() -> bool {
    true
}

/// A summoning condition tree. Board-state, card-based and elemental checks
/// are all `cardCount` with different zones and filters.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Condition {
    All {
        conditions: Vec<Condition>,
    },
    Any {
        conditions: Vec<Condition>,
    },
    Not {
        condition: Box<Condition>,
    },
    /// Pay an amount of a resource. `amount: null` means "the card's own cost".
    #[serde(rename_all = "camelCase")]
    ResourceCost {
        resource_id: String,
        amount: Option<i64>,
    },
    /// Have at least `amount` of a resource, without paying it.
    #[serde(rename_all = "camelCase")]
    ResourceAtLeast {
        resource_id: String,
        amount: i64,
    },
    #[serde(rename_all = "camelCase")]
    CardCount {
        zone: String,
        #[serde(default)]
        owner: Owner,
        #[serde(default)]
        card_type_id: Option<String>,
        #[serde(default)]
        element_id: Option<String>,
        /// Count only cards with this keyword.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keyword_id: Option<String>,
        #[serde(default)]
        comparison: Comparison,
        count: u32,
    },
    /// A card's current number value (default subject: the ability's card).
    ValueCompare {
        #[serde(default = "this_ref")]
        subject: String,
        field: String,
        #[serde(default)]
        comparison: Comparison,
        value: i64,
    },
    #[serde(rename_all = "camelCase")]
    HasKeyword {
        #[serde(default = "this_ref")]
        subject: String,
        keyword_id: String,
    },
    #[serde(rename_all = "camelCase")]
    HasElement {
        #[serde(default = "this_ref")]
        subject: String,
        element_id: String,
    },
    /// A card has a tag in one of its tag fields, such as a subtype
    /// (case-insensitive).
    HasTag {
        #[serde(default = "this_ref")]
        subject: String,
        tag: String,
    },
    InZone {
        #[serde(default = "this_ref")]
        subject: String,
        zone: String,
    },
    /// Whose turn it is, relative to the ability's controller.
    TurnOf {
        #[serde(default)]
        owner: Owner,
    },
    PhaseIs {
        phase: String,
    },
    /// How many named counters a card has.
    Counters {
        #[serde(default = "this_ref")]
        subject: String,
        name: String,
        #[serde(default)]
        comparison: Comparison,
        count: i64,
    },
    /// A card is tapped or face down (or, with `value: false`, is not).
    CardState {
        #[serde(default = "this_ref")]
        subject: String,
        state: CardStateKind,
        #[serde(default = "yes")]
        value: bool,
    },
    #[serde(rename_all = "camelCase")]
    PoolAtLeast {
        element_id: String,
        amount: i64,
    },
    /// The element interaction label between two cards, for example Fire is
    /// "strong" against Earth. Checks every pair of elements unless
    /// `firstElementOnly` is set.
    #[serde(rename_all = "camelCase")]
    ElementRelation {
        #[serde(default = "this_ref")]
        from: String,
        #[serde(default = "trigger_ref")]
        to: String,
        label: String,
        #[serde(default)]
        first_element_only: bool,
    },
    /// Summoning only: the card is played on top of a matching card in the
    /// zone it goes to (evolution). The old card goes under it.
    PlaceOn {
        filter: CardFilter,
    },
    /// Summoning only: give up `count` cards the player controls that match
    /// the filter (default: in play) as materials. They go to `to` (default:
    /// the player's discard zone) when the card is played. The player picks
    /// them; without a pick the first matching cards are used.
    Materials {
        filter: CardFilter,
        count: u32,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        to: String,
    },
    /// A number made earlier in the same ability (dice, a table, "repeat").
    Result {
        key: String,
        #[serde(default)]
        comparison: Comparison,
        value: i64,
    },
    /// The ability's card remembers something under this name; with a
    /// value, a number that compares with it.
    Remembers {
        key: String,
        #[serde(default)]
        comparison: Comparison,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<i64>,
    },
    /// A card matches what the ability's card remembers under this name:
    /// it is that card, is that player's, or has that element or type.
    #[serde(rename_all = "camelCase")]
    MatchesMemory {
        #[serde(default = "this_ref")]
        subject: String,
        key: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        same_name: bool,
    },
    /// A match-wide state has a value, or its number compares with `amount`.
    MatchState {
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        #[serde(default)]
        comparison: Comparison,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amount: Option<i64>,
    },
    /// How many cards match a filter compares with `count`. The filter can
    /// say where they stand on the board.
    Matching {
        filter: Box<CardFilter>,
        #[serde(default)]
        comparison: Comparison,
        count: u32,
    },
    /// Anything the visual options cannot express. With an effect id, a
    /// custom condition effect (Lua, manifest kind "condition") decides;
    /// without one it is only described and not checked.
    #[serde(rename_all = "camelCase")]
    Custom {
        description: String,
        #[serde(default)]
        effect_id: Option<String>,
        /// Values for the custom effect's parameters.
        #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
        params: serde_json::Map<String, serde_json::Value>,
    },
}

fn this_ref() -> String {
    REF_THIS.into()
}

fn trigger_ref() -> String {
    REF_TRIGGER.into()
}

// ------------------------------------------------------------------ rarities

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RarityData {
    pub color: String,
    /// An uploaded icon. Rarity symbols on cards that ask for it draw the
    /// icon's silhouette, filled in one solid color (the rarity's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
}

// ---------------------------------------------------------------- card sets

/// A set of cards the creator releases together. Cards join a set through a
/// set field on their card type; a card pack can draw from every card of one
/// set. What a set is called ("Set", "Expansion"…) is a game term.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardSetData {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Short code shown when the set has no symbol ("S1", "CORE").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// `#rrggbb`: the symbol's color when it has no picture, and the set's
    /// badge color in lists.
    pub color: String,
    /// The set symbol: an uploaded icon drawn on cards of the set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
}

// ---------------------------------------------------------------- game rules

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct GameRules {
    pub players: u32,
    pub zones: Vec<Zone>,
    pub phases: Vec<Phase>,
    pub setup: SetupRules,
    pub turn: TurnRules,
    pub win_conditions: Vec<WinCondition>,
    pub deck: DeckRules,
    /// Checked by the engine after every action, e.g. "a card whose health
    /// is 0 or less moves to the discard pile".
    pub state_checks: Vec<StateCheck>,
    /// Default way element costs are paid; card types can override it.
    #[serde(skip_serializing_if = "is_pool")]
    pub element_payment: ElementPayment,
    /// Each player's colorless pool: points of no element, which pay only
    /// the "any element" part of element costs. Effects fill it with
    /// "Change an element pool" and the element "any".
    #[serde(skip_serializing_if = "is_default_pool")]
    pub colorless_pool: PoolSettings,
    /// How the game table shows the zones, and the card back.
    #[serde(skip_serializing_if = "TableLayout::is_default")]
    pub table: TableLayout,
    /// Whether cards can be face down, and whether players may turn them up.
    #[serde(skip_serializing_if = "FaceDownRules::is_default")]
    pub face_down: FaceDownRules,
    /// The game's own words for engine card states ("Exhausted" for tapped,
    /// "Set" for face down), used in the match log and on the table.
    #[serde(skip_serializing_if = "GameTerms::is_default")]
    pub terms: GameTerms,
    /// Optional card packs: players of the published game open packs to
    /// unlock cards, and build decks only from cards they have.
    #[serde(skip_serializing_if = "PackRules::is_default")]
    pub packs: PackRules,
    /// Which attacks the game allows, and whether defenders may block.
    /// Applies to abilities marked as attacks or blockers.
    #[serde(skip_serializing_if = "CombatRules::is_default")]
    pub combat: CombatRules,
    /// Resource id -> whether the resource is used in matches. Missing:
    /// used, with the resource's own settings.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub resource_modes: BTreeMap<String, ResourceMode>,
    /// The screens players see around the match in CardForge Player (home,
    /// menus, collection, profile) and their look. Presentation only.
    #[serde(skip_serializing_if = "FrontEnd::is_default")]
    pub front_end: FrontEnd,
    /// What element interaction labels do to damage: when a card's ability
    /// damages a card, each label between the source's elements and the
    /// damaged card's elements changes the amount (weakness, resistance).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub element_damage: Vec<ElementDamage>,
    /// Sound effects for match and front end events, and the menu and
    /// battle music. Presentation only.
    #[serde(skip_serializing_if = "SoundRules::is_default")]
    pub sound: SoundRules,
    /// Settings for tags the cards use (an optional color, a note). Tags
    /// themselves are free words in cards' tag fields; a tag without an
    /// entry here simply has no color. Presentation only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<TagInfo>,
    /// Tokens cease to exist when they leave play (off: they stay in the
    /// zone they went to, as cards).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tokens_vanish: bool,
    /// More currencies, looks to unlock, achievements and quests for players
    /// of the published game.
    #[serde(skip_serializing_if = "ProgressionRules::is_default")]
    pub progression: ProgressionRules,
    /// Maps of battles, conversations, rewards, shops and choices to travel
    /// through in the published game.
    #[serde(skip_serializing_if = "super::campaigns::CampaignRules::is_default")]
    pub campaigns: super::campaigns::CampaignRules,
    /// Events, login gifts and reward tracks of the published game.
    #[serde(skip_serializing_if = "super::live::LiveRules::is_default")]
    pub live: super::live::LiveRules,
    /// Other ways to play the game (a quick mode, a leader mode), each with
    /// its own version of some of these rules. The rules themselves are the
    /// main format, called `main_format` ("Standard" when empty).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<Format>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub main_format: String,
    /// Abilities kept once and used by many cards (see `setup::linked`).
    /// Matches do not read them: each user holds its own copy.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_abilities: Vec<Ability>,
    /// Match-wide states, such as the weather or a threat level.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<MatchStateDef>,
    /// Rows of cards for sale that refill from a common deck.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markets: Vec<super::markets::MarketDef>,
    /// Lanes or a grid that cards in play stand on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<super::board::BoardRules>,
    /// Players grouped into teams.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teams: Option<super::teams::TeamRules>,
    /// The game's named colors and fonts. Presentation only.
    #[serde(skip_serializing_if = "StylePalette::is_default")]
    pub style: StylePalette,
    /// The game's rulebook: what the creator changed in it, and its look.
    /// The rest is written from these rules when it is shown. Presentation
    /// only.
    #[serde(skip_serializing_if = "Rulebook::is_default")]
    pub rulebook: Rulebook,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Rulebook {
    /// Missing: the project's name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub intro: String,
    /// Sections in order. Empty: every written section in the usual order;
    /// written sections missing here follow at the end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<RulebookSection>,
    #[serde(skip_serializing_if = "RulebookLook::is_default")]
    pub look: RulebookLook,
}

impl Rulebook {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RulebookSection {
    pub id: String,
    /// The section the app writes ("setup", "keywords"…). Missing: the
    /// creator's own section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Missing: the usual title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The creator's text. Missing: written from the rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A mark of the written text the creator started from, to notice when
    /// the rules have changed since.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// How the rulebook is printed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RulebookLook {
    /// "letter" (missing), "a4" or "halfLetter", "a5".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    /// 1 or 2 (missing).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    /// `#rrggbb`, or a color of the style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// A font of the style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_heading_font: Option<String>,
    /// A picture at the top of the first page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_asset_id: Option<String>,
    /// The card shown with its parts explained. Missing: none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_card_id: Option<String>,
}

impl RulebookLook {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Colors and fonts named once for the whole game. Templates, the table and
/// the front end point at a color with `#rrggbb@id` (the color before the `@`
/// is used where the palette has no such id) and at a font with `namedFont`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct StylePalette {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<NamedColor>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<NamedFont>,
}

impl StylePalette {
    pub fn is_default(&self) -> bool {
        self.colors.is_empty() && self.fonts.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamedColor {
    pub id: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamedFont {
    pub id: String,
    pub name: String,
    /// A font asset; missing: the built-in `family`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    /// "sans", "serif" or "mono".
    pub family: String,
}

/// A way to play the game with some rules of its own. A part left out is
/// the same as in the game's rules, also when those change later.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Format {
    /// Key that decks and matches name it by; it stays when renamed.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck: Option<DeckRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<SetupRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<TurnRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub win_conditions: Option<Vec<WinCondition>>,
}

impl Format {
    /// Rules holding only what this format sets itself.
    pub(crate) fn own_parts(&self) -> GameRules {
        let mut r = GameRules {
            win_conditions: vec![],
            ..Default::default()
        };
        self.apply(&mut r);
        r
    }

    fn apply(&self, r: &mut GameRules) {
        if let Some(d) = &self.deck {
            r.deck = d.clone();
        }
        if let Some(s) = &self.setup {
            r.setup = s.clone();
        }
        if let Some(t) = &self.turn {
            r.turn = t.clone();
        }
        if let Some(w) = &self.win_conditions {
            r.win_conditions = w.clone();
        }
    }
}

impl GameRules {
    /// A currency the game uses: "" is the shop's, else one of
    /// `progression.currencies`.
    pub fn currency(&self, id: &str) -> Option<&Currency> {
        if id.is_empty() {
            (self.packs.enabled && self.packs.shop.enabled).then_some(&self.packs.shop.currency)
        } else {
            self.progression
                .currencies
                .iter()
                .find(|c| c.id == id)
                .map(|c| &c.currency)
        }
    }

    /// What players call the game's own rules beside its formats.
    pub fn main_format_name(&self) -> &str {
        match self.main_format.trim() {
            "" => "Standard",
            n => n,
        }
    }

    /// A format's name; `None` is the main format. An id the game does not
    /// have gives nothing.
    pub fn format_name(&self, id: Option<&str>) -> Option<&str> {
        match id {
            None => Some(self.main_format_name()),
            Some(id) => self
                .formats
                .iter()
                .find(|f| f.id == id)
                .map(|f| f.name.trim()),
        }
    }

    /// Turn these rules into a format's. An id the game does not have is
    /// refused and changes nothing.
    pub fn use_format(&mut self, id: Option<&str>) -> crate::error::CoreResult<()> {
        let Some(id) = id else { return Ok(()) };
        let f = self
            .formats
            .iter()
            .find(|f| f.id == id)
            .cloned()
            .ok_or_else(|| {
                crate::error::CoreError::NotFound(
                    "that format is no longer part of the game".into(),
                )
            })?;
        f.apply(self);
        Ok(())
    }
}

/// Settings for one card tag ("Treasure", "Fish"), matched to cards' tag
/// fields by name, ignoring case.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TagInfo {
    pub name: String,
    /// `#rrggbb`: the color a template's "Tag color" takes for cards with
    /// this tag. Missing: the tag has no color.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// What the tag means, for the creator.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// Combat settings. Combat itself is made of abilities; these say which of
/// the abilities marked as attacks may be used, and whether targets marked
/// as blockers may be chosen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CombatRules {
    /// Abilities marked "attacks a card" may be used.
    pub attack_cards: bool,
    /// Abilities marked "attacks the player" may be used.
    pub attack_players: bool,
    /// Targets marked as blockers may be chosen. Off: they are never
    /// chosen, so the attack goes through unblocked.
    pub blocking: bool,
    /// "Can't be targeted" also stops a card from being attacked or chosen
    /// to block. Off (default): attacking and blocking are not targeting.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub untargetable_stops_attacks: bool,
    /// Players pick attackers and blockers, and the engine deals the damage.
    /// Attack abilities can't be used then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<super::combat::CombatSystem>,
}

impl Default for CombatRules {
    fn default() -> Self {
        Self {
            attack_cards: true,
            attack_players: true,
            blocking: true,
            untargetable_stops_attacks: false,
            system: None,
        }
    }
}

impl CombatRules {
    pub fn is_default(&self) -> bool {
        *self == CombatRules::default()
    }
}

/// Whether a resource is part of matches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceMode {
    /// Used, with the resource's own settings.
    #[default]
    On,
    /// Not used: players don't have it, it is not shown, costs in it are
    /// free and changes to it do nothing.
    Off,
    /// Used with the demo content's settings for this resource (same id),
    /// whatever the resource's own settings are. Falls back to `On` when the
    /// demo has no such resource.
    Demo,
}

/// One element interaction label's effect on damage.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElementDamage {
    /// The interaction label ("weak", "strong", "immune"...), any case.
    pub label: String,
    pub change: DamageChange,
    /// Percent for `multiply` (200 doubles, 50 halves, rounded down), or
    /// the amount for `add` and `subtract`.
    #[serde(default)]
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DamageChange {
    Multiply,
    Add,
    Subtract,
    /// No damage at all.
    Prevent,
}

/// Card packs. Off by default; a game that turns them on decides which
/// cards every player starts with and what each pack can hold.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PackRules {
    /// Players unlock cards by opening packs. Off: every card is available.
    pub enabled: bool,
    /// What pulling a card gives the player.
    #[serde(skip_serializing_if = "CollectionMode::is_unlock")]
    pub collection: CollectionMode,
    /// Cards that must be pulled from a pack. Every other card is unlocked
    /// from the start (with no copy limit beyond the deck rules).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locked_cards: Vec<String>,
    /// Packs a player can open, in the order they are shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<CardPack>,
    /// How players get packs to open. Off: they open packs whenever they like.
    #[serde(skip_serializing_if = "PackEarning::is_default")]
    pub earning: PackEarning,
    /// Sealed and draft: build a deck for one event from packs opened for
    /// it, apart from the player's collection.
    #[serde(skip_serializing_if = "LimitedRules::is_default")]
    pub limited: LimitedRules,
    /// Foil kinds cards can come out as (chances are set per pack).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub foils: Vec<FoilKind>,
    /// The shop: a currency for packs and premade decks.
    #[serde(skip_serializing_if = "ShopRules::is_default")]
    pub shop: ShopRules,
    /// Crafting: spare copies become a material that makes other cards.
    #[serde(skip_serializing_if = "CraftRules::is_default")]
    pub crafting: CraftRules,
}

/// Most foil kinds a game can have.
pub const MAX_FOIL_KINDS: usize = 12;

/// A kind of foil a pulled card can have. Foil is a property of the copy a
/// player owns: the card itself stays one card in the project.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct FoilKind {
    /// Stable id, so players' foils survive renames.
    pub id: String,
    pub name: String,
    /// Where the shine is drawn.
    pub area: FoilArea,
    /// How likely this kind is, relative to the other kinds a pack allows.
    pub weight: u32,
    pub look: FoilLook,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FoilArea {
    /// Over the picture only (the template's artwork windows).
    #[default]
    Art,
    /// Over the whole card.
    Full,
    /// Over everything except the picture.
    Frame,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FoilPattern {
    /// A sweep of the colors.
    #[default]
    Rainbow,
    /// Twinkling points.
    Sparkle,
    /// Fine diagonal lines.
    Lines,
    /// Colors and lines together, like a hologram.
    Holo,
}

/// How a foil shines.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct FoilLook {
    pub pattern: FoilPattern,
    /// 1 to 6 colors the shine moves through.
    pub colors: Vec<String>,
    /// 0 to 1: how strongly it shows.
    pub intensity: f64,
    /// Angle of the shine, 0 to 360 degrees.
    pub angle: f64,
    /// Seconds for one sweep, 0 (still) to 30.
    pub speed: f64,
    /// A picture tiled into the shine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture_asset_id: Option<String>,
}

impl Default for FoilLook {
    fn default() -> Self {
        Self {
            pattern: FoilPattern::Rainbow,
            colors: vec![
                "#ff6b6b".into(),
                "#ffd43b".into(),
                "#69db7c".into(),
                "#4dabf7".into(),
                "#b197fc".into(),
            ],
            intensity: 0.45,
            angle: 120.0,
            speed: 4.0,
            texture_asset_id: None,
        }
    }
}

/// Sealed and draft events, made from the game's packs. They work whether
/// or not packs unlock cards (`PackRules::enabled`): the cards of an event
/// are only for that event.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LimitedRules {
    #[serde(skip_serializing_if = "SealedRules::is_default")]
    pub sealed: SealedRules,
    #[serde(skip_serializing_if = "DraftRules::is_default")]
    pub draft: DraftRules,
    /// The deck a player builds from what they opened or picked.
    #[serde(skip_serializing_if = "LimitedDeckRules::is_default")]
    pub deck: LimitedDeckRules,
}

impl LimitedRules {
    pub fn is_default(&self) -> bool {
        *self == LimitedRules::default()
    }

    pub fn any_enabled(&self) -> bool {
        self.sealed.enabled || self.draft.enabled
    }
}

/// Sealed: open these packs and build a deck from what came out.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SealedRules {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<PackCount>,
}

impl SealedRules {
    pub fn is_default(&self) -> bool {
        *self == SealedRules::default()
    }
}

/// So many packs of one kind.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PackCount {
    pub pack_id: String,
    pub count: u32,
}

/// Draft: every seat opens a pack, takes one card and passes the rest on,
/// until the packs are empty; then the next round's packs are opened and
/// passed the other way. The player sits at seat 1, computer drafters at
/// the others.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DraftRules {
    pub enabled: bool,
    /// Drafters at the table, the player included (2 to 8).
    pub seats: u32,
    /// The pack each seat opens in each round, by pack id (1 to 6 rounds).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rounds: Vec<String>,
}

impl Default for DraftRules {
    fn default() -> Self {
        Self {
            enabled: false,
            seats: 8,
            rounds: vec![],
        }
    }
}

impl DraftRules {
    pub fn is_default(&self) -> bool {
        *self == DraftRules::default()
    }
}

/// Deck building for sealed and draft.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LimitedDeckRules {
    /// Fewest cards; `None`: the game's deck rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_cards: Option<u32>,
    /// Most cards; `None`: no limit (the cards opened are the limit).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_cards: Option<u32>,
    /// Cards every limited deck may add as many of as it likes, without
    /// opening them (basic lands, for example), by card id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub free_cards: Vec<String>,
    /// Keep the game's copy limits too. Off (the default): a deck may use
    /// every copy it opened or picked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_copy_limits: bool,
}

impl LimitedDeckRules {
    pub fn is_default(&self) -> bool {
        *self == LimitedDeckRules::default()
    }
}

/// Players earn pack points by playing instead of opening packs freely.
/// Each pack costs pack points (1 unless the pack says otherwise), so a
/// player's points are the packs they can open: older games' "packs to
/// open" are pack points at 1 point a pack.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PackEarning {
    pub enabled: bool,
    /// Points a new player gets.
    pub starting_packs: u32,
    /// Points for a match Player 1 wins.
    pub per_win: u32,
    /// Points for a finished match Player 1 does not win.
    pub per_loss: u32,
    /// Points for every finished match, won or not (on top of the above).
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub per_match: u32,
    /// A match must reach this turn (counting every player's turns) to
    /// earn anything, so conceding at once earns nothing.
    pub min_turns: u32,
    /// What players see the points called; empty: "Pack points".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A short symbol shown with the amount (an emoji or up to 4 letters).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
}

/// The game's shop (published games): a currency players earn by playing
/// and spend on packs (each pack sets its own price, or is not sold) and on
/// premade decks, which stay hidden from the player until bought.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ShopRules {
    pub enabled: bool,
    pub currency: Currency,
    /// Premade decks for sale, in the order they are shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decks: Vec<ShopDeck>,
}

impl ShopRules {
    pub fn is_default(&self) -> bool {
        *self == ShopRules::default()
    }
}

/// The shop's currency and how players earn it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Currency {
    pub name: String,
    /// A short symbol shown with the amount (an emoji or up to 4 letters).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// A picture of it, where there is room for one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
    /// What a new player has.
    pub starting: u32,
    /// For a match Player 1 wins.
    pub per_win: u32,
    /// For a finished match Player 1 does not win.
    pub per_loss: u32,
    /// For every finished match, won or not (on top of the above).
    pub per_match: u32,
    /// A match must reach this turn to earn anything.
    pub min_turns: u32,
}

impl Default for Currency {
    fn default() -> Self {
        Self {
            name: "Coins".into(),
            icon: String::new(),
            icon_asset_id: None,
            starting: 0,
            per_win: 100,
            per_loss: 0,
            per_match: 0,
            min_turns: 3,
        }
    }
}

/// A premade deck for sale. Buying it gives the player the deck and its
/// cards.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ShopDeck {
    pub deck_id: String,
    pub price: u32,
    /// What `price` is paid in, as on a card pack.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub currency: String,
    /// On sale only on these days.
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
}

/// Most a price or a balance setting can be.
pub const MAX_PRICE: u32 = 1_000_000;
/// Most cards one pack can hold.
pub const MAX_CARDS_PER_PACK_RULE: u32 = 30;
/// Most decks the shop can sell.
pub const MAX_SHOP_DECKS: usize = 100;

impl PackEarning {
    pub fn is_default(&self) -> bool {
        *self == PackEarning::default()
    }
}

impl PackRules {
    pub fn is_default(&self) -> bool {
        *self == PackRules::default()
    }

    /// Forget a rarity that is being deleted: its weights, big reveals,
    /// guarantees and crafting amounts.
    pub fn forget_rarity(&mut self, id: &str) {
        for p in &mut self.packs {
            p.rarity_weights.remove(id);
            p.look.special_rarities.retain(|r| r != id);
            for g in &mut p.guarantees {
                g.rarity_ids.retain(|r| r != id);
            }
            p.guarantees.retain(|g| !g.rarity_ids.is_empty());
        }
        self.crafting.rarities.remove(id);
    }

    /// Whether a card is available without pulling it.
    pub fn unlocked_by_default(&self, card_id: &str) -> bool {
        !self.enabled || !self.locked_cards.iter().any(|c| c == card_id)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CollectionMode {
    /// Pulling a card once unlocks it; decks may use as many copies as the
    /// deck rules allow.
    #[default]
    Unlock,
    /// Each pulled card is one copy; decks may use only the copies owned.
    Copies,
}

impl CollectionMode {
    pub fn is_unlock(&self) -> bool {
        *self == CollectionMode::Unlock
    }
}

/// One kind of pack: its contents and how it looks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardPack {
    /// Stable id (a UUID), so players' records survive renames.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Cards pulled each time the pack is opened.
    pub cards_per_pack: u32,
    /// Cards the pack can hold, by card id.
    pub cards: Vec<String>,
    /// Rarity id -> how likely a card of that rarity is, relative to the
    /// others. Missing rarities (and cards without one) weigh 10.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rarity_weights: BTreeMap<String, u32>,
    /// A pack never holds the same card twice.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_duplicates: bool,
    /// Draw from every card of this set (a card set id) instead of `cards`,
    /// so cards added to the set later are in the pack too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_id: Option<String>,
    /// Draw from every card that fits this filter instead of `cards`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<super::pack_filter::PackFilter>,
    pub look: PackLook,
    /// Percent chance (0 to 100) that each pulled card is a foil.
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub foil_chance: f64,
    /// Foil kinds this pack can give (ids); empty: every kind.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub foil_kinds: Vec<String>,
    /// Pack points one pack costs (games that earn pack points); `None`:
    /// it cannot be opened with points, only bought in the shop.
    #[serde(skip_serializing_if = "is_one_point")]
    pub point_cost: Option<u32>,
    /// Price of one pack in the shop's currency; `None`: not sold there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<u32>,
    /// What `price` is paid in: one of the game's other currencies. Empty:
    /// the shop's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub price_currency: String,
    /// Rarities the pack promises, in each pack or within a number of packs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guarantees: Vec<PullGuarantee>,
    /// Only a campaign gives or sells this pack; it is not on the Packs
    /// screen or in the game's shop, and is opened in the campaign.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub campaign_only: bool,
    /// Players can get it only on these days; the ones they were given stay
    /// theirs to open.
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
}

fn is_one_point(p: &Option<u32>) -> bool {
    *p == Some(1)
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

/// Weight of a rarity that has none set.
pub const DEFAULT_RARITY_WEIGHT: u32 = 10;

impl Default for CardPack {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            cards_per_pack: 5,
            cards: vec![],
            rarity_weights: BTreeMap::new(),
            no_duplicates: false,
            set_id: None,
            filter: None,
            look: PackLook::default(),
            foil_chance: 0.0,
            foil_kinds: vec![],
            point_cost: Some(1),
            price: None,
            price_currency: String::new(),
            guarantees: vec![],
            campaign_only: false,
            dates: Dates::default(),
        }
    }
}

/// How a pack looks on the outside.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PackLook {
    /// Main color, and a second color it fades into.
    pub color: String,
    pub color2: String,
    pub text_color: String,
    /// Picture on the front of the pack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// How the picture fills the front: "cover" (the whole front), "window"
    /// (a framed picture under the name) or "whole" (it is the whole pack:
    /// no name, edges or colors are drawn).
    pub image_fit: PackImageFit,
    /// Short line under the name ("5 cards", "Booster"…).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tagline: String,
    /// A moving foil shine across the pack.
    pub foil: bool,
    /// Opening effects: sparks along the tear, a burst of light as the pack
    /// opens, and a glow in each card's rarity color as it flips.
    pub effects: bool,
    /// Rarities that come out with a big reveal (a burst and rays in the
    /// rarity's color).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub special_rarities: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackImageFit {
    Cover,
    #[default]
    Window,
    Whole,
}

impl Default for PackLook {
    fn default() -> Self {
        Self {
            color: "#3b5bdb".into(),
            color2: "#7048e8".into(),
            text_color: "#ffffff".into(),
            image_asset_id: None,
            image_fit: PackImageFit::Window,
            tagline: String::new(),
            foil: true,
            effects: true,
            special_rarities: vec![],
        }
    }
}

/// A game's own names for the engine's card states. Empty: the default
/// word ("Tapped", "Untapped", "Face down", "Face up").
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct GameTerms {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tapped: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub untapped: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub face_down: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub face_up: String,
    /// What the game calls a set of cards ("Set", "Expansion", "Series").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub card_set: String,
    /// What the game calls points of no element ("Colorless", "Neutral").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub colorless: String,
}

impl GameTerms {
    pub fn is_default(&self) -> bool {
        *self == GameTerms::default()
    }

    fn pick<'a>(word: &'a str, default: &'a str) -> &'a str {
        let w = word.trim();
        if w.is_empty() {
            default
        } else {
            w
        }
    }

    pub fn tapped(&self) -> &str {
        Self::pick(&self.tapped, "Tapped")
    }

    pub fn untapped(&self) -> &str {
        Self::pick(&self.untapped, "Untapped")
    }

    pub fn face_down(&self) -> &str {
        Self::pick(&self.face_down, "Face down")
    }

    pub fn face_up(&self) -> &str {
        Self::pick(&self.face_up, "Face up")
    }

    pub fn card_set(&self) -> &str {
        Self::pick(&self.card_set, "Set")
    }

    pub fn colorless(&self) -> &str {
        Self::pick(&self.colorless, "Colorless")
    }
}

/// Face-down cards. With `enabled` off every card is played face up,
/// whatever its card type or keywords say.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct FaceDownRules {
    pub enabled: bool,
    /// Players may turn their own face-down cards in play face up on their
    /// turn (a "Reveal" action). Off: only abilities turn them up.
    pub reveal: bool,
}

impl Default for FaceDownRules {
    fn default() -> Self {
        Self {
            enabled: true,
            reveal: true,
        }
    }
}

impl FaceDownRules {
    pub fn is_default(&self) -> bool {
        *self == FaceDownRules::default()
    }
}

/// The game table's layout. Everything is optional: zones are placed by
/// their role when nothing is set.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TableLayout {
    /// Asset shown for cards a player may not see (decks, face-down cards,
    /// the opponent's hand). None: a plain back in the game's colors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_back_asset_id: Option<String>,
    /// Zone id -> where and how it is shown.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub zones: std::collections::BTreeMap<String, ZoneLayout>,
    /// Colors, images and fonts of the table.
    #[serde(skip_serializing_if = "TableTheme::is_default")]
    pub theme: TableTheme,
    /// `auto`: zones sit in areas by role (or by `ZoneLayout.area`).
    /// `free`: zones sit in the boxes placed in the table designer.
    #[serde(skip_serializing_if = "is_auto_mode")]
    pub mode: TableMode,
    /// Free layout: whether other players' sides mirror the viewer's side
    /// or use their own boxes (`ZoneLayout.opponent_box`).
    #[serde(skip_serializing_if = "is_mirror")]
    pub opponent: OpponentLayout,
    /// Free layout: playmats, images, text and shapes, drawn under the zones
    /// in list order. They never take clicks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<TableLayer>,
    /// Free layout: where each player's name and resources are shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_info: Option<TableBox>,
    /// Which side the card details, choices and log sit on.
    #[serde(skip_serializing_if = "is_right")]
    pub panel: PanelSide,
    /// Battle screen: a card the pointer rests on is shown enlarged after a
    /// delay. None: off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_zoom: Option<HoverZoom>,
    /// Battle screen: small element icons on the cards on the table.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub show_elements: bool,
    /// Battle screen: how each resource and element pool amount is shown,
    /// by resource or element id. Missing: the name and the number.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub amounts: std::collections::BTreeMap<String, AmountLook>,
    /// Battle screen: choices, "may respond" prompts and the match result
    /// show in a box in the middle of the table, not only in the side panel.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub center_popups: bool,
    /// Battle screen in the published game: players may ask the computer
    /// for a suggested move.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub coach: bool,
    /// The published game keeps players' last matches to watch again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub replays: bool,
    /// Realms layout: what the creator moved or added in the table designer.
    #[serde(skip_serializing_if = "RealmsDesign::is_default")]
    pub realms: RealmsDesign,
}

/// Changes to the Realms table made in the table designer. Everything left
/// out keeps the place Homebrew gives it. Boxes are percent of the match
/// screen, whatever its shape. Kept apart from the free layout's boxes, so
/// switching between the two loses nothing.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RealmsDesign {
    /// Zone id -> where it sits.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub zones: std::collections::BTreeMap<String, RealmsPlace>,
    /// Where the other parts of the screen sit.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parts: std::collections::BTreeMap<RealmsPart, TableBox>,
    /// Images, text and shapes between the background and the cards.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<TableLayer>,
}

impl RealmsDesign {
    pub fn is_default(&self) -> bool {
        *self == RealmsDesign::default()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RealmsPlace {
    /// On the viewer's side (shared zones: the one box).
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub area_box: Option<TableBox>,
    /// On the other player's side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opponent_box: Option<TableBox>,
}

/// The parts of the Realms table that are not zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RealmsPart {
    /// The viewer's picture, name and resources.
    You,
    /// The other player's.
    Opponent,
    /// Whose turn it is, the phases, questions and the big button.
    Actions,
    /// The match options and the turn number.
    Menu,
    /// The button that opens the log.
    Log,
    /// Boss bars and the states of the match.
    Banner,
}

/// Enlarge a card when the pointer rests on it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct HoverZoom {
    /// Seconds the pointer rests on a card before it is enlarged (0 to 10).
    pub delay: f64,
    /// Height of the enlarged card, in percent of the window's height (20 to 95).
    pub size: f64,
    /// Every face-up card on the table, not only cards in hands.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub all_zones: bool,
}

impl Default for HoverZoom {
    fn default() -> Self {
        Self {
            delay: 0.6,
            size: 55.0,
            all_zones: false,
        }
    }
}

/// How a resource or element amount is drawn on the battle screen.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct AmountLook {
    #[serde(skip_serializing_if = "is_number_style")]
    pub style: AmountStyle,
    /// Replaces the resource's or element's own color.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Replaces the resource's or element's own icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
    /// Show only the icon and the amount, not the name.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_name: bool,
    /// Bar and pips: the amount of a full bar. None: the resource's maximum,
    /// else its starting amount (or the current amount when higher).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AmountStyle {
    /// Name, icon and number.
    #[default]
    Number,
    /// A bar that fills up to the maximum, with the number on it.
    Bar,
    /// One icon (or dot) per point.
    Pips,
    /// Not shown on the table.
    Hidden,
}

fn is_number_style(s: &AmountStyle) -> bool {
    *s == AmountStyle::Number
}

/// A box on the table, in percent of the table (a 16:9 surface): `x`, `y`
/// from the top left. Boxes for a player's own zones are given for the
/// player at the bottom (the viewer).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl TableBox {
    /// The same box on the opposite side of the table (turned half a turn).
    pub fn mirrored(&self) -> TableBox {
        TableBox {
            x: 100.0 - self.x - self.w,
            y: 100.0 - self.y - self.h,
            w: self.w,
            h: self.h,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TableMode {
    #[default]
    Auto,
    Free,
    /// The whole match on one screen, drawn by Homebrew ("Realms"): zones
    /// keep their areas, and everything scales to the window.
    Realms,
}

fn is_auto_mode(m: &TableMode) -> bool {
    *m == TableMode::Auto
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpponentLayout {
    #[default]
    Mirror,
    Own,
}

fn is_mirror(o: &OpponentLayout) -> bool {
    *o == OpponentLayout::Mirror
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelSide {
    #[default]
    Right,
    Left,
}

fn is_right(p: &PanelSide) -> bool {
    *p == PanelSide::Right
}

/// Which players' sides a layer is drawn for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerSide {
    /// Once, where it is placed.
    #[default]
    Table,
    /// For the viewer's side, and mirrored for every other player's side.
    EachPlayer,
}

/// A decoration on the table (a playmat, a picture, a title, a shape).
// No deny_unknown_fields here: serde does not support it with `flatten`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TableLayer {
    /// Unique within the table; the designer uses it to select the layer.
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(flatten)]
    pub kind: LayerKind,
    #[serde(rename = "box")]
    pub area: TableBox,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: f64,
    #[serde(default, skip_serializing_if = "is_table_side")]
    pub side: LayerSide,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
fn one() -> f64 {
    1.0
}
fn is_one(v: &f64) -> bool {
    *v == 1.0
}
fn is_table_side(s: &LayerSide) -> bool {
    *s == LayerSide::Table
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LayerKind {
    #[serde(rename_all = "camelCase")]
    Image {
        asset_id: String,
        #[serde(default, skip_serializing_if = "is_cover")]
        fit: BackgroundFit,
    },
    #[serde(rename_all = "camelCase")]
    Text {
        text: String,
        /// Percent of the table's height.
        #[serde(default = "text_size")]
        size: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        bold: bool,
    },
    #[serde(rename_all = "camelCase")]
    Shape {
        #[serde(default)]
        shape: LayerShape,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        border: Option<String>,
        /// Corner rounding, percent of the table's height.
        #[serde(default, skip_serializing_if = "is_zero")]
        radius: f64,
    },
}

fn text_size() -> f64 {
    4.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerShape {
    #[default]
    Rectangle,
    Ellipse,
}

/// The look of one zone's frame on the table. Unset fields use the theme.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ZoneFrame {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    /// Corner rounding in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_label: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_frame: bool,
    /// An image drawn as the zone's frame (a carved slot, a glowing ring).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// Nine-slice: how much of each image edge (percent, 1 to 50) is kept
    /// as the frame's border while the middle stretches. None: the whole
    /// image is stretched to the zone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_slice: Option<f64>,
}

impl ZoneFrame {
    pub fn is_default(&self) -> bool {
        *self == ZoneFrame::default()
    }
}

/// How the game table looks. Every field is optional: unset fields use the
/// app's own table look. Colors are CSS colors such as `#1d6b3a`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TableTheme {
    /// Color behind everything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    /// Image behind everything (a wooden table, a coffee shop...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_asset_id: Option<String>,
    /// A picture Homebrew brings, by name, when there is no image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_scene: Option<String>,
    #[serde(skip_serializing_if = "is_cover")]
    pub background_fit: BackgroundFit,
    /// Playmat drawn under each player's side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mat_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mat_asset_id: Option<String>,
    /// Fill and outline of zone frames.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone_border_color: Option<String>,
    /// Text on the table (zone names, counts, the turn bar).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// Highlights: whose turn it is, playable cards, drop targets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent_color: Option<String>,
    /// A font family name installed on the player's computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// A font file from the project's assets; used before `font_family`, and
    /// travels with the game.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_asset_id: Option<String>,
    /// A font of the game's style, used instead of the two above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_font: Option<String>,
    /// The turn bar (phase, whose turn, the end turn button) behind its text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_color: Option<String>,
    /// Buttons on the table (Next phase, End turn, Pass).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_text_color: Option<String>,
    /// An image drawn as the table's buttons.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_asset_id: Option<String>,
    /// Behind each player's name and resources.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_color: Option<String>,
    /// Behind the cards in a hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_asset_id: Option<String>,
}

impl TableTheme {
    pub fn is_default(&self) -> bool {
        *self == TableTheme::default()
    }
    /// Every asset the theme uses, with what it is used for.
    pub fn assets(&self) -> Vec<(&'static str, &str)> {
        let mut out = vec![];
        if let Some(a) = &self.background_asset_id {
            out.push(("table background", a.as_str()));
        }
        if let Some(a) = &self.mat_asset_id {
            out.push(("table playmat", a.as_str()));
        }
        if let Some(a) = &self.font_asset_id {
            out.push(("table font", a.as_str()));
        }
        if let Some(a) = &self.button_asset_id {
            out.push(("table button image", a.as_str()));
        }
        if let Some(a) = &self.hand_asset_id {
            out.push(("table hand backdrop", a.as_str()));
        }
        out
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundFit {
    /// Fill the window, cropping the image if needed.
    #[default]
    Cover,
    /// Show the whole image.
    Contain,
    /// Repeat the image.
    Tile,
}

fn is_cover(f: &BackgroundFit) -> bool {
    *f == BackgroundFit::Cover
}

impl TableLayout {
    pub fn is_default(&self) -> bool {
        *self == TableLayout::default()
    }
    /// Every asset the table uses (card back, theme, image layers), with
    /// what it is used for.
    pub fn assets(&self) -> Vec<(&'static str, &str)> {
        let mut out = vec![];
        if let Some(a) = &self.card_back_asset_id {
            out.push(("card back", a.as_str()));
        }
        out.extend(self.theme.assets());
        for a in self.amounts.values() {
            if let Some(id) = &a.icon_asset_id {
                out.push(("table amount icon", id.as_str()));
            }
        }
        for l in self.layers.iter().chain(&self.realms.layers) {
            if let LayerKind::Image { asset_id, .. } = &l.kind {
                out.push(("table image", asset_id.as_str()));
            }
        }
        for z in self.zones.values() {
            if let Some(a) = &z.frame.image_asset_id {
                out.push(("table zone frame image", a.as_str()));
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ZoneLayout {
    #[serde(skip_serializing_if = "is_auto_area")]
    pub area: TableArea,
    #[serde(skip_serializing_if = "is_auto_display")]
    pub display: ZoneDisplay,
    /// Free layout: the zone's box for the viewer's side (shared zones: the
    /// one box on the table). None: placed automatically in a free layout too.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub area_box: Option<TableBox>,
    /// Free layout with `opponent: own`: the box on the other players' side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opponent_box: Option<TableBox>,
    /// Card height in this zone, in percent of the table's height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_size: Option<f64>,
    /// Shown instead of the zone's name on the table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "ZoneFrame::is_default")]
    pub frame: ZoneFrame,
    /// Hand display: how far the cards fan out, in degrees from the first
    /// card to the last (0 to 120). None: 30.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread: Option<f64>,
    /// How a card drawn from this zone into a hand travels there.
    #[serde(skip_serializing_if = "is_slide")]
    pub draw_motion: DrawMotion,
    /// A visual effect played on a card drawn from this zone when it lands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draw_effect: Option<crate::setup::visuals::VisualSlot>,
}

/// How a drawn card travels from its zone to the hand. Only for show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawMotion {
    /// The card slides from the zone to its place in the hand.
    #[default]
    Slide,
    /// It slides face down and turns over on the way.
    Flip,
    /// It fades in where it lands.
    Fade,
    /// It appears in the hand without moving.
    None,
}

fn is_slide(m: &DrawMotion) -> bool {
    *m == DrawMotion::Slide
}

fn is_auto_area(a: &TableArea) -> bool {
    *a == TableArea::Auto
}

fn is_auto_display(d: &ZoneDisplay) -> bool {
    *d == ZoneDisplay::Auto
}

/// Where a zone sits on each player's side of the table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TableArea {
    /// By role: hand at the edge, decks and discard piles at the side,
    /// play zones in the middle.
    #[default]
    Auto,
    /// The middle of the player's side (play zones).
    Main,
    /// The column beside it (piles).
    Side,
    /// The player's edge of the table (hands).
    Edge,
}

/// How a zone's cards are drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZoneDisplay {
    /// By role: decks and discard piles as piles, hands fanned, the rest in rows.
    #[default]
    Auto,
    /// A stack showing its top card (or the card back) and a count.
    Pile,
    /// Cards side by side, wrapping to more rows.
    Row,
    /// Cards overlapping like a hand.
    Fan,
    /// Cards fanned out on a curve, as if held in a real hand.
    Hand,
}

fn is_pool(p: &ElementPayment) -> bool {
    *p == ElementPayment::default()
}

fn is_default_pool(p: &PoolSettings) -> bool {
    *p == PoolSettings::default()
}

/// A rule the engine applies continuously to cards in play zones: when a
/// card's number field is at or below a value, the card moves to a zone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StateCheck {
    #[serde(default)]
    pub description: String,
    /// Key of a number field (card type field id).
    pub field: String,
    pub at_or_below: i64,
    /// Zone id the card moves to (its owner's zone when not shared).
    pub move_to: String,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            players: 2,
            zones: vec![],
            phases: vec![],
            setup: SetupRules::default(),
            turn: TurnRules::default(),
            win_conditions: vec![],
            deck: DeckRules::default(),
            state_checks: vec![],
            element_payment: ElementPayment::default(),
            colorless_pool: PoolSettings::default(),
            table: TableLayout::default(),
            face_down: FaceDownRules::default(),
            terms: GameTerms::default(),
            packs: PackRules::default(),
            combat: CombatRules::default(),
            resource_modes: BTreeMap::new(),
            front_end: FrontEnd::default(),
            element_damage: vec![],
            sound: SoundRules::default(),
            tags: vec![],
            tokens_vanish: false,
            progression: ProgressionRules::default(),
            campaigns: Default::default(),
            live: Default::default(),
            formats: vec![],
            main_format: String::new(),
            shared_abilities: vec![],
            states: vec![],
            board: None,
            teams: None,
            markets: vec![],
            style: StylePalette::default(),
            rulebook: Rulebook::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Visibility {
    /// Everyone sees the cards.
    #[default]
    Public,
    /// Only the owner sees the cards (a hand).
    Owner,
    /// Nobody sees the cards (a face-down deck).
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ZoneRole {
    Deck,
    Hand,
    Play,
    Discard,
    #[default]
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Zone {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub role: ZoneRole,
    #[serde(default)]
    pub visibility: Visibility,
    /// Card order matters (e.g. a deck).
    #[serde(default)]
    pub ordered: bool,
    /// One zone for all players instead of one each.
    #[serde(default)]
    pub shared: bool,
    #[serde(default)]
    pub max_cards: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Phase {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// With responses on: before this phase ends, the other players may
    /// respond (for example in an end step).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub response_window: bool,
    /// Skip this phase on the first turn: only the first player's first
    /// turn, or every player's first turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_first_turn: Option<FirstTurnSkip>,
    /// Everyone places cards face down at the same time in this phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<super::secret::SecretPhase>,
}

/// Whose first turn skips a phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FirstTurnSkip {
    /// Only the very first turn of the match (the player going first).
    FirstPlayer,
    /// Each player's first turn.
    EveryPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FirstPlayer {
    #[default]
    Random,
    Choose,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SetupRules {
    pub starting_hand: u32,
    pub first_player: FirstPlayer,
    /// Whether the first player draws on their first turn.
    pub first_turn_draw: bool,
    /// Players may shuffle their opening hand back and draw a new one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mulligan: Option<MulliganRules>,
    /// Extra cards in the opening hand of every player who does not go
    /// first (to make up for going second).
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub later_player_cards: u32,
    /// Resource id -> extra starting amount for every player who does not
    /// go first.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub later_player_resources: BTreeMap<String, i64>,
    /// Cards dealt from each player's deck into other zones before the
    /// first turn (prize cards, life cards, shields).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub opening_deals: Vec<OpeningDeal>,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

impl Default for SetupRules {
    fn default() -> Self {
        Self {
            starting_hand: 5,
            first_player: FirstPlayer::Random,
            first_turn_draw: false,
            mulligan: None,
            later_player_cards: 0,
            later_player_resources: BTreeMap::new(),
            opening_deals: vec![],
        }
    }
}

/// Mulligans: after the opening hands are drawn, each player in turn order
/// may shuffle their hand into their deck and draw again.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct MulliganRules {
    /// Most mulligans one player may take.
    pub max: u32,
    /// Each mulligan draws this many cards fewer than the one before.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub fewer_each_time: u32,
    /// The first mulligan draws a full hand (the reduction starts with the
    /// second).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub free_first: bool,
    /// Bottom: every mulligan draws a full hand, and a player who keeps
    /// puts one card on the bottom of their deck for each mulligan taken.
    #[serde(skip_serializing_if = "MulliganStyle::is_shuffle")]
    pub style: MulliganStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MulliganStyle {
    /// Shuffle the hand back and draw a (possibly smaller) new hand.
    #[default]
    Shuffle,
    /// Draw a full hand again, then put a card on the bottom for each
    /// mulligan taken.
    Bottom,
}

impl MulliganStyle {
    pub fn is_shuffle(&self) -> bool {
        *self == MulliganStyle::Shuffle
    }
}

impl Default for MulliganRules {
    fn default() -> Self {
        Self {
            max: 1,
            fewer_each_time: 0,
            free_first: false,
            style: MulliganStyle::Shuffle,
        }
    }
}

/// Before the first turn, move cards from the top of each player's deck to
/// one of their zones.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpeningDeal {
    /// Zone key; each player's own copy (or the shared zone).
    pub zone: String,
    pub count: u32,
    /// The dealt cards are face down in that zone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face_down: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TurnRules {
    pub draw_per_turn: u32,
    pub max_hand_size: Option<u32>,
    /// Phase id in which the turn's draw happens; empty means the first phase.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub draw_phase: String,
    /// The active player's tapped cards untap when their turn starts.
    pub untap_each_turn: bool,
    /// Whether players may respond to each other's actions.
    #[serde(skip_serializing_if = "ResponseRules::is_off")]
    pub responses: ResponseRules,
    /// Automatic: the turn's cards are drawn when the draw phase starts.
    /// Manual: the active player draws them from their deck during the draw
    /// phase, up to `draw_per_turn` (the draw limit). Effects that draw are
    /// never limited.
    #[serde(skip_serializing_if = "DrawMode::is_automatic")]
    pub draw_mode: DrawMode,
    /// Manual draw: cards not drawn by the end of the draw phase are drawn
    /// then (on), or skipped (off).
    #[serde(skip_serializing_if = "is_true")]
    pub draw_required: bool,
    /// When several of one player's abilities trigger at once, that player
    /// picks the order they resolve in (off: the order the cards are in).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub order_triggers: bool,
    /// Seconds a player has to answer a decision before it is answered for
    /// them (a "you may" declined, an optional pick skipped, anything else
    /// picked at random). 0: no time limit. Tables may turn the timer off.
    #[serde(skip_serializing_if = "is_default_decision_seconds")]
    pub decision_seconds: u32,
}

pub const DEFAULT_DECISION_SECONDS: u32 = 5;
pub const MAX_DECISION_SECONDS: u32 = 300;

fn is_default_decision_seconds(n: &u32) -> bool {
    *n == DEFAULT_DECISION_SECONDS
}

fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DrawMode {
    #[default]
    Automatic,
    Manual,
}

impl DrawMode {
    pub fn is_automatic(&self) -> bool {
        *self == DrawMode::Automatic
    }
}

impl Default for TurnRules {
    fn default() -> Self {
        Self {
            draw_mode: DrawMode::Automatic,
            draw_required: true,
            draw_per_turn: 1,
            max_hand_size: None,
            draw_phase: String::new(),
            untap_each_turn: true,
            responses: ResponseRules::default(),
            order_triggers: false,
            decision_seconds: DEFAULT_DECISION_SECONDS,
        }
    }
}

/// Responding: when something is waiting to resolve, players take turns
/// to respond with Response-speed cards and abilities, or pass.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ResponseRules {
    /// Off: everything waiting resolves on its own (no responding).
    pub enabled: bool,
    pub resolve: ResolveMode,
    /// Skip a player who has nothing they could respond with. Faster, but
    /// tells the others that the player has nothing.
    pub auto_pass: bool,
}

impl Default for ResponseRules {
    fn default() -> Self {
        Self {
            enabled: false,
            resolve: ResolveMode::OneAtATime,
            auto_pass: true,
        }
    }
}

impl ResponseRules {
    pub fn is_off(&self) -> bool {
        *self == ResponseRules::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ResolveMode {
    /// After everyone passes, the top item resolves; then everyone may
    /// respond again before the next one.
    #[default]
    OneAtATime,
    /// After everyone passes, everything waiting resolves.
    WholeChain,
}

/// When a card can be played, or an activated ability used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Speed {
    /// On your own turn, while nothing is waiting to resolve.
    #[default]
    Normal,
    /// Also in response, whenever you may respond.
    Response,
}

impl Speed {
    pub fn is_normal(&self) -> bool {
        *self == Speed::Normal
    }
}

// The condition variant holds a whole condition tree; win rules are few.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum WinCondition {
    /// A player loses when their resource reaches this value or lower.
    #[serde(rename_all = "camelCase")]
    ResourceAtOrBelow { resource_id: String, value: i64 },
    /// A player wins when their resource reaches this value or higher.
    #[serde(rename_all = "camelCase")]
    ResourceAtOrAbove { resource_id: String, value: i64 },
    /// A player loses when they must draw from an empty zone.
    #[serde(rename_all = "camelCase")]
    EmptyZoneDraw { zone: String },
    #[serde(rename_all = "camelCase")]
    Custom { description: String },
    /// A player wins (or loses) as soon as a condition holds for them, with
    /// that player as "you" ("control 5 Units", "have no cards in hand").
    #[serde(rename_all = "camelCase")]
    Condition {
        condition: Condition,
        #[serde(default)]
        result: WinResult,
        /// Shown as the reason ("controls five Dragons").
        #[serde(default)]
        description: String,
    },
    /// The match ends once this many turns have ended (counting every
    /// player's turns). The player with the most of the resource wins; with
    /// no resource, or on a tie, nobody wins.
    #[serde(rename_all = "camelCase")]
    TurnLimit {
        turns: u32,
        #[serde(default)]
        resource_id: Option<String>,
    },
}

/// What meeting a condition win rule does to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WinResult {
    #[default]
    Win,
    Lose,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DeckRules {
    pub min_size: u32,
    pub max_size: Option<u32>,
    pub max_copies: Option<u32>,
    /// Rarity id -> copy limit, overriding `max_copies`.
    pub max_copies_by_rarity: BTreeMap<String, u32>,
    /// Elements a deck may use; empty means any. Cards with no element are
    /// always allowed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allowed_elements: Vec<String>,
    /// Most different elements one deck may mix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_elements: Option<u32>,
    /// Creator-defined rules: how many cards matching a filter a deck must
    /// or may have ("at most 3 Spells", "at least 1 Legendary").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom: Vec<DeckRule>,
    /// Optional leader rule: each deck picks one card to lead it (like a
    /// commander). None: decks have no leader.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<LeaderRule>,
    /// Optional second deck per player (an extra deck, a side deck, an
    /// artifact deck), with its own deck-building rules. None: one deck.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary: Option<SecondaryDeckRule>,
}

/// Players bring a primary deck and, with this rule, a secondary deck that
/// starts the match in its own zone. Each saved deck is one or the other.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SecondaryDeckRule {
    /// What the game calls the main deck ("Primary", "Main deck").
    pub primary_label: String,
    /// What the game calls the second deck ("Secondary", "Extra deck").
    pub label: String,
    /// Zone the secondary deck starts the match in (the player's copy).
    pub zone: String,
    /// Shuffled at the start of the match.
    pub shuffle: bool,
    /// Players must bring one to start a match.
    pub required: bool,
    /// Cards can be played straight from the secondary deck's zone, as
    /// from the hand (otherwise only effects take them out).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub playable: bool,
    /// Only cards of these types may be in a secondary deck; empty: any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_type_ids: Vec<String>,
    /// Cards of those types may only be in the secondary deck, never in
    /// the primary deck.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_there: bool,
    pub min_size: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_size: Option<u32>,
    /// Copies of a card; none: the game's usual copy limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_copies: Option<u32>,
    /// Counted rules for secondary decks only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom: Vec<DeckRule>,
    /// Cards that started in the secondary deck go back to it instead of
    /// going to a discard zone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub return_to_it: bool,
    /// How a returning card goes back: shuffled in, or on the bottom.
    #[serde(skip_serializing_if = "ReturnPlace::is_shuffle")]
    pub return_place: ReturnPlace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ReturnPlace {
    #[default]
    Shuffle,
    Bottom,
}

impl ReturnPlace {
    pub fn is_shuffle(&self) -> bool {
        *self == ReturnPlace::Shuffle
    }
}

impl Default for SecondaryDeckRule {
    fn default() -> Self {
        Self {
            primary_label: "Primary".into(),
            label: "Secondary".into(),
            zone: String::new(),
            shuffle: false,
            required: false,
            playable: false,
            card_type_ids: vec![],
            only_there: false,
            min_size: 0,
            max_size: Some(15),
            max_copies: None,
            custom: vec![],
            return_to_it: false,
            return_place: ReturnPlace::Shuffle,
        }
    }
}

/// Each deck names one leader card. The creator names the role ("Leader",
/// "Commander", "Hero"...), says which cards may lead, where the leader
/// starts a match and whether the deck must follow its elements.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LeaderRule {
    /// What the game calls a leader.
    pub label: String,
    /// Which cards may lead a deck.
    pub eligible: LeaderEligibility,
    /// The leader counts toward the deck's size (it always counts for copy
    /// limits and custom rules).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub counts_toward_size: bool,
    /// Zone the leader starts a match in; empty: the player's hand.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub start_zone: String,
    /// The leader can be played from its starting zone as if from the hand.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub playable_from_start: bool,
    /// The leader never leaves its starting zone: effects, state checks
    /// and plays can't move it (developer moves on the test bench still
    /// can). Needs a starting zone other than the hand.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stays: bool,
    /// Every card must match the leader's elements: each element of the
    /// card (its element fields and the elements named in its element cost)
    /// must be one of the leader's, or always allowed. Cards with no element
    /// at all are always allowed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub match_elements: bool,
    /// Only check cards whose element cost names an element; other cards
    /// are allowed whatever their element fields say.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_element_costs: bool,
    /// Elements always allowed, whatever the leader's elements.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub always_allowed_elements: Vec<String>,
    /// Leader cards may set the player's stats (starting and per-turn
    /// resources, hand size, draws, starting cards and deck limits; see
    /// [`super::leader::LeaderStats`]). Off: the card editor hides the
    /// section and matches ignore saved stats.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub leader_stats: bool,
}

impl Default for LeaderRule {
    fn default() -> Self {
        Self {
            label: "Leader".into(),
            eligible: LeaderEligibility::default(),
            counts_toward_size: false,
            start_zone: String::new(),
            playable_from_start: false,
            stays: false,
            match_elements: false,
            only_element_costs: false,
            always_allowed_elements: vec![],
            leader_stats: false,
        }
    }
}

/// Which cards may lead a deck. Every list that is set must be met; all
/// empty: any card may lead.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LeaderEligibility {
    /// The leader is one of these card types.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_type_ids: Vec<String>,
    /// The leader has one of these rarities.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rarity_ids: Vec<String>,
    /// The leader has every one of these tags (case-insensitive).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// One creator-defined deck rule.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DeckRule {
    /// Shown when the rule is broken, such as "Spells".
    pub name: String,
    pub filter: DeckCardFilter,
    /// Fewest matching cards (counting copies).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// Most matching cards (counting copies).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
    /// "Or": a card also counts when it matches any of these, so one rule
    /// can count "Alteration cards, Prankster cards or Raccoon cards".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub or_filters: Vec<DeckCardFilter>,
    /// Every card in the deck must match the rule ("only these cards");
    /// the minimum and maximum are then not needed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub every_card: bool,
}

impl DeckRule {
    /// The rule's filter and its "or" filters; a card counts when it
    /// matches any of them.
    pub fn filters(&self) -> impl Iterator<Item = &DeckCardFilter> {
        std::iter::once(&self.filter).chain(&self.or_filters)
    }

    pub fn filters_mut(&mut self) -> impl Iterator<Item = &mut DeckCardFilter> {
        std::iter::once(&mut self.filter).chain(&mut self.or_filters)
    }
}

/// Which cards a deck rule counts. Unset parts match anything.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DeckCardFilter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_type_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity_id: Option<String>,
    /// A tag in any of the card's tag fields (case-insensitive).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
}

// --------------------------------------------------------------------- cards

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub card_type_id: String,
    pub name: String,
    #[serde(default)]
    pub is_demo: bool,
    /// Field id -> value, as defined by the card type.
    #[serde(default)]
    pub values: serde_json::Map<String, serde_json::Value>,
    /// Values kept aside after a type change: field key -> ParkedValue.
    #[serde(default)]
    pub parked: serde_json::Map<String, serde_json::Value>,
    /// Set while the card is in the trash.
    #[serde(default)]
    pub deleted_at: Option<String>,
    /// The card's own template choice; `None` uses its card type's default.
    #[serde(default)]
    pub template_id: Option<String>,
    /// Published template version the card is drawn with; `None` = latest.
    #[serde(default)]
    pub template_version: Option<u32>,
    /// Per-card adjustments: component id -> [`LayoutOverride`].
    #[serde(default)]
    pub layout: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

/// A value kept aside because the card's new type has no field for it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParkedValue {
    pub label: String,
    pub value: serde_json::Value,
    pub from_type_id: String,
    pub from_type_name: String,
    pub parked_at: String,
}

// ----------------------------------------------------------------- templates

/// A card layout. Components are drawn in list order (first = bottom layer).
/// Sizes are in design pixels; the standard 2.5 x 3.5 inch card at 300 dpi
/// is 750 x 1050.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TemplateData {
    pub description: String,
    pub width: u32,
    pub height: u32,
    pub corner_radius: f64,
    pub background: Option<Paint>,
    pub components: Vec<Component>,
    /// Text drawn between a card's tags (subtypes); missing = " * ".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_separator: Option<String>,
}

impl Default for TemplateData {
    fn default() -> Self {
        Self {
            description: String::new(),
            width: 750,
            height: 1050,
            corner_radius: 36.0,
            background: Some(Paint::Fixed {
                color: "#ffffff".into(),
            }),
            components: vec![],
            tag_separator: None,
        }
    }
}

/// A color: fixed, or taken from the card (its first element, its rarity or
/// its card type), with a fallback when the card has none.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Paint {
    Fixed {
        color: String,
    },
    /// The first element of the card's first element field (or of `field`).
    #[serde(rename_all = "camelCase")]
    Element {
        fallback: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        field: Option<String>,
    },
    Rarity {
        fallback: String,
    },
    CardType {
        fallback: String,
    },
    /// Every element of the card, in order (up to 5), blended or split
    /// like a gradient; one element gives a plain color.
    #[serde(rename_all = "camelCase")]
    Elements {
        fallback: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        field: Option<String>,
    },
    /// The color of the card's first tag that has one (game rules, Tags).
    Tags {
        fallback: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ComponentKind {
    /// Text with `{placeholders}` for card values: names, rules text, stats.
    #[default]
    Text,
    /// Rectangle or ellipse: backgrounds, borders, frames, stat badges.
    Shape,
    /// An image from a card field (artwork window) or a fixed asset.
    Image,
    /// Icons of the card's elements.
    ElementIcons,
    /// The card's keywords.
    Keywords,
    /// The card's cost, one entry per resource.
    Cost,
    /// The symbol of the card's set (its icon, or its code). With a fill the
    /// icon is drawn as a silhouette in that color (for example the card's
    /// rarity color).
    SetSymbol,
    /// A number field drawn as repeated symbols: four stars for Level 4. The
    /// symbol is the component's shape, fill, border and icon.
    Symbols,
}

/// How a `Symbols` component repeats its symbol.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SymbolStyle {
    /// Most symbols drawn; a larger number shows one symbol and the number.
    pub max: u32,
    /// Also draw the symbols up to `max` that the number does not reach, in
    /// this color (3 of 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<Paint>,
    /// Space between symbols, as a part of their size.
    pub gap: f64,
}

impl Default for SymbolStyle {
    fn default() -> Self {
        Self {
            max: 10,
            empty: None,
            gap: 0.15,
        }
    }
}

/// Most symbols one component can draw.
pub const MAX_SYMBOLS: u32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ShapeKind {
    #[default]
    Rect,
    Ellipse,
    Triangle,
    Diamond,
    Hexagon,
    Octagon,
    Star,
    Shield,
    Heart,
    Banner,
    /// The silhouette of an uploaded icon (`shape_asset_id`), filled with
    /// the component's fill; without a fill the icon is drawn as it is.
    Custom,
}

/// More colors after the fill (up to 5 colors in all), at an angle in
/// degrees (0 = left to right, 90 = top to bottom). `sharp` splits the
/// colors into even bands instead of blending them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Gradient {
    #[serde(default)]
    pub stops: Vec<Paint>,
    /// Older templates: a single second color. Read as the first stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Paint>,
    #[serde(default)]
    pub angle: f64,
    #[serde(default)]
    pub sharp: bool,
}

/// Most colors a fill can blend or split.
pub const MAX_PAINT_COLORS: usize = 5;

/// A drop shadow, or a glow when the offset is zero.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Shadow {
    pub color: Paint,
    pub blur: f64,
    pub x: f64,
    pub y: f64,
    pub opacity: f64,
}

impl Default for Shadow {
    fn default() -> Self {
        Self {
            color: Paint::Fixed {
                color: "#000000".into(),
            },
            blur: 8.0,
            x: 0.0,
            y: 4.0,
            opacity: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ImageFit {
    #[default]
    Cover,
    Contain,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    Start,
    #[default]
    Center,
    End,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct FontStyle {
    /// A font asset id, or empty for the built-in font `family`.
    pub asset_id: Option<String>,
    /// Built-in family: "sans", "serif" or "mono".
    pub family: String,
    /// A font of the game's style, used instead of `asset_id` and `family`
    /// while the style has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_font: Option<String>,
    pub size: f64,
    pub weight: u16,
    pub italic: bool,
    pub line_height: f64,
    pub align: Align,
    pub valign: Align,
    pub color: Option<Paint>,
    /// Shrink the text (down to `min_size`) until it fits its box.
    pub auto_shrink: bool,
    pub min_size: f64,
    pub uppercase: bool,
    /// Extra space between letters, in pixels.
    pub letter_spacing: f64,
    /// Bends lines along a circle: the degrees of it they span, up in the
    /// middle, or down when negative.
    #[serde(skip_serializing_if = "is_zero")]
    pub curve: f64,
    /// Outline around each letter.
    pub outline: Option<Paint>,
    pub outline_width: f64,
    pub shadow: Option<Shadow>,
}

impl Default for FontStyle {
    fn default() -> Self {
        Self {
            asset_id: None,
            family: "sans".into(),
            named_font: None,
            size: 40.0,
            weight: 400,
            italic: false,
            line_height: 1.2,
            align: Align::Start,
            valign: Align::Start,
            color: Some(Paint::Fixed {
                color: "#111111".into(),
            }),
            auto_shrink: true,
            min_size: 14.0,
            uppercase: false,
            letter_spacing: 0.0,
            curve: 0.0,
            outline: None,
            outline_width: 0.0,
            shadow: None,
        }
    }
}

/// Which part of an image shows: zoom >= 1, x/y are the focus point (0..1).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Crop {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            zoom: 1.0,
        }
    }
}

/// Show a component only when a card value meets a test. A component with
/// several rules is shown when all of them hold.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShowRule {
    /// A field key of the card's type, or "name".
    pub field: String,
    pub op: super::cards::FilterOp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Component {
    /// Stable key, unique in the template; per-card adjustments refer to it.
    pub id: String,
    /// Layer name shown in the designer.
    pub name: String,
    pub kind: ComponentKind,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rotation: f64,
    pub opacity: f64,
    pub hidden: bool,
    pub locked: bool,
    /// Components with the same group key are selected and moved together.
    pub group: Option<String>,
    pub show_when: Vec<ShowRule>,
    // Box style (every kind).
    pub fill: Option<Paint>,
    /// Blend the fill into a second color.
    pub gradient: Option<Gradient>,
    pub shadow: Option<Shadow>,
    pub stroke: Option<Paint>,
    pub stroke_width: f64,
    pub radius: f64,
    pub shape: ShapeKind,
    /// Icon asset for `ShapeKind::Custom`.
    pub shape_asset_id: Option<String>,
    // Text, keywords and cost.
    pub text: String,
    pub font: FontStyle,
    pub padding: f64,
    // Image.
    pub image_field: Option<String>,
    pub image_asset_id: Option<String>,
    pub fit: ImageFit,
    pub crop: Crop,
    // Element icons, keywords and cost: the card field to read.
    pub field: Option<String>,
    /// Cost: how amounts are drawn (repeat the symbol, or one symbol with
    /// the number in it).
    #[serde(skip_serializing_if = "CostStyle::is_auto")]
    pub cost_style: CostStyle,
    /// Shapes: when the card's rarity has an icon, draw that icon's
    /// silhouette instead of the shape (the shape is the fallback).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rarity_icon: bool,
    /// Symbols: how the number is drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbols: Option<SymbolStyle>,
    /// Text and keywords: the box takes the height of its text, and other
    /// components make room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grow: Option<Grow>,
    /// Image: how far, in pixels, the picture fades out at its edges.
    #[serde(skip_serializing_if = "is_zero")]
    pub soft_edge: f64,
    /// How the component mixes with what is drawn below it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<Blend>,
}

/// Blend modes, named as in CSS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Blend {
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    HardLight,
    SoftLight,
    ColorDodge,
    ColorBurn,
    Color,
    Luminosity,
}

/// How a text box follows the height of its text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Grow {
    pub direction: GrowDirection,
    /// The box is never lower or higher than this.
    pub min: f64,
    pub max: f64,
    /// What the other components do. Ids that are gone are ignored.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<GrowOther>,
}

impl Default for Grow {
    fn default() -> Self {
        Self {
            direction: GrowDirection::Down,
            min: 0.0,
            max: 4000.0,
            others: vec![],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum GrowDirection {
    #[default]
    Down,
    Up,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GrowOther {
    pub id: String,
    pub how: GrowHow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GrowHow {
    /// Moves out of the way.
    Move,
    /// Gives up the room: its near edge moves, its far edge stays.
    Shrink,
    /// Its far edge follows, such as a panel behind the text.
    Stretch,
}

/// How a cost component draws an amount such as 3 Fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CostStyle {
    /// Element costs repeat the symbol up to 4 times; other amounts show a number.
    #[default]
    Auto,
    /// Repeat the symbol once per point (up to 10), for every cost.
    Repeat,
    /// One symbol with the amount written in it.
    Number,
}

impl CostStyle {
    pub fn is_auto(&self) -> bool {
        *self == CostStyle::Auto
    }
}

impl Default for Component {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: ComponentKind::Text,
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
            rotation: 0.0,
            opacity: 1.0,
            hidden: false,
            locked: false,
            group: None,
            show_when: vec![],
            fill: None,
            gradient: None,
            shadow: None,
            stroke: None,
            stroke_width: 0.0,
            radius: 0.0,
            shape: ShapeKind::Rect,
            shape_asset_id: None,
            text: String::new(),
            font: FontStyle::default(),
            padding: 0.0,
            image_field: None,
            image_asset_id: None,
            fit: ImageFit::Cover,
            crop: Crop::default(),
            field: None,
            cost_style: CostStyle::Auto,
            rarity_icon: false,
            symbols: None,
            grow: None,
            soft_edge: 0.0,
            blend: None,
        }
    }
}

/// Adjustments one card makes to one template component. Template updates
/// never change these; overrides for components a new version no longer has
/// are kept (and reported) in case the component comes back.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LayoutOverride {
    pub hidden: Option<bool>,
    pub font_size: Option<f64>,
    pub crop: Option<Crop>,
    pub text: Option<String>,
}

/// A published version of a template.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemplateVersion {
    pub template_id: String,
    pub version: u32,
    pub data: serde_json::Value,
    pub note: String,
    pub created_at: String,
}
