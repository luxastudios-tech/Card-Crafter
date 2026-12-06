//! Data model for a project's game setup.
//!
//! Every setup item is stored as core columns (id, name, order, demo flag)
//! plus a typed `data` document defined here. Nothing in this file encodes the
//! rules of a particular game: the structures only describe what a game
//! creator configured. Unknown fields are rejected so typos are caught.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
}

impl SetupKind {
    pub const ALL: [SetupKind; 6] = [
        SetupKind::Rarity,
        SetupKind::Resource,
        SetupKind::Element,
        SetupKind::Keyword,
        SetupKind::Requirement,
        SetupKind::CardType,
    ];

    pub fn table(self) -> &'static str {
        match self {
            SetupKind::CardType => "card_types",
            SetupKind::Element => "elements",
            SetupKind::Resource => "resources",
            SetupKind::Keyword => "keywords",
            SetupKind::Requirement => "requirements",
            SetupKind::Rarity => "rarities",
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TypeRestrictions {
    /// Overrides the game's copy limit for cards of this type.
    pub max_copies_per_deck: Option<u32>,
    /// Zone ids cards of this type may be played to. Empty means no restriction.
    pub play_zones: Vec<String>,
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
}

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
    /// Reserved for the mechanics engine: the effect this keyword runs.
    /// Stored as-is until effects exist; always `null` for now.
    pub behavior: Option<serde_json::Value>,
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
    Opponent,
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Comparison {
    #[default]
    AtLeast,
    AtMost,
    Exactly,
}

/// A summoning condition tree. Board-state, card-based and elemental checks
/// are all `cardCount` with different zones and filters.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Condition {
    All { conditions: Vec<Condition> },
    Any { conditions: Vec<Condition> },
    Not { condition: Box<Condition> },
    /// Pay an amount of a resource. `amount: null` means "the card's own cost".
    #[serde(rename_all = "camelCase")]
    ResourceCost { resource_id: String, amount: Option<i64> },
    /// Have at least `amount` of a resource, without paying it.
    #[serde(rename_all = "camelCase")]
    ResourceAtLeast { resource_id: String, amount: i64 },
    #[serde(rename_all = "camelCase")]
    CardCount {
        zone: String,
        #[serde(default)]
        owner: Owner,
        #[serde(default)]
        card_type_id: Option<String>,
        #[serde(default)]
        element_id: Option<String>,
        #[serde(default)]
        comparison: Comparison,
        count: u32,
    },
    /// Anything the visual options cannot express. Becomes runnable when
    /// custom effects can be attached in the mechanics phase.
    #[serde(rename_all = "camelCase")]
    Custom {
        description: String,
        #[serde(default)]
        effect_id: Option<String>,
    },
}

// ------------------------------------------------------------------ rarities

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RarityData {
    pub color: String,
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
}

impl Default for SetupRules {
    fn default() -> Self {
        Self { starting_hand: 5, first_player: FirstPlayer::Random, first_turn_draw: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TurnRules {
    pub draw_per_turn: u32,
    pub max_hand_size: Option<u32>,
}

impl Default for TurnRules {
    fn default() -> Self {
        Self { draw_per_turn: 1, max_hand_size: None }
    }
}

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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DeckRules {
    pub min_size: u32,
    pub max_size: Option<u32>,
    pub max_copies: Option<u32>,
    /// Rarity id -> copy limit, overriding `max_copies`.
    pub max_copies_by_rarity: BTreeMap<String, u32>,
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
