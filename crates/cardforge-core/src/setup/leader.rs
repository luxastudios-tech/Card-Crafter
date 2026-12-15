//! Leader stats: a leader card may set its player's stats for the match
//! (like a wizard deciding your health, mana and starting cards).
//!
//! Stored on the card in the reserved value key [`CARD_LEADER_KEY`], so it
//! travels with the card through duplication, import, export and published
//! games without a schema change. Only used when the game's leader rule has
//! `leader_stats` on and the card leads a deck; otherwise it is ignored.
//!
//! Every setting is optional: anything left unset uses the game's rules.

use super::model::{DeckCardFilter, DeckRule};
use super::validate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The card value key that holds a card's [`LeaderStats`].
pub const CARD_LEADER_KEY: &str = "$leader";

const MAX_RESOURCES: usize = 50;
const MAX_STARTING_CARDS: usize = 60;
const MAX_STARTING_COPIES: u32 = 40;
const MAX_DECK_RULES: usize = 30;
const MAX_NAME: usize = 60;
const MAX_AMOUNT: i64 = 1_000_000_000;

/// What a leader card sets for its player.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LeaderStats {
    /// Resource id -> this leader's numbers for it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub resources: BTreeMap<String, ResourceStats>,
    /// Cards in the opening hand (replaces the game's starting hand).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starting_hand: Option<u32>,
    /// Cards drawn each turn (replaces the game's draws per turn).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draw_per_turn: Option<u32>,
    /// Cards shuffled into the player's deck when the match begins, on top
    /// of the deck's own cards. They are not part of the saved deck and do
    /// not count toward its size or limits.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub starting_cards: Vec<StartingCard>,
    /// Deck limits that apply only to decks this card leads (proficiencies
    /// and deficiencies: "at most 0 Water cards", "at least 5 Fire cards").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deck_rules: Vec<DeckRule>,
    /// Main deck size for decks this card leads (replaces the game's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_min_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_max_size: Option<u32>,
    /// Secondary deck size for decks built for this leader (games with a
    /// secondary deck rule; replaces the rule's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_min_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_max_size: Option<u32>,
    /// Card types allowed in the secondary deck (replaces the rule's list).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub secondary_card_type_ids: Vec<String>,
    /// Counted rules for the secondary deck only, on top of the rule's own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub secondary_deck_rules: Vec<DeckRule>,
}

/// A leader's numbers for one resource. Unset parts use the resource's own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ResourceStats {
    /// The amount the player starts the match with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starting: Option<i64>,
    /// Gained at the start of each of the player's turns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_turn: Option<i64>,
    /// The most the player can have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
}

impl ResourceStats {
    pub fn is_empty(&self) -> bool {
        self.starting.is_none() && self.per_turn.is_none() && self.max.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartingCard {
    pub card_id: String,
    pub count: u32,
}

impl LeaderStats {
    pub fn is_empty(&self) -> bool {
        self == &LeaderStats::default()
    }

    /// Ids of the setup items the stats name, by kind.
    pub fn setup_refs(&self) -> Vec<(super::model::SetupKind, String, String)> {
        use super::model::SetupKind;
        let mut out = vec![];
        for id in self.resources.keys() {
            out.push((SetupKind::Resource, id.clone(), "leader stats".to_string()));
        }
        for id in &self.secondary_card_type_ids {
            out.push((
                SetupKind::CardType,
                id.clone(),
                "leader secondary deck card types".to_string(),
            ));
        }
        for d in self.deck_rules.iter().chain(&self.secondary_deck_rules) {
            let detail = format!("leader deck rule \"{}\"", d.name);
            for (id, kind) in filter_ids(&d.filter) {
                out.push((kind, id.to_string(), detail.clone()));
            }
        }
        out
    }
}

pub(crate) fn filter_ids(f: &DeckCardFilter) -> Vec<(&str, super::model::SetupKind)> {
    use super::model::SetupKind;
    [
        (&f.card_type_id, SetupKind::CardType),
        (&f.element_id, SetupKind::Element),
        (&f.keyword_id, SetupKind::Keyword),
        (&f.rarity_id, SetupKind::Rarity),
    ]
    .into_iter()
    .filter_map(|(id, k)| id.as_deref().map(|i| (i, k)))
    .collect()
}

/// Read and check a card's leader stats value. Empty stats give `None`.
pub fn parse(v: &Value) -> Result<Option<LeaderStats>, String> {
    let s: LeaderStats = serde_json::from_value(v.clone())
        .map_err(|e| format!("leader stats are not valid: {e}"))?;
    check(&s)?;
    Ok((!s.is_empty()).then_some(s))
}

fn check(s: &LeaderStats) -> Result<(), String> {
    if s.resources.len() > MAX_RESOURCES {
        return Err("leader stats: too many resources".into());
    }
    for (id, r) in &s.resources {
        validate::uuid(id)
            .map_err(|_| "leader stats name a resource that is not valid".to_string())?;
        for v in [r.starting, r.per_turn, r.max].into_iter().flatten() {
            if v.abs() > MAX_AMOUNT {
                return Err("leader stats: an amount is too large".into());
            }
        }
        if let (Some(start), Some(max)) = (r.starting, r.max) {
            if start > max {
                return Err("leader stats: a starting amount is above its maximum".into());
            }
        }
    }
    if s.starting_hand.is_some_and(|n| n > 100) || s.draw_per_turn.is_some_and(|n| n > 100) {
        return Err("leader stats: hand size and draws per turn can be at most 100".into());
    }
    if s.starting_cards.len() > MAX_STARTING_CARDS {
        return Err(format!(
            "leader stats: at most {MAX_STARTING_CARDS} different starting cards"
        ));
    }
    for c in &s.starting_cards {
        validate::uuid(&c.card_id)
            .map_err(|_| "leader stats name a starting card that is not valid".to_string())?;
        if c.count == 0 || c.count > MAX_STARTING_COPIES {
            return Err(format!(
                "leader stats: a starting card needs 1 to {MAX_STARTING_COPIES} copies"
            ));
        }
    }
    if s.deck_rules.len() > MAX_DECK_RULES {
        return Err(format!("leader stats: at most {MAX_DECK_RULES} deck rules"));
    }
    for d in &s.deck_rules {
        deck_rule(d)?;
    }
    if s.secondary_deck_rules.len() > MAX_DECK_RULES {
        return Err(format!(
            "leader stats: at most {MAX_DECK_RULES} secondary deck rules"
        ));
    }
    for d in &s.secondary_deck_rules {
        deck_rule(d)?;
    }
    for (min, max, what) in [
        (s.deck_min_size, s.deck_max_size, "deck"),
        (s.secondary_min_size, s.secondary_max_size, "secondary deck"),
    ] {
        if min.is_some_and(|n| n > 1000) || max.is_some_and(|n| n > 1000) {
            return Err(format!("leader stats: a {what} size can be at most 1000"));
        }
        if let (Some(a), Some(b)) = (min, max) {
            if b < a {
                return Err(format!(
                    "leader stats: the {what}'s largest size is below its smallest"
                ));
            }
        }
    }
    if s.secondary_card_type_ids.len() > 50 {
        return Err("leader stats: too many secondary deck card types".into());
    }
    for t in &s.secondary_card_type_ids {
        validate::uuid(t)
            .map_err(|_| "leader stats name a card type that is not valid".to_string())?;
    }
    Ok(())
}

fn deck_rule(d: &DeckRule) -> Result<(), String> {
    if d.name.trim().is_empty() || d.name.chars().count() > MAX_NAME {
        return Err(format!(
            "each leader deck rule needs a name of 1 to {MAX_NAME} characters"
        ));
    }
    if d.min.is_none() && d.max.is_none() {
        return Err(format!(
            "leader deck rule \"{}\" needs a minimum or a maximum",
            d.name
        ));
    }
    if let (Some(a), Some(b)) = (d.min, d.max) {
        if b < a {
            return Err(format!(
                "leader deck rule \"{}\": the maximum is below the minimum",
                d.name
            ));
        }
    }
    let f = &d.filter;
    for id in [&f.card_type_id, &f.element_id, &f.keyword_id, &f.rarity_id]
        .into_iter()
        .flatten()
    {
        if id.is_empty() {
            return Err(format!(
                "leader deck rule \"{}\": choose what it counts",
                d.name
            ));
        }
        validate::uuid(id).map_err(|_| format!("leader deck rule \"{}\" is not valid", d.name))?;
    }
    if let Some(t) = &f.tag {
        if t.trim().is_empty() || t.chars().count() > 40 {
            return Err(format!(
                "leader deck rule \"{}\": a tag needs 1 to 40 characters",
                d.name
            ));
        }
    }
    Ok(())
}

/// A card's leader stats, when it has any (unchecked read for engine and
/// deck use; saving already checked them).
pub fn of_values(values: &serde_json::Map<String, Value>) -> Option<LeaderStats> {
    values
        .get(CARD_LEADER_KEY)
        .and_then(|v| serde_json::from_value::<LeaderStats>(v.clone()).ok())
        .filter(|s| !s.is_empty())
}
