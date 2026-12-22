//! Markets: a row of cards for sale that refills from a common deck, for
//! deck-building games. The cards belong to nobody until a player buys one.

use super::model::{Visibility, Zone, ZoneRole};
use super::validate::is_slug;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Most markets in one game.
pub const MAX_MARKETS: usize = 8;
/// Most cards for sale at once in one market.
pub const MAX_ROW: u32 = 20;
/// Most different cards, and most copies of one, in a common deck.
pub const MAX_DIFFERENT: usize = 500;
pub const MAX_COPIES: u32 = 100;
const MAX_PRICE: i64 = 1_000_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct MarketDef {
    /// Stable key; never changes, so renaming keeps saved matches working.
    pub id: String,
    pub name: String,
    /// The shared zone where the cards for sale lie face up.
    pub row: String,
    /// The shared zone that holds the common deck.
    pub deck: String,
    /// How many cards are for sale at once.
    pub size: u32,
    pub refill: Refill,
    /// Refilling at the start of a turn first puts the cards nobody bought
    /// on the bottom of the common deck.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sweep: bool,
    /// The resource cards are bought with.
    pub resource: String,
    pub price: Price,
    /// The buyer's zone a bought card goes to. Empty: their discard pile.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    /// On top of that zone, on the bottom, or somewhere at random.
    #[serde(skip_serializing_if = "Place::is_top")]
    pub place: Place,
    /// Most cards one player buys here in a turn (0: no limit).
    #[serde(skip_serializing_if = "is_zero")]
    pub per_turn: u32,
    /// Phases in which cards can be bought (empty: any).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<String>,
    /// What the common deck is made of.
    pub cards: Vec<MarketCard>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// When empty places in the row are filled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Refill {
    /// As soon as a card leaves the row.
    #[default]
    AtOnce,
    /// When any player's turn starts.
    TurnStarts,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    #[default]
    Top,
    Bottom,
    Random,
}

impl Place {
    pub fn is_top(&self) -> bool {
        *self == Place::Top
    }
}

/// What a card for sale costs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Price {
    /// The cost printed on the card, in the market's resource.
    Cost,
    /// One of the card's numbers. Cards without it cost nothing.
    Field { field: String },
    /// The same for every card.
    Fixed { amount: i64 },
}

impl Default for Price {
    fn default() -> Self {
        Price::Cost
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarketCard {
    pub card_id: String,
    pub count: u32,
}

/// Check the markets of a game. References to zones, resources, phases and
/// fields are checked with all others (`setup::refs`).
pub fn validate(list: &[MarketDef], zones: &[Zone]) -> Result<(), String> {
    if list.len() > MAX_MARKETS {
        return Err(format!("a game can have at most {MAX_MARKETS} markets"));
    }
    let (mut ids, mut used) = (HashSet::new(), HashSet::new());
    for m in list {
        let what = format!("market \"{}\"", m.name);
        if !is_slug(&m.id) {
            return Err(format!(
                "{what}: the key \"{}\" must start with a letter and use a-z, 0-9 and _",
                m.id
            ));
        }
        let name = m.name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(format!("{what}: a name needs 1 to 40 characters"));
        }
        if !ids.insert(&m.id) {
            return Err(format!("two markets use the key \"{}\"", m.id));
        }
        for (z, part) in [(&m.row, "the cards for sale"), (&m.deck, "the common deck")] {
            let Some(zone) = zones.iter().find(|x| x.id == *z) else {
                return Err(format!("{what} needs a zone for {part}"));
            };
            if !zone.shared
                || matches!(
                    zone.role,
                    ZoneRole::Play | ZoneRole::Hand | ZoneRole::Deck | ZoneRole::Discard
                )
            {
                return Err(format!(
                    "{what}: {part} need a zone that all players share and whose role is Other; {} is not one",
                    zone.name
                ));
            }
            if *z == m.row && zone.visibility != Visibility::Public {
                return Err(format!(
                    "{what}: everyone has to see the cards for sale, so {} must be open to all",
                    zone.name
                ));
            }
            if !used.insert(z) {
                return Err(format!("{what}: {} is already used by a market", zone.name));
            }
        }
        if !m.to.is_empty() && zones.iter().any(|z| z.id == m.to && z.shared) {
            return Err(format!(
                "{what}: bought cards have to go to a zone each player has their own of"
            ));
        }
        if !(1..=MAX_ROW).contains(&m.size) {
            return Err(format!(
                "{what}: the number of cards for sale must be from 1 to {MAX_ROW}"
            ));
        }
        if m.sweep && m.refill == Refill::AtOnce {
            return Err(format!(
                "{what}: only a row that refills when a turn starts can be cleared first"
            ));
        }
        if m.resource.is_empty() {
            return Err(format!("{what} needs a resource to pay with"));
        }
        if let Price::Fixed { amount } = m.price {
            if !(0..=MAX_PRICE).contains(&amount) {
                return Err(format!("{what}: the price is out of range"));
            }
        }
        if m.cards.len() > MAX_DIFFERENT {
            return Err(format!(
                "{what} can have at most {MAX_DIFFERENT} different cards"
            ));
        }
        let mut seen = HashSet::new();
        for c in &m.cards {
            if !seen.insert(&c.card_id) {
                return Err(format!("{what} lists a card twice"));
            }
            if !(1..=MAX_COPIES).contains(&c.count) {
                return Err(format!(
                    "{what}: a card needs 1 to {MAX_COPIES} copies in the common deck"
                ));
            }
        }
    }
    Ok(())
}
