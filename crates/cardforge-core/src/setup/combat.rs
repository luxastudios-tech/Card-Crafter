//! The combat system: an optional way to fight in which players pick
//! attackers, then blockers, and the engine deals the damage. Games without
//! it build combat from attack abilities.

use super::board::{BoardRules, MAX_REACH};
use super::validate::is_slug;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Whether attacks and blocks are allowed at all, and at what, is set by the
/// combat rules around this (`CombatRules`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CombatSystem {
    /// The phase in which a player can attack (empty: any phase).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub phase: String,
    /// Card types that fight (empty: every card with the attack stat).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_types: Vec<String>,
    /// The number a card deals as damage.
    pub attack: String,
    /// The number it deals when it blocks or fights back (empty: the same).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub defense: String,
    /// The number damage lowers.
    pub health: String,
    /// What an attacked player loses.
    pub resource: String,
    /// Attacking taps the card.
    pub taps: bool,
    /// Cards can attack on the turn they arrive.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub at_once: bool,
    /// An attacked card that isn't defended by a blocker deals damage back.
    pub fight_back: bool,
    /// Most cards that can block one attacker (0: any number).
    #[serde(skip_serializing_if = "is_zero")]
    pub max_blockers: u32,
    /// Damage past what destroys the card also hits its controller.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub excess: bool,
    /// Only one attack in a turn (with any number of cards).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// How far an attack goes, in a game with a board.
    #[serde(skip_serializing_if = "Reach::is_anywhere")]
    pub reach: Reach,
}

impl Default for CombatSystem {
    fn default() -> Self {
        CombatSystem {
            phase: String::new(),
            card_types: vec![],
            attack: String::new(),
            defense: String::new(),
            health: String::new(),
            resource: String::new(),
            taps: true,
            at_once: false,
            fight_back: true,
            max_blockers: 0,
            excess: false,
            once: false,
            reach: Reach::Anywhere,
        }
    }
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What an attacker can reach on the board.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Reach {
    #[default]
    Anywhere,
    /// Cards in the same lane or column; blockers must be in it too. With
    /// blocking off, a player can only be attacked past an empty lane.
    Lane,
    /// Cards at most this many spaces away, and a player whose edge of the
    /// board is.
    Within { spaces: u32 },
}

impl Reach {
    pub fn is_anywhere(&self) -> bool {
        *self == Reach::Anywhere
    }
}

/// Something that sets a card apart in the combat system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CombatTrait {
    /// Deals its damage before cards without it.
    FirstStrike,
    /// Deals damage both first and with the others.
    DoubleStrike,
    /// Can attack on the turn it arrives.
    AttacksAtOnce,
    /// Attacking does not tap it.
    StaysUntapped,
}

impl CombatTrait {
    pub fn parse(s: &str) -> Option<CombatTrait> {
        Some(match s {
            "firstStrike" => CombatTrait::FirstStrike,
            "doubleStrike" => CombatTrait::DoubleStrike,
            "attacksAtOnce" => CombatTrait::AttacksAtOnce,
            "staysUntapped" => CombatTrait::StaysUntapped,
            _ => return None,
        })
    }
}

/// Check the combat system. References to phases, card types, fields and the
/// resource are checked with all others (`setup::refs`).
pub fn validate(system: Option<&CombatSystem>, board: Option<&BoardRules>) -> Result<(), String> {
    let Some(c) = system else {
        return Ok(());
    };
    for (key, what) in [(&c.attack, "attack"), (&c.health, "health")] {
        if !is_slug(key) {
            return Err(format!("the combat system needs a card number for {what}"));
        }
    }
    if !c.defense.is_empty() && !is_slug(&c.defense) {
        return Err("the combat system's damage when blocking is not a card number".into());
    }
    if c.resource.is_empty() {
        return Err("the combat system needs the resource an attacked player loses".into());
    }
    if c.max_blockers > 20 {
        return Err("at most 20 cards can block one attacker".into());
    }
    let mut seen = HashSet::new();
    if c.card_types.len() > 100 || !c.card_types.iter().all(|t| seen.insert(t)) {
        return Err("the combat system lists a card type twice".into());
    }
    match c.reach {
        Reach::Anywhere => {}
        _ if board.is_none() => {
            return Err("attacks can only follow lanes or spaces in a game with a board".into())
        }
        Reach::Within { spaces } if !(1..=MAX_REACH).contains(&spaces) => {
            return Err(format!("attacks can reach 1 to {MAX_REACH} spaces"))
        }
        _ => {}
    }
    Ok(())
}
