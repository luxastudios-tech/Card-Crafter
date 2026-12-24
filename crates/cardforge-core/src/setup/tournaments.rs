//! Tournaments a published game offers against computer rivals. Definitions
//! only, part of `rules.progression`; `crate::tournament` runs them.

use super::goals::{check_price, check_rewards, Price, Reward};
use super::hub::{check_backing, Backing};
use super::model::{GameRules, SetupKind};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_TOURNAMENTS: usize = 50;
pub const MIN_PLAYERS: u32 = 3;
pub const MAX_PLAYERS: u32 = 16;
/// A draft table seats at most this many.
pub const MAX_DRAFTERS: u32 = 8;
const MAX_PRIZES: usize = 16;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TournamentFormat {
    /// Lose a round and you are out.
    #[default]
    Bracket,
    /// Everyone plays everyone.
    RoundRobin,
}

/// Where the decks come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TournamentDecks {
    /// A deck the player has; rivals bring the game's premade decks.
    #[default]
    Own,
    /// Built from packs opened for the tournament.
    Sealed,
    /// Drafted at the tournament's table.
    Draft,
}

/// What a place gives. A player gets the prize of the lowest place that
/// covers theirs: with prizes for 1, 2 and 4, third place gets the last.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Prize {
    /// This place or better.
    pub place: u32,
    pub rewards: Vec<Reward>,
}

impl Default for Prize {
    fn default() -> Self {
        Self {
            place: 1,
            rewards: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TournamentRules {
    /// Stable, so a running tournament survives a rename.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    pub format: TournamentFormat,
    /// Everyone at the tournament, the player included.
    pub players: u32,
    pub decks: TournamentDecks,
    /// 1, 3 or 5 games a match.
    pub best_of: u32,
    /// Rivals that are not one of the creator's opponents play at the easy
    /// level.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub easy: bool,
    /// The creator's computer opponents that take part; the rest of the
    /// seats go to unnamed rivals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub opponents: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<Price>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prizes: Vec<Prize>,
    /// What the table looks like in its matches; empty: the game's own table.
    #[serde(skip_serializing_if = "Backing::is_default")]
    pub table_background: Backing,
}

impl Default for TournamentRules {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            image_asset_id: None,
            table_background: Backing::default(),
            format: TournamentFormat::Bracket,
            players: 8,
            decks: TournamentDecks::Own,
            best_of: 1,
            easy: false,
            opponents: vec![],
            entry: None,
            prizes: vec![],
        }
    }
}

impl TournamentRules {
    pub fn setup_ids(&self) -> impl Iterator<Item = (SetupKind, &str)> {
        self.opponents
            .iter()
            .map(|o| (SetupKind::AiOpponent, o.as_str()))
    }

    /// The prize for a place, if it has one.
    pub fn prize(&self, place: u32) -> Option<&Prize> {
        self.prizes
            .iter()
            .filter(|p| p.place >= place)
            .min_by_key(|p| p.place)
    }
}

/// Structural checks; errors are plain sentences.
pub fn check(rules: &GameRules, list: &[TournamentRules]) -> Result<(), String> {
    if list.len() > MAX_TOURNAMENTS {
        return Err(format!(
            "a game can have at most {MAX_TOURNAMENTS} tournaments"
        ));
    }
    let mut ids = HashSet::new();
    for t in list {
        if t.id.trim().is_empty() || t.id.len() > 64 || !ids.insert(t.id.as_str()) {
            return Err("each tournament needs its own id of 1 to 64 characters".into());
        }
        let n = t.name.trim().chars().count();
        if !(1..=60).contains(&n) {
            return Err("each tournament needs a name of 1 to 60 characters".into());
        }
        let what = format!("tournament \"{}\"", t.name.trim());
        check_backing(&t.table_background, &what)?;
        if t.description.chars().count() > 300 {
            return Err(format!("{what}: the description is at most 300 characters"));
        }
        let most = if t.decks == TournamentDecks::Draft {
            MAX_DRAFTERS
        } else {
            MAX_PLAYERS
        };
        if !(MIN_PLAYERS..=most).contains(&t.players) {
            return Err(format!("{what}: it has {MIN_PLAYERS} to {most} players"));
        }
        if ![1, 3, 5].contains(&t.best_of) {
            return Err(format!("{what}: a match is the best of 1, 3 or 5 games"));
        }
        let limited = &rules.packs.limited;
        let packs = match t.decks {
            TournamentDecks::Own => true,
            TournamentDecks::Sealed => !limited.sealed.packs.is_empty(),
            TournamentDecks::Draft => !limited.draft.rounds.is_empty(),
        };
        if !packs {
            return Err(format!(
                "{what}: choose its packs under Card packs, Sealed and draft"
            ));
        }
        if let Some(p) = &t.entry {
            check_price(rules, p, &what)?;
        }
        if t.prizes.len() > MAX_PRIZES {
            return Err(format!("{what}: at most {MAX_PRIZES} prizes"));
        }
        let mut places = HashSet::new();
        for p in &t.prizes {
            if !(1..=t.players).contains(&p.place) || !places.insert(p.place) {
                return Err(format!(
                    "{what}: each prize needs its own place, 1 to {}",
                    t.players
                ));
            }
            check_rewards(rules, &p.rewards, &what)?;
            super::goals::check_outside_campaigns(rules, &p.rewards, &what)?;
        }
    }
    Ok(())
}
