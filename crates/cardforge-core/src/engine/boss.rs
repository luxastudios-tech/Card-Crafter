//! Boss battles in a match: the boss starts with more, enters its phases as
//! its resource falls, and has abilities that belong to no card ("you" is
//! the boss). See `crate::setup::boss` for what a creator sets.

use super::states::BOSS_STAND_IN;
use super::types::*;
use super::values::HeldAbility;
use super::{GameDef, MatchSetup, Runner};
use crate::setup::boss::{BossData, BossState};
use crate::setup::opponents::Handicap;
use crate::setup::scenario::ScenarioData;
use crate::setup::teams::{TeamRules, TeamTurns, MAX_TEAM_PLAYERS};
use serde::Serialize;
use serde_json::Map;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The bosses of a match by seat. Kept beside the game's definition, as
/// they never change during a match.
pub(crate) fn of_setup(setup: &MatchSetup) -> BTreeMap<usize, Arc<BossData>> {
    setup
        .seats
        .iter()
        .enumerate()
        .filter_map(|(p, s)| Some((p, Arc::new(s.opponent.as_ref()?.data.boss.clone()?))))
        .collect()
}

/// Most players who fight a boss together.
pub const MAX_FIGHTERS: usize = 3;

/// The definition with this match's bosses in it. A match against a boss has
/// as many seats as decks were given, whatever the game's rules say, and the
/// players who fight it are one team.
pub(crate) fn with_bosses(def: Arc<GameDef>, setup: &MatchSetup) -> Arc<GameDef> {
    let bosses = of_setup(setup);
    if bosses.is_empty() && def.bosses.is_empty() {
        return def;
    }
    let mut out = (*def).clone();
    let (own_players, own_teams) = out
        .own_seats
        .take()
        .unwrap_or_else(|| (def.rules.players, def.rules.teams.clone()));
    out.rules.players = own_players;
    out.rules.teams = own_teams;
    let seats = setup.decks.len();
    let fighters = seats.saturating_sub(bosses.len());
    if !bosses.is_empty() && (1..=MAX_FIGHTERS).contains(&fighters) && seats <= MAX_TEAM_PLAYERS {
        out.own_seats = Some((out.rules.players, out.rules.teams.clone()));
        out.rules.players = seats as u32;
        out.rules.teams = teams(out.rules.teams.take(), &bosses, setup);
    }
    out.bosses = bosses;
    Arc::new(out)
}

/// The teams of a match against bosses: everyone else on one, keeping what
/// the game's own teams share. One player against one boss needs none.
fn teams(
    own: Option<TeamRules>,
    bosses: &BTreeMap<usize, Arc<BossData>>,
    setup: &MatchSetup,
) -> Option<TeamRules> {
    let seats = setup.decks.len();
    if own.is_none() && seats == 2 {
        return None;
    }
    let (first, boss) = bosses.iter().next()?;
    let own_turns = own.as_ref().map(|t| t.turns);
    let name = setup
        .seats
        .get(*first)
        .and_then(|s| s.opponent.as_ref())
        .map(|o| o.name.clone())
        .unwrap_or_default();
    Some(TeamRules {
        seats: (0..seats).map(|p| bosses.contains_key(&p).into()).collect(),
        names: vec!["The team".into(), name],
        turns: boss.turns.or(own_turns).unwrap_or(TeamTurns::Together),
        ..own.unwrap_or_default()
    })
}

/// A boss's handicap, with what each player beyond the first adds to it.
pub(crate) fn handicap(def: &GameDef, player: usize, own: Handicap) -> Handicap {
    let Some(b) = def.bosses.get(&player) else {
        return own;
    };
    let extra = extra_players(def);
    let more = |n: u32| n.saturating_mul(extra);
    Handicap {
        start_cards: own
            .start_cards
            .saturating_add(more(b.per_player.start_cards)),
        cards_per_turn: own
            .cards_per_turn
            .saturating_add(more(b.per_player.cards_per_turn)),
        ..own
    }
}

/// Players the bosses fight beyond the first.
fn extra_players(def: &GameDef) -> u32 {
    (def.rules.players as usize)
        .saturating_sub(def.bosses.len() + 1)
        .try_into()
        .unwrap_or(0)
}

/// What a player sees of a boss.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BossView {
    pub player: usize,
    /// The resource that says how much of it is left, and its start.
    pub resource: String,
    pub full: i64,
    /// Its phases with the amount each begins at, in order.
    pub phases: Vec<BossPhaseView>,
    /// How many of them have begun.
    pub phase: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BossPhaseView {
    pub name: String,
    pub at: i64,
}

pub(crate) fn views(def: &GameDef, s: &MatchState) -> Vec<BossView> {
    s.bosses
        .iter()
        .filter_map(|(p, now)| {
            let b = def.bosses.get(p)?;
            Some(BossView {
                player: *p,
                resource: b.resource.clone(),
                full: now.full,
                phases: b
                    .phases
                    .iter()
                    .map(|x| BossPhaseView {
                        name: x.name.clone(),
                        at: x.at.threshold(now.full),
                    })
                    .collect(),
                phase: now.phase,
            })
        })
        .collect()
}

pub(crate) fn name_of_phase(def: &GameDef, player: usize, phase: usize) -> String {
    def.bosses
        .get(&player)
        .and_then(|b| b.phases.get(phase))
        .map_or_else(|| "a new phase".into(), |p| format!("\"{}\"", p.name))
}

impl Runner<'_> {
    fn boss_amount(&self, player: usize) -> Option<i64> {
        let b = self.def.bosses.get(&player)?;
        self.s.players[player].resources.get(&b.resource).copied()
    }

    /// Give each boss what it starts with, before handicaps are added.
    /// Its start is also the most it can have, even past the game's limit.
    pub(crate) fn start_bosses(&mut self) {
        let extra = i64::from(extra_players(self.def));
        for (p, b) in &self.def.bosses {
            let Some(have) = self.boss_amount(*p) else {
                continue;
            };
            let bonus = self
                .s
                .handicaps
                .get(*p)
                .and_then(|h| h.start.get(&b.resource))
                .copied()
                .unwrap_or(0);
            let start = b
                .amount
                .unwrap_or(have)
                .saturating_add(b.per_player.amount.saturating_mul(extra));
            self.s.bosses.insert(
                *p,
                BossState {
                    full: start.saturating_add(bonus),
                    phase: 0,
                },
            );
            self.set_resource(*p, &b.resource, start);
        }
    }

    /// On a board set up by hand each boss starts with what it has there. A
    /// phase it is already past begins at once. A board kept to go on from
    /// has its bosses as they were.
    pub(crate) fn bosses_on_board(&mut self, d: &ScenarioData) {
        if d.numbers.is_some() {
            self.s.bosses = d.bosses.clone();
            return;
        }
        for (p, b) in &self.def.bosses {
            let placed = d
                .players
                .get(*p)
                .and_then(|x| x.resources.get(&b.resource))
                .copied();
            let Some(have) = self.boss_amount(*p) else {
                continue;
            };
            let full = placed.or(b.amount).unwrap_or(have);
            self.s.bosses.insert(*p, BossState { full, phase: 0 });
            self.s.players[*p]
                .resources
                .insert(b.resource.clone(), full);
        }
    }

    /// Begin the next phase of a boss that fell far enough. One at a time,
    /// so what a phase does comes before the next. Returns whether one did.
    pub(crate) fn boss_phases(&mut self) -> bool {
        if self.s.turn == 0 {
            return false;
        }
        for (p, now) in &self.s.bosses {
            let p = *p;
            if self.s.players[p].outcome.is_some() {
                continue;
            }
            let (Some(b), Some(have)) = (self.def.bosses.get(&p).cloned(), self.boss_amount(p))
            else {
                continue;
            };
            let Some(phase) = b.phases.get(now.phase) else {
                continue;
            };
            if have > phase.at.threshold(now.full) {
                continue;
            }
            let k = now.phase;
            if let Some(x) = self.s.bosses.get_mut(&p) {
                x.phase = k + 1;
            }
            self.emit(Event::BossPhase {
                player: p,
                phase: k,
            });
            for c in &phase.summon {
                self.make_tokens(p, &c.card_id, c.zone.as_deref(), c.count);
            }
            if phase.draw > 0 {
                self.draw(p, phase.draw, MoveCause::Effect);
            }
            return true;
        }
        false
    }

    /// The abilities bosses have now, each with its stand-in card.
    pub(crate) fn boss_abilities(&self) -> Vec<(CardInstance, HeldAbility)> {
        let mut out = vec![];
        for (p, now) in &self.s.bosses {
            let Some(b) = self.def.bosses.get(p) else {
                continue;
            };
            if self.s.players[*p].outcome.is_some() {
                continue;
            }
            let lists = std::iter::once(("", &b.abilities)).chain(
                b.phases
                    .iter()
                    .take(now.phase)
                    .map(|x| (x.id.as_str(), &x.abilities)),
            );
            for (phase, list) in lists {
                for a in list {
                    let holder = CardInstance::new(
                        BOSS_STAND_IN,
                        format!("boss:{p}/{phase}"),
                        *p,
                        usize::MAX,
                    );
                    let held = HeldAbility {
                        origin: AbilityOrigin::Boss { player: *p },
                        ability: a.clone(),
                        params: Map::new(),
                    };
                    out.push((holder, held));
                }
            }
        }
        out
    }
}
