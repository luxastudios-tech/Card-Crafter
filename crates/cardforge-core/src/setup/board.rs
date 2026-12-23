//! The board: an optional layout of spaces for one Play zone. Lanes are
//! columns both sides share, each player having their own spaces in every
//! lane; a grid is one board that all players share.

use super::model::{Zone, ZoneRole};
use super::validate::is_slug;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const LANES: std::ops::RangeInclusive<u32> = 2..=7;
/// Spaces each player has in one lane.
pub const LANE_SPACES: std::ops::RangeInclusive<u32> = 1..=4;
pub const GRID: std::ops::RangeInclusive<u32> = 2..=8;
/// Most spaces a move, a filter or an attack can reach over.
pub const MAX_REACH: u32 = 16;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct BoardRules {
    pub layout: BoardLayout,
    /// The Play zone whose cards stand on the spaces.
    pub zone: String,
    /// Lanes, or the columns of a grid.
    pub columns: u32,
    /// Spaces each player has in a lane, or the rows of a grid.
    pub rows: u32,
    /// Names of the lanes (empty: "Lane 1", "Lane 2"…).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// Card types that stand on spaces (empty: every card in the zone).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_types: Vec<String>,
    /// Where a card can be put when it is played.
    #[serde(skip_serializing_if = "Placement::is_anywhere")]
    pub placement: Placement,
    /// Spaces that touch at a corner count as next to each other.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub diagonals: bool,
}

impl Default for BoardRules {
    fn default() -> Self {
        BoardRules {
            layout: BoardLayout::Lanes,
            zone: String::new(),
            columns: 3,
            rows: 1,
            names: vec![],
            card_types: vec![],
            placement: Placement::Anywhere,
            diagonals: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoardLayout {
    #[default]
    Lanes,
    Grid,
}

/// Where a played card can go. In lanes, always to the player's own spaces.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Placement {
    /// Any free space (in lanes: of the player's own).
    #[default]
    Anywhere,
    /// Grid: the rows nearest the player's own edge.
    OwnRows { rows: u32 },
    /// Next to a card the player controls. Without one on the board, the
    /// row at the player's own edge.
    NextToOwn,
}

impl Placement {
    pub fn is_anywhere(&self) -> bool {
        *self == Placement::Anywhere
    }
}

/// A test of where a card stands compared with another card.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NearTest {
    pub how: Near,
    /// The card it is compared with: "this", "trigger", "each" or a target.
    #[serde(default = "this_ref", skip_serializing_if = "is_this")]
    pub of: String,
    /// For `within`: at most this many spaces away.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub spaces: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Near {
    /// The same lane, or the same column of a grid.
    SameLane,
    /// The same row (in lanes: on the same side).
    SameRow,
    /// Lanes: the first card across in the same lane. Grid: the space
    /// straight ahead of the card, toward the other side.
    Opposite,
    /// A space that touches it (in lanes: on the same side).
    NextTo,
    /// At most `spaces` away.
    Within,
}

fn this_ref() -> String {
    super::ability::REF_THIS.into()
}

fn is_this(s: &String) -> bool {
    s == super::ability::REF_THIS
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

impl BoardRules {
    pub fn is_lanes(&self) -> bool {
        self.layout == BoardLayout::Lanes
    }

    /// "Lane 2", or the lane's own name.
    pub fn lane_name(&self, column: u32) -> String {
        self.names
            .get(column as usize)
            .map(|n| n.trim())
            .filter(|n| !n.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("Lane {}", column + 1))
    }
}

/// Check the board. References to card types are checked with all others
/// (`setup::refs`).
pub fn validate(board: Option<&BoardRules>, zones: &[Zone]) -> Result<(), String> {
    let Some(b) = board else {
        return Ok(());
    };
    match zones.iter().find(|z| z.id == b.zone) {
        None => return Err("the board needs a zone whose cards stand on it".into()),
        Some(z) if z.role != ZoneRole::Play => {
            return Err(format!(
                "the board needs a zone with the Play role; {} is not one",
                z.name
            ))
        }
        Some(z) if b.is_lanes() && z.shared => {
            return Err(format!(
                "lanes need a zone each player has their own of; {} is shared",
                z.name
            ))
        }
        _ => {}
    }
    let (columns, rows, across, down) = if b.is_lanes() {
        (LANES, LANE_SPACES, "lanes", "spaces per player in a lane")
    } else {
        (GRID, GRID, "columns", "rows")
    };
    for (n, range, what) in [(b.columns, columns, across), (b.rows, rows, down)] {
        if !range.contains(&n) {
            return Err(format!(
                "the board can have {} to {} {what}",
                range.start(),
                range.end()
            ));
        }
    }
    if b.names.len() > b.columns as usize {
        return Err("the board names more lanes than it has".into());
    }
    if b.names.iter().any(|n| n.chars().count() > 30) {
        return Err("a lane's name can be at most 30 characters".into());
    }
    let mut seen = HashSet::new();
    if b.card_types.len() > 100 || !b.card_types.iter().all(|t| seen.insert(t)) {
        return Err("the board lists a card type twice".into());
    }
    if let Placement::OwnRows { rows } = b.placement {
        if b.is_lanes() || rows == 0 || rows > b.rows.max(b.columns) {
            return Err("the board's rows for new cards don't fit it".into());
        }
    }
    Ok(())
}

pub(crate) fn validate_near(n: &NearTest) -> Result<(), String> {
    if !is_slug(&n.of) && !super::ability::RESERVED_REFS.contains(&n.of.as_str()) {
        return Err(format!("\"{}\" does not name a card", n.of));
    }
    if n.how == Near::Within && !(1..=MAX_REACH).contains(&n.spaces) {
        return Err(format!("a distance must be 1 to {MAX_REACH} spaces"));
    }
    Ok(())
}
