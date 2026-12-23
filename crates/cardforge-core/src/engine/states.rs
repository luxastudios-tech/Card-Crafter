//! Match-wide states in a match: what they are now, how they change, and
//! the abilities they have. A state's abilities have no card: "you" is the
//! player an event is about, or else the player whose turn it is.

use super::effects::Exec;
use super::types::*;
use super::values::HeldAbility;
use super::{rng, GameDef, Runner};
use crate::setup::model::*;
use serde_json::Map;
use std::collections::BTreeMap;

/// The instance id of the stand-in "card" that holds a state's abilities.
/// Real cards count from 1.
const STAND_IN: InstanceId = 0;
/// The same for a boss's abilities, whose "you" is always the boss.
pub(crate) const BOSS_STAND_IN: InstanceId = InstanceId::MAX;

/// Holds the abilities of a match-wide state.
pub(crate) fn is_stand_in(i: &CardInstance) -> bool {
    i.id == STAND_IN
}

/// There is no card behind these abilities.
pub(crate) fn no_card(i: &CardInstance) -> bool {
    i.id == STAND_IN || i.id == BOSS_STAND_IN
}

pub(crate) fn at_start(def: &GameDef) -> BTreeMap<String, i64> {
    def.rules
        .states
        .iter()
        .map(|d| (d.id.clone(), d.fit(d.start)))
        .collect()
}

pub(crate) fn find<'a>(def: &'a GameDef, id: &str) -> Option<&'a MatchStateDef> {
    def.rules.states.iter().find(|d| d.id == id)
}

/// The states of the game with where they are now. A record from before a
/// state existed has none.
pub(crate) fn now<'a>(
    def: &'a GameDef,
    s: &'a MatchState,
) -> impl Iterator<Item = (&'a MatchStateDef, i64)> {
    def.rules
        .states
        .iter()
        .filter_map(|d| Some((d, *s.states.get(&d.id)?)))
}

/// A state's number, or the position of its value counted from 1.
pub(crate) fn number(def: &GameDef, s: &MatchState, id: &str) -> Option<i64> {
    let n = *s.states.get(id)?;
    Some(if find(def, id)?.is_number() { n } else { n + 1 })
}

/// How a value of a state reads: "Rain" or "5".
pub(crate) fn value_name(def: &GameDef, id: &str, n: i64) -> String {
    find(def, id)
        .and_then(|d| d.at(n))
        .map_or_else(|| n.to_string(), |v| v.name.clone())
}

pub(crate) fn name(def: &GameDef, id: &str) -> String {
    find(def, id).map_or_else(|| id.to_string(), |d| d.name.clone())
}

/// Whether a state is what a condition asks for.
pub(crate) fn is(
    def: &GameDef,
    s: &MatchState,
    id: &str,
    value: Option<&str>,
    comparison: Comparison,
    amount: Option<i64>,
) -> bool {
    let (Some(d), Some(n)) = (find(def, id), s.states.get(id)) else {
        return false;
    };
    match (value, amount) {
        (Some(v), _) => d.position(v) == Some(*n),
        (None, Some(a)) => {
            let n = if d.is_number() { *n } else { *n + 1 };
            super::conditions::compare(n, comparison, a)
        }
        (None, None) => false,
    }
}

impl Runner<'_> {
    pub(crate) fn has_states(&self) -> bool {
        !self.s.states.is_empty()
    }

    /// The abilities that states have now, each with its stand-in card.
    pub(crate) fn state_abilities(&self) -> Vec<(CardInstance, HeldAbility)> {
        let mut out = vec![];
        for (d, n) in now(self.def, &self.s) {
            let value = d.at(n);
            let lists = [(d.id.clone(), &d.abilities)]
                .into_iter()
                .chain(value.map(|v| (format!("{}/{}", d.id, v.id), &v.abilities)));
            for (key, list) in lists {
                for a in list {
                    let holder = CardInstance::new(
                        STAND_IN,
                        format!("state:{key}"),
                        self.s.active_player,
                        usize::MAX,
                    );
                    let held = HeldAbility {
                        origin: AbilityOrigin::State {
                            state: d.id.clone(),
                        },
                        ability: a.clone(),
                        params: Map::new(),
                    };
                    out.push((holder, held));
                }
            }
        }
        out
    }

    pub(crate) fn change_state(&mut self, id: &str, to: i64) {
        let Some(d) = find(self.def, id) else {
            return;
        };
        let to = d.fit(to);
        let Some(now) = self.s.states.get_mut(id) else {
            return;
        };
        let from = std::mem::replace(now, to);
        if from != to {
            self.emit(Event::StateChanged {
                state: id.to_string(),
                from,
                to,
            });
        }
    }

    pub(crate) fn state_step(&mut self, id: &str, change: &StateChange, ex: &Exec) {
        let (Some(d), Some(now)) = (find(self.def, id), self.s.states.get(id).copied()) else {
            self.note("An ability changes a match state this game does not have.");
            return;
        };
        let to = match change {
            StateChange::Value { value } => match d.position(value) {
                Some(n) => n,
                None => return,
            },
            StateChange::Next => now.saturating_add(1),
            StateChange::Random if d.is_number() => return,
            StateChange::Random => {
                let n = rng::below(&mut self.s.rng, d.values.len() as u64) as i64;
                self.luck
                    .push(format!("{} became {}", d.name, value_name(self.def, id, n)));
                n
            }
            StateChange::Number { value } => {
                let n = self.number_of(value, ex);
                // Values of a list are counted from 1.
                if d.is_number() {
                    n
                } else {
                    n.clamp(1, d.values.len() as i64) - 1
                }
            }
            StateChange::Add { amount } => now.saturating_add(self.number_of(amount, ex)),
        };
        self.change_state(id, to);
    }

    /// States that move on by themselves, when a turn starts.
    pub(crate) fn advance_states(&mut self, before: usize, team_round: bool) {
        if !self.has_states() || self.s.turn <= 1 {
            return;
        }
        let n = self.s.players.len();
        // How far around the table a player sits from the first one.
        let seat = |p: usize| (p + n - self.s.first_player) % n;
        let alone = self
            .s
            .players
            .iter()
            .filter(|p| p.outcome.is_none())
            .count()
            < 2;
        let round = if self.def.rules.teams.is_some() {
            team_round
        } else {
            alone || seat(self.s.active_player) < seat(before)
        };
        let moves: Vec<(String, i64)> = now(self.def, &self.s)
            .filter_map(|(d, n)| {
                let a = d.advance?;
                (a.every == StateEvery::Turn || round)
                    .then(|| (d.id.clone(), n.saturating_add(a.by)))
            })
            .collect();
        for (id, to) in moves {
            self.change_state(&id, to);
        }
    }
}
