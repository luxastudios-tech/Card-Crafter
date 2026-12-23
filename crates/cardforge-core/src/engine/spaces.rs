//! The board during a match: which space each card stands on, where cards
//! may go, distances, and moving.

use super::def::GameDef;
use super::effects::{Exec, Paused};
use super::types::*;
use super::{rng, Runner};
use crate::setup::board::{BoardRules, Near, NearTest, Placement};
use crate::setup::model::*;

/// Spaces between a player's own edge of a grid and a space (0: on it).
/// Players 1 and 2 face each other over the rows, 3 and 4 over the columns.
pub(crate) fn from_edge(b: &BoardRules, player: usize, s: Space) -> u32 {
    if b.is_lanes() {
        return b.rows.saturating_sub(s.row + 1);
    }
    match player % 4 {
        0 => b.rows.saturating_sub(s.row + 1),
        1 => s.row,
        2 => s.column,
        _ => b.columns.saturating_sub(s.column + 1),
    }
}

/// How many spaces apart two spaces are. Spaces across a lane from each
/// other are counted over the front.
pub(crate) fn distance(b: &BoardRules, x: Space, y: Space) -> u32 {
    let across = x.column.abs_diff(y.column);
    let down = if x.side == y.side {
        x.row.abs_diff(y.row)
    } else {
        x.row + y.row + 1
    };
    if b.diagonals {
        across.max(down)
    } else {
        across + down
    }
}

/// The space straight ahead of a card on a grid.
fn ahead(b: &BoardRules, player: usize, s: Space) -> Option<Space> {
    let (column, row) = match player % 4 {
        0 => (Some(s.column), s.row.checked_sub(1)),
        1 => (Some(s.column), Some(s.row + 1)),
        2 => (Some(s.column + 1), Some(s.row)),
        _ => (s.column.checked_sub(1), Some(s.row)),
    };
    let to = Space {
        column: column?,
        row: row?,
        side: None,
    };
    (to.column < b.columns && to.row < b.rows).then_some(to)
}

/// The cards standing on the board.
fn standing(s: &MatchState) -> impl Iterator<Item = (&CardInstance, Space)> {
    s.instances.values().filter_map(|i| i.place.map(|p| (i, p)))
}

/// Whether `card` passes a test of where it stands compared with `of`.
pub(crate) fn near(
    def: &GameDef,
    s: &MatchState,
    test: &NearTest,
    of: &CardInstance,
    card: &CardInstance,
) -> bool {
    let (Some(b), Some(x), Some(y)) = (&def.rules.board, of.place, card.place) else {
        return false;
    };
    if of.id == card.id {
        return false;
    }
    match test.how {
        Near::SameLane => x.column == y.column,
        Near::SameRow => x.row == y.row && x.side == y.side,
        Near::NextTo => x.side == y.side && distance(b, x, y) == 1,
        Near::Within => distance(b, x, y) <= test.spaces,
        Near::Opposite if b.is_lanes() => {
            x.column == y.column
                && x.side != y.side
                && !standing(s)
                    .any(|(_, p)| p.column == y.column && p.side == y.side && p.row < y.row)
        }
        Near::Opposite => ahead(b, of.controller, x) == Some(y),
    }
}

/// A space in words: "Lane 2", "Lane 2, space 1", "column 3, row 2".
pub(crate) fn space_words(def: &GameDef, s: Space) -> String {
    let Some(b) = &def.rules.board else {
        return String::new();
    };
    if !b.is_lanes() {
        format!("column {}, row {}", s.column + 1, s.row + 1)
    } else if b.rows == 1 {
        b.lane_name(s.column)
    } else {
        format!("{}, space {}", b.lane_name(s.column), s.row + 1)
    }
}

/// Every space cards of a zone can stand on, those to fill first in front.
fn spaces(b: &BoardRules, zone_owner: Option<usize>, player: usize) -> Vec<Space> {
    let mut out: Vec<Space> = (0..b.rows)
        .flat_map(|row| {
            (0..b.columns).map(move |column| Space {
                column,
                row,
                side: if b.is_lanes() { zone_owner } else { None },
            })
        })
        .collect();
    if !b.is_lanes() {
        // From the player's own edge, the middle first.
        out.sort_by_key(|s| {
            let along = if player % 4 < 2 {
                (s.column, b.columns)
            } else {
                (s.row, b.rows)
            };
            (
                from_edge(b, player, *s),
                (2 * along.0 + 1).abs_diff(along.1),
                along.0,
            )
        });
    }
    out
}

/// Whether the board has this space, for cards of a zone of `zone_owner`.
pub(crate) fn is_space(def: &GameDef, zone_owner: Option<usize>, to: Space) -> bool {
    def.rules.board.as_ref().is_some_and(|b| {
        to.column < b.columns
            && to.row < b.rows
            && to.side == if b.is_lanes() { zone_owner } else { None }
    })
}

/// Free spaces in a zone for a card of `player`; `played`: only those where
/// the rules let a card be played.
pub(crate) fn open_spaces(
    def: &GameDef,
    s: &MatchState,
    zone: usize,
    player: usize,
    played: bool,
) -> Vec<Space> {
    let Some(b) = def.rules.board.as_ref() else {
        return vec![];
    };
    let taken: std::collections::HashSet<Space> = standing(s).map(|(_, p)| p).collect();
    let mut out = spaces(b, s.zones[zone].owner, player);
    if played {
        match b.placement {
            Placement::Anywhere => {}
            Placement::OwnRows { rows } => out.retain(|x| from_edge(b, player, *x) < rows),
            Placement::NextToOwn => {
                let own: Vec<Space> = standing(s)
                    .filter(|(i, _)| i.controller == player)
                    .map(|(_, p)| p)
                    .collect();
                if own.is_empty() {
                    out.retain(|x| b.is_lanes() || from_edge(b, player, *x) == 0);
                } else {
                    out.retain(|x| {
                        own.iter()
                            .any(|o| o.side == x.side && distance(b, *o, *x) == 1)
                    });
                }
            }
        }
    }
    out.retain(|x| !taken.contains(x));
    out
}

/// Whether cards of this type stand on spaces when they are in this zone.
pub(crate) fn stands(def: &GameDef, zone_id: &str, card_id: &str) -> bool {
    def.rules.board.as_ref().is_some_and(|b| {
        b.zone == zone_id
            && (b.card_types.is_empty()
                || def
                    .cards
                    .get(card_id)
                    .is_some_and(|c| b.card_types.contains(&c.card_type_id)))
    })
}

impl Runner<'_> {
    /// Give every card that should stand on the board a space, and take it
    /// from those that should not (they left, or were put under a card).
    /// With every space taken, a card waits beside the board and gets the
    /// first space that comes free. True when anything changed.
    pub(crate) fn tidy_board(&mut self) -> bool {
        if self.def.rules.board.is_none() {
            return false;
        }
        let mut waiting = vec![];
        let mut drop = vec![];
        let mut taken = std::collections::HashSet::new();
        for i in self.s.instances.values() {
            let zone = &self.s.zones[i.zone];
            let on = i.attached_to.is_none()
                && !i.left_play
                && stands(self.def, &zone.zone_id, &i.card_id);
            match i.place {
                // The other side of a lane is another player's.
                Some(p)
                    if !on || (p.side.is_some() && p.side != zone.owner) || !taken.insert(p) =>
                {
                    drop.push(i.id);
                    if on {
                        waiting.push(i.id);
                    }
                }
                None if on => waiting.push(i.id),
                _ => {}
            }
        }
        let mut changed = !drop.is_empty();
        for id in drop {
            if let Some(i) = self.s.instances.get_mut(&id) {
                i.place = None;
            }
        }
        for id in waiting {
            let (zone, player) = {
                let i = &self.s.instances[&id];
                (i.zone, i.controller)
            };
            let free = open_spaces(self.def, &self.s, zone, player, true)
                .first()
                .copied()
                .or_else(|| {
                    open_spaces(self.def, &self.s, zone, player, false)
                        .first()
                        .copied()
                });
            if let Some(to) = free {
                self.place(id, to);
                changed = true;
            }
        }
        changed
    }

    /// Put a card on a space.
    pub(crate) fn place(&mut self, id: InstanceId, to: Space) {
        let Some(i) = self.s.instances.get_mut(&id) else {
            return;
        };
        let from = i.place.replace(to);
        if from == Some(to) {
            return;
        }
        let card_id = Some(i.card_id.clone());
        self.emit(Event::CardPlaced {
            instance: Some(id),
            card_id,
            from,
            to,
        });
    }

    /// Spaces a card on the board can move to.
    fn moves(&self, id: InstanceId, spaces: Option<i64>, swap: bool) -> Vec<Space> {
        let (Some(b), Some(i)) = (&self.def.rules.board, self.s.instances.get(&id)) else {
            return vec![];
        };
        let Some(from) = i.place else {
            return vec![];
        };
        let mut out = open_spaces(self.def, &self.s, i.zone, i.controller, false);
        if swap {
            out.extend(
                standing(&self.s)
                    .filter(|(o, p)| {
                        o.controller == i.controller && o.id != id && p.side == from.side
                    })
                    .map(|(_, p)| p),
            );
        }
        out.retain(|s| spaces.is_none_or(|n| i64::from(distance(b, from, *s)) <= n));
        out.sort_by_key(|s| (s.row, s.column));
        out
    }

    /// Whether an ability would do nothing but move cards, and none of them
    /// has anywhere to go.
    pub(crate) fn has_no_move(&self, id: InstanceId, a: &Ability) -> bool {
        !a.steps.is_empty()
            && a.steps.iter().all(|s| match s {
                Step::MoveOnBoard {
                    target,
                    spaces,
                    swap,
                    ..
                } if target == REF_THIS => {
                    let n = spaces.as_ref().and_then(|v| v.as_i64());
                    self.moves(id, n, *swap).is_empty()
                }
                _ => false,
            })
    }

    pub(crate) fn move_on_board(&mut self, step: &Step, ex: &Exec) {
        let Step::MoveOnBoard {
            target,
            spaces,
            chooser,
            swap,
            optional,
        } = step
        else {
            return;
        };
        if !self.resolving || ex.ongoing.is_some() {
            return;
        }
        let most = spaces.as_ref().map(|v| self.number_of(v, ex));
        for t in self.resolve_ref(target, ex) {
            let TargetValue::Card { instance: id } = t else {
                continue;
            };
            let options = self.moves(id, most, *swap);
            let name = self.public_name(id);
            if options.is_empty() {
                self.note(format!("{name} can't move."));
                continue;
            }
            let to = if *chooser == Chooser::Random {
                options[rng::below(&mut self.s.rng, options.len() as u64) as usize]
            } else {
                let key = ex.decision_key(&format!("space:{id}"));
                let mut offered: Vec<Option<Space>> = options.into_iter().map(Some).collect();
                if *optional {
                    offered.push(None);
                }
                match ex.decisions.get(&key) {
                    Some(k) => match offered.get(*k) {
                        Some(Some(s)) => *s,
                        _ => continue,
                    },
                    None => {
                        let player = if *chooser == Chooser::Opponent {
                            self.opponent_of(ex.controller)
                        } else {
                            ex.controller
                        };
                        self.pause = Some(Paused {
                            key,
                            player,
                            prompt: format!("Choose where {name} moves"),
                            labels: offered
                                .iter()
                                .map(|s| match s {
                                    Some(s) => {
                                        let mut w = space_words(self.def, *s);
                                        if standing(&self.s).any(|(_, p)| p == *s) {
                                            w.push_str(" (change places)");
                                        }
                                        w
                                    }
                                    None => "Leave it there".into(),
                                })
                                .collect(),
                            secret: false,
                            spaces: offered,
                        });
                        return;
                    }
                }
            };
            let from = self.s.instances.get(&id).and_then(|i| i.place);
            let other = standing(&self.s)
                .find(|(i, p)| *p == to && i.id != id)
                .map(|(i, _)| i.id);
            self.place(id, to);
            if let (Some(o), Some(f)) = (other, from) {
                self.place(o, f);
            }
        }
    }
}
