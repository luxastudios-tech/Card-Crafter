//! Time limits of a match. The host measures the time outside the rules
//! engine; what happens when it runs out is an ordinary recorded command,
//! so a match can still be played again exactly.

use crate::protocol::TimeLimit;
use cardforge_core::engine::Game;
use std::time::Duration;

/// A player who lets their time run out this often in a row has given up.
pub(crate) const STRIKES: u32 = 3;

pub(crate) struct Clock {
    limit: TimeLimit,
    left: Vec<Duration>,
    /// Whose time runs.
    waits: Vec<bool>,
    /// The turn the active player's time belongs to.
    turn: Option<(u32, usize)>,
    /// How often in a row each player let their time run out.
    missed: Vec<u32>,
}

fn secs(n: u32) -> Duration {
    Duration::from_secs(n.into())
}

impl Clock {
    pub fn new(limit: TimeLimit, players: usize) -> Clock {
        let left = match limit {
            TimeLimit::Turn { response, .. } => secs(response),
            TimeLimit::Match { total } => secs(total),
        };
        Clock {
            limit,
            left: vec![left; players],
            waits: vec![false; players],
            turn: None,
            missed: vec![0; players],
        }
    }

    /// The match moved on: by `player`'s own command, or else because it
    /// began or somebody's time ran out.
    pub fn moved(&mut self, game: &Game, player: Option<usize>) {
        if let Some(p) = player {
            self.missed[p] = 0;
        }
        let s = game.state();
        let new_turn = self.turn != Some((s.turn, s.active_player));
        self.turn = Some((s.turn, s.active_player));
        let to_act = game.to_act();
        for p in 0..self.left.len() {
            let waits = p == to_act || game.picks_secretly(p);
            if let TimeLimit::Turn { turn, response } = self.limit {
                if p == s.active_player {
                    if new_turn {
                        self.left[p] = secs(turn);
                    }
                } else if waits && (!self.waits[p] || player == Some(p)) {
                    self.left[p] = secs(response);
                }
            }
            self.waits[p] = waits;
        }
    }

    /// Let time pass. Who has none left.
    pub fn pass(&mut self, time: Duration) -> Vec<usize> {
        let mut out = vec![];
        for (p, left) in self.left.iter_mut().enumerate() {
            if self.waits[p] {
                *left = left.saturating_sub(time);
                if left.is_zero() {
                    out.push(p);
                }
            }
        }
        out
    }

    /// `player`'s time ran out. Whether that ends the match for them; if
    /// not, they have a little time for whatever comes next.
    pub fn missed(&mut self, player: usize) -> bool {
        self.missed[player] += 1;
        match self.limit {
            TimeLimit::Turn { response, .. } => {
                self.left[player] = secs(response);
                self.missed[player] >= STRIKES
            }
            TimeLimit::Match { .. } => true,
        }
    }

    pub fn left_ms(&self) -> Vec<u64> {
        self.left.iter().map(|d| d.as_millis() as u64).collect()
    }

    pub fn restore(&mut self, left_ms: &[u64]) {
        for (left, ms) in self.left.iter_mut().zip(left_ms) {
            *left = Duration::from_millis(*ms);
        }
    }

    pub fn running(&self) -> Vec<usize> {
        (0..self.waits.len()).filter(|p| self.waits[*p]).collect()
    }
}
