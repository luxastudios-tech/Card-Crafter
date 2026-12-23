//! A player's record in a published game: matches won and lost, by deck and
//! by opponent, streaks, and the cards they play most. Worked out from
//! finished matches, for the player in seat 1 (index 0); it never changes a
//! match. Homebrew Player keeps it by card key, so it survives updates.

use crate::engine::Game;
use crate::engine::{Event, Status};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Matches listed one by one; the totals count every match.
pub const MAX_RECENT: usize = 50;
/// Match keys remembered so a match counts once.
const MAX_COUNTED: usize = 200;
/// Decks and opponents kept apart; the least played make room.
const MAX_GROUPS: usize = 300;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Won,
    #[default]
    Lost,
    Drawn,
}

/// What a finished match says about the player in seat 1.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MatchFacts {
    /// The match's seed: a match counts once.
    pub key: String,
    pub outcome: Outcome,
    pub turns: u32,
    pub went_first: bool,
    /// The other side: a creator-made opponent's id and name, or who sat there.
    pub opponent_id: Option<String>,
    pub opponent: String,
    /// The other side was played by the computer.
    pub computer: bool,
    /// The player's deck: card id -> copies (without the leader).
    pub deck: BTreeMap<String, u32>,
    pub leader: Option<String>,
    /// Card id -> times the player played it.
    pub played: BTreeMap<String, u32>,
    /// Damage the player's cards dealt to other players.
    pub damage: u64,
}

/// Read a finished match; `None` while it is still being played.
pub fn facts(game: &Game) -> Option<MatchFacts> {
    let s = game.state();
    let Status::Finished { winners, .. } = &s.status else {
        return None;
    };
    let setup = &game.record().setup;
    let mut f = MatchFacts {
        key: setup.seed.to_string(),
        // Everyone winning at once, or nobody, is a draw.
        outcome: if winners.is_empty() || winners.len() == s.players.len() {
            Outcome::Drawn
        } else if winners.contains(&0) {
            Outcome::Won
        } else {
            Outcome::Lost
        },
        turns: s.turn,
        leader: setup.leaders.first().cloned().flatten(),
        ..Default::default()
    };
    for id in setup.decks.first().into_iter().flatten() {
        *f.deck.entry(id.clone()).or_default() += 1;
    }
    // In a team game the next seat may be a teammate's.
    let other = (1..s.players.len()).find(|p| !game.def().allied(0, *p));
    if let Some(seat) = other.and_then(|p| setup.seats.get(p)) {
        f.computer = seat.ai.is_some() || seat.opponent.is_some();
        f.opponent_id = seat.opponent.as_ref().map(|o| o.id.clone());
        f.opponent = match &seat.opponent {
            Some(o) => o.name.clone(),
            None if f.computer => "The computer".into(),
            None => seat.name.trim().to_string(),
        };
    }
    for e in &s.log {
        match &e.event {
            Event::MatchStarted { first_player } => f.went_first = *first_player == 0,
            Event::CardPlayed {
                card_id: Some(id),
                player: 0,
                ..
            } => *f.played.entry(id.clone()).or_default() += 1,
            Event::Damaged {
                source: Some(src),
                player: Some(p),
                amount,
                ..
            } if !game.def().allied(0, *p)
                && *amount > 0
                && s.instances.get(src).is_some_and(|i| i.owner == 0) =>
            {
                f.damage = f.damage.saturating_add(*amount as u64)
            }
            _ => {}
        }
    }
    Some(f)
}

/// Played, won, lost and drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tally {
    pub won: u32,
    pub lost: u32,
    pub drawn: u32,
}

impl Tally {
    pub fn played(&self) -> u32 {
        self.won
            .saturating_add(self.lost)
            .saturating_add(self.drawn)
    }

    fn add(&mut self, o: Outcome) {
        let n = match o {
            Outcome::Won => &mut self.won,
            Outcome::Lost => &mut self.lost,
            Outcome::Drawn => &mut self.drawn,
        };
        *n = n.saturating_add(1);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Group {
    pub name: String,
    #[serde(flatten)]
    pub tally: Tally,
}

/// How a card did for the player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardUse {
    /// Times played.
    pub played: u32,
    /// Matches it was played in, and how many of those were won.
    pub matches: u32,
    pub won: u32,
}

/// One finished match in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecentMatch {
    pub at: String,
    pub outcome: Outcome,
    pub deck: String,
    pub opponent: String,
    pub turns: u32,
}

/// The player's record as kept on disk. `cards` is by card key there, and
/// by card id in what a screen gets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerStats {
    pub total: Tally,
    /// Matches as the first player, and as the second.
    pub first: Tally,
    pub second: Tally,
    /// Wins in a row now, and the most ever.
    pub streak: u32,
    pub best_streak: u32,
    pub turns: u64,
    pub damage: u64,
    /// By deck and by opponent, under a key that stays the same.
    pub decks: BTreeMap<String, Group>,
    pub opponents: BTreeMap<String, Group>,
    pub cards: BTreeMap<String, CardUse>,
    /// The newest first.
    pub recent: Vec<RecentMatch>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub counted: Vec<String>,
}

fn group(map: &mut BTreeMap<String, Group>, key: &str, name: &str, o: Outcome) {
    if !map.contains_key(key) && map.len() >= MAX_GROUPS {
        if let Some(least) = map
            .iter()
            .min_by_key(|(_, g)| g.tally.played())
            .map(|(k, _)| k.clone())
        {
            map.remove(&least);
        }
    }
    let g = map.entry(key.to_string()).or_default();
    g.name = name.to_string();
    g.tally.add(o);
}

impl PlayerStats {
    pub fn has_counted(&self, key: &str) -> bool {
        self.counted.iter().any(|k| k == key)
    }

    /// Count a finished match. `deck` is its key and name; `card_key` turns
    /// card ids into the keys the record is kept by. False: it was already
    /// counted.
    pub fn count(
        &mut self,
        f: &MatchFacts,
        deck: (&str, &str),
        at: &str,
        card_key: &dyn Fn(&str) -> Option<String>,
    ) -> bool {
        if self.counted.contains(&f.key) {
            return false;
        }
        self.counted.push(f.key.clone());
        if self.counted.len() > MAX_COUNTED {
            self.counted.drain(..self.counted.len() - MAX_COUNTED);
        }
        self.total.add(f.outcome);
        if f.went_first {
            self.first.add(f.outcome);
        } else {
            self.second.add(f.outcome);
        }
        self.streak = if f.outcome == Outcome::Won {
            self.streak.saturating_add(1)
        } else {
            0
        };
        self.best_streak = self.best_streak.max(self.streak);
        self.turns = self.turns.saturating_add(f.turns as u64);
        self.damage = self.damage.saturating_add(f.damage);
        group(&mut self.decks, deck.0, deck.1, f.outcome);
        let opponent = if f.opponent.is_empty() {
            "Another player"
        } else {
            &f.opponent
        };
        // Opponents go by name: installed ids change with every install.
        let key = format!(
            "{}:{opponent}",
            if f.computer { "computer" } else { "player" }
        );
        group(&mut self.opponents, &key, opponent, f.outcome);
        for (id, n) in &f.played {
            if let Some(k) = card_key(id) {
                let c = self.cards.entry(k).or_default();
                c.played = c.played.saturating_add(*n);
                c.matches = c.matches.saturating_add(1);
                if f.outcome == Outcome::Won {
                    c.won = c.won.saturating_add(1);
                }
            }
        }
        self.recent.insert(
            0,
            RecentMatch {
                at: at.to_string(),
                outcome: f.outcome,
                deck: deck.1.to_string(),
                opponent: opponent.to_string(),
                turns: f.turns,
            },
        );
        self.recent.truncate(MAX_RECENT);
        true
    }
}
