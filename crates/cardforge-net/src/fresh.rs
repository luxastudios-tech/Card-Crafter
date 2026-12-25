//! When a command chosen on an earlier view still counts. The host uses
//! this to turn down late clicks, and players afterwards to check that it
//! did.

use cardforge_core::engine::{Command, Game};

/// For each player, the first view whose board is still the one they act on.
pub(crate) struct Fresh {
    from: Vec<usize>,
    /// Who was picking in secret before the command being applied.
    picking: Vec<bool>,
}

impl Fresh {
    pub fn new(players: usize) -> Fresh {
        Fresh {
            from: vec![0; players],
            picking: vec![false; players],
        }
    }

    /// Whether `player` may use a command chosen on view `version`. Giving
    /// up means the same on every board.
    pub fn allows(&self, player: usize, version: usize, command: &Command) -> bool {
        version >= self.from[player] || *command == Command::Concede
    }

    /// Call before a command is applied to `game`...
    pub fn before(&mut self, game: &Game) {
        for (p, picking) in self.picking.iter_mut().enumerate() {
            *picking = game.picks_secretly(p);
        }
    }

    /// ...and after `player`'s was. While players pick cards in secret at
    /// the same time, another player's pick changes nothing for this one.
    pub fn after(&mut self, game: &Game, player: usize) {
        for (p, from) in self.from.iter_mut().enumerate() {
            if p == player || !self.picking[p] || !game.picks_secretly(p) {
                *from = game.record().commands.len();
            }
        }
    }
}
