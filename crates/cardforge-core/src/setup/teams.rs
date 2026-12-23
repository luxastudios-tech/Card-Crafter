//! Team play: which seats play together, whose turns they are, and what a
//! team shares. Without teams every player plays for themselves.

use super::model::Owner;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Most players in a game with teams (the table has seats for that many).
pub const MAX_TEAM_PLAYERS: usize = 4;
const MAX_NAME: usize = 40;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TeamRules {
    /// The team of each player, in seat order: 0 for the first team.
    pub seats: Vec<u32>,
    /// Names of the teams (empty: "Team 1", "Team 2"…).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    pub turns: TeamTurns,
    /// Resources the whole team has one amount of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<String>,
    /// Players see their teammates' hands and face-down cards.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub see_hands: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TeamTurns {
    /// Every player has turns of their own; the teams take turns giving one
    /// of theirs the next turn.
    #[default]
    Alternate,
    /// A whole team has its turn together.
    Together,
}

impl TeamRules {
    pub fn allied(&self, a: usize, b: usize) -> bool {
        a == b || matches!((self.seats.get(a), self.seats.get(b)), (Some(x), Some(y)) if x == y)
    }

    pub fn name(&self, team: u32) -> String {
        match self.names.get(team as usize).map(|n| n.trim()) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => format!("Team {}", team + 1),
        }
    }

    /// The teams that have players, in order.
    pub fn teams(&self) -> BTreeSet<u32> {
        self.seats.iter().copied().collect()
    }
}

/// Whether `p` is who `owner` names, seen from `me`. Everyone else is an
/// opponent in a game without teams.
pub fn is_who(teams: Option<&TeamRules>, owner: Owner, me: usize, p: usize) -> bool {
    let allied = p == me || teams.is_some_and(|t| t.allied(me, p));
    match owner {
        Owner::Any => true,
        Owner::Mine => p == me,
        Owner::Opponent => !allied,
        Owner::Ally => allied && p != me,
        Owner::Team => allied,
    }
}

pub fn validate(teams: Option<&TeamRules>, players: u32) -> Result<(), String> {
    let Some(t) = teams else {
        return Ok(());
    };
    if t.seats.len() != players as usize {
        return Err(format!(
            "every player needs a team: the game has {players} players and {} of them have one",
            t.seats.len()
        ));
    }
    if t.seats.len() > MAX_TEAM_PLAYERS {
        return Err(format!(
            "a game with teams can have up to {MAX_TEAM_PLAYERS} players"
        ));
    }
    if t.teams().len() < 2 {
        return Err("a game with teams needs at least two of them".into());
    }
    if t.seats.iter().any(|x| *x as usize >= MAX_TEAM_PLAYERS) {
        return Err(format!("there can be up to {MAX_TEAM_PLAYERS} teams"));
    }
    if t.names.len() > MAX_TEAM_PLAYERS || t.names.iter().any(|n| n.chars().count() > MAX_NAME) {
        return Err(format!(
            "a team's name can have up to {MAX_NAME} characters"
        ));
    }
    let mut seen = BTreeSet::new();
    for r in &t.shared {
        if r.is_empty() || r.len() > 100 {
            return Err("a team shares no resource by an empty name".into());
        }
        if !seen.insert(r) {
            return Err("a resource is listed twice in what a team shares".into());
        }
    }
    Ok(())
}
