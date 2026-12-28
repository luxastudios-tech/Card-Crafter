//! What the app sends about the open game: names and ids, nothing else.

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardType {
    pub id: String,
    pub name: String,
    /// Cards of this type have the stat that damage lowers, so they stay in play.
    #[serde(default)]
    pub fights: bool,
    /// Played cards of this type do what they say and are gone (spells).
    #[serde(default)]
    pub leaves: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub card_types: Vec<CardType>,
    pub elements: Vec<Named>,
    pub resources: Vec<Named>,
    pub keywords: Vec<Named>,
    /// Number fields: the field key and its label.
    pub stats: Vec<Named>,
    /// The number field damage lowers.
    pub health: Option<String>,
    /// The resource damage to a player lowers.
    pub life: Option<String>,
    /// Zone keys by what they are for.
    pub hand: Option<String>,
    pub discard: Option<String>,
    pub play: Option<String>,
    pub deck: Option<String>,
    /// What the game calls its discard pile.
    pub discard_name: Option<String>,
    /// What the game calls its play zone.
    pub play_name: Option<String>,
    /// Cards whose name the text mentions, for creating copies of them.
    pub cards: Vec<Named>,
}

impl Game {
    /// The type cards are when they do not stay in play, for examples.
    pub fn spell(&self) -> &str {
        let list = &self.card_types;
        list.iter()
            .find(|t| t.leaves)
            .or(list.iter().find(|t| !t.fights))
            .map_or("Spell", |t| &t.name)
    }

    /// The card type abilities are mostly about.
    pub fn fighter(&self) -> &str {
        self.card_types
            .iter()
            .find(|t| t.fights)
            .or(self.card_types.first())
            .map_or("card", |t| &t.name)
    }
}

pub fn find<'a>(list: &'a [Named], name: &str) -> Option<&'a Named> {
    list.iter().find(|x| x.name.eq_ignore_ascii_case(name))
}
