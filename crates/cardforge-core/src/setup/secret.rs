//! The secret phase: everyone places cards from their hand face down at the
//! same time, then all of them are shown and played one after another.

use super::model::Phase;
use super::validate::is_slug;
use serde::{Deserialize, Serialize};

/// Most cards one player may be limited to in a secret phase.
const MAX_CARDS: u32 = 20;

/// Set on a phase that is a secret phase.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SecretPhase {
    /// Most cards each player places (0: as many as they can pay for).
    pub cards: u32,
    /// A card number (field key) that decides who goes first, the highest
    /// before the others. Empty: the player whose turn it is starts, and
    /// players take turns showing one card each.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub order: String,
    /// The lowest number goes first instead.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lowest: bool,
}

impl Default for SecretPhase {
    fn default() -> Self {
        SecretPhase {
            cards: 1,
            order: String::new(),
            lowest: false,
        }
    }
}

pub fn validate(phases: &[Phase]) -> Result<(), String> {
    for p in phases {
        let Some(s) = &p.secret else { continue };
        if s.cards > MAX_CARDS {
            return Err(format!(
                "phase \"{}\": players can place at most {MAX_CARDS} cards (or any number)",
                p.name
            ));
        }
        if !s.order.is_empty() && !is_slug(&s.order) {
            return Err(format!(
                "phase \"{}\": \"{}\" is not a card number",
                p.name, s.order
            ));
        }
    }
    Ok(())
}
