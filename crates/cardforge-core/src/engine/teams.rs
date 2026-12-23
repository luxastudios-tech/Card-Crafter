//! Team play: whose turn comes next, turns a whole team has together, and
//! amounts a team shares. Nothing here does anything in a game without
//! teams.

use super::types::*;
use super::{GameDef, Runner};
use crate::setup::model::Owner;
use crate::setup::scenario::ScenarioData;
use crate::setup::teams::{is_who, TeamTurns};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a match with teams keeps track of.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamPlay {
    /// Players who have had a turn, the one longest ago first.
    pub went: Vec<usize>,
    /// Players who have had a turn this round.
    pub round: Vec<usize>,
    /// Rounds begun.
    pub rounds: u32,
    /// A shared turn: members done with this phase.
    pub ready: Vec<usize>,
    /// A shared turn: members done with the whole turn.
    pub ended: Vec<usize>,
    /// A shared turn: cards each member drew by hand, but for the one
    /// acting now.
    pub draws: BTreeMap<usize, u32>,
}

impl TeamPlay {
    pub fn is_unused(&self) -> bool {
        *self == TeamPlay::default()
    }
}

/// What the active player's "next phase" or "end turn" leads to.
#[derive(Debug, PartialEq)]
pub(crate) enum TeamMove {
    /// A teammate acts now.
    Handed,
    /// Everyone is done with the phase.
    Phase,
    /// Everyone is done with the turn.
    Turn,
}

impl GameDef {
    /// Whether two players are on the same team (or the same player).
    pub fn allied(&self, a: usize, b: usize) -> bool {
        a == b || self.rules.teams.as_ref().is_some_and(|t| t.allied(a, b))
    }

    /// Whether `p` is who `who` names, seen from `me`.
    pub fn is_who(&self, who: Owner, me: usize, p: usize) -> bool {
        is_who(self.rules.teams.as_ref(), who, me, p)
    }

    pub fn team_turns(&self) -> bool {
        self.rules
            .teams
            .as_ref()
            .is_some_and(|t| t.turns == TeamTurns::Together)
    }

    pub fn is_shared(&self, resource: &str) -> bool {
        self.rules
            .teams
            .as_ref()
            .is_some_and(|t| t.shared.iter().any(|r| r == resource))
    }

    /// Everyone whose amount a change of `player`'s resource is: the whole
    /// team for one it shares, `player` first. The match tells such a change
    /// once.
    pub fn owners_of(&self, resource: &str, player: usize, players: usize) -> Vec<usize> {
        let mates = (0..players)
            .filter(|q| *q != player && self.is_shared(resource) && self.allied(*q, player));
        std::iter::once(player).chain(mates).collect()
    }

    /// Whether players see their teammates' hidden cards.
    pub fn sees_cards_of(&self, viewer: usize, of: usize) -> bool {
        viewer == of
            || self
                .rules
                .teams
                .as_ref()
                .is_some_and(|t| t.see_hands && t.allied(viewer, of))
    }
}

/// Whose turn it is for `me`: a turn their team has together is their own.
pub(crate) fn turn_seen_by(def: &GameDef, active: usize, me: usize) -> usize {
    if active != me && def.team_turns() && def.allied(active, me) {
        me
    } else {
        active
    }
}

/// The players whose turn it is and who are still playing.
pub(crate) fn turn_members(def: &GameDef, s: &MatchState) -> Vec<usize> {
    if !def.team_turns() {
        return vec![s.active_player];
    }
    s.players
        .iter()
        .filter(|p| p.outcome.is_none() && def.allied(p.index, s.active_player))
        .map(|p| p.index)
        .collect()
}

/// Teammates who can act instead of the active player in a shared turn.
pub(crate) fn can_take_over(def: &GameDef, s: &MatchState) -> Vec<usize> {
    let mut out = turn_members(def, s);
    out.retain(|p| *p != s.active_player && !s.teams.ended.contains(p));
    out
}

/// The round being played, counted from 1.
pub(crate) fn round(s: &MatchState) -> u32 {
    // Only counted in games with teams.
    if s.teams.rounds > 0 {
        s.teams.rounds
    } else {
        s.turn.saturating_sub(1) / s.players.len().max(1) as u32 + 1
    }
}

impl Runner<'_> {
    fn plays(&self, p: usize) -> bool {
        self.s.players[p].outcome.is_none()
    }

    /// Whether an earlier member of the team already handled what comes once
    /// for a resource the team shares.
    pub(crate) fn shared_before(&self, player: usize, resource: &str) -> bool {
        self.def.is_shared(resource)
            && (0..player).any(|q| self.def.allied(q, player) && self.plays(q))
    }

    /// Give the whole team one player's amount of a shared resource.
    pub(crate) fn share(&mut self, player: usize, resource: &str) {
        if !self.def.is_shared(resource) {
            return;
        }
        let Some(&n) = self.s.players[player].resources.get(resource) else {
            return;
        };
        let def = self.def;
        for q in &mut self.s.players {
            if def.allied(q.index, player) {
                q.resources.insert(resource.to_string(), n);
            }
        }
    }

    /// Before the match starts: teams begin with the most any member would
    /// have had of what they share.
    pub(crate) fn share_starts(&mut self) {
        let Some(t) = &self.def.rules.teams else {
            return;
        };
        for r in &t.shared {
            for team in t.teams() {
                let best = (0..self.s.players.len())
                    .filter(|p| t.seats.get(*p) == Some(&team))
                    .max_by_key(|p| {
                        let have = self.s.players[*p].resources.get(r).copied();
                        (have, std::cmp::Reverse(*p))
                    });
                if let Some(p) = best {
                    self.share(p, r);
                }
            }
        }
    }

    /// Whether `player` goes first: the first player, and in shared turns
    /// their team.
    pub(crate) fn goes_first(&self, player: usize) -> bool {
        let first = self.s.first_player;
        turn_seen_by(self.def, first, player) == player
    }

    /// Who has the turn after the active player's.
    pub(crate) fn player_after_turn(&self) -> usize {
        let active = self.s.active_player;
        let Some(t) = &self.def.rules.teams else {
            return self.next_player(active);
        };
        let teams: Vec<u32> = t.teams().into_iter().collect();
        let at = t
            .seats
            .get(active)
            .and_then(|x| teams.iter().position(|y| y == x))
            .unwrap_or(0);
        for k in 1..=teams.len() {
            let team = teams[(at + k) % teams.len()];
            let next = (0..self.s.players.len())
                .filter(|p| t.seats.get(*p) == Some(&team) && self.plays(*p))
                // Whoever waited longest; before their first turn, by seat.
                .min_by_key(|p| {
                    let last = self.s.teams.went.iter().position(|w| w == p);
                    (last.map_or(0, |i| i + 1), *p)
                });
            if let Some(p) = next {
                return p;
            }
        }
        active
    }

    /// A match that starts from a board: whose turns came before it.
    pub(crate) fn start_teams(&mut self, d: &ScenarioData) {
        let Some(t) = &self.def.rules.teams else {
            return;
        };
        let players = self.s.players.len();
        self.s.teams = d.teams.clone();
        let known = |p: &usize| *p < players;
        let of = &mut self.s.teams;
        of.went.retain(known);
        of.round.retain(known);
        of.ready.retain(known);
        of.ended.retain(known);
        of.draws.retain(|p, _| *p < players);
        if !d.teams.is_unused() {
            return;
        }
        // Set up by hand: the teams took turns in order up to this one.
        let teams = t.teams().len().max(1) as u32;
        let slots = if self.def.team_turns() {
            teams
        } else {
            players as u32
        };
        of.rounds = (d.turn - 1) / slots;
        if of.rounds > 0 {
            of.went = (0..players).filter(|p| *p != d.active_player).collect();
            of.went.push(d.active_player);
        }
        if d.phase.is_some() {
            self.team_turn_starts(d.active_player, d.active_player);
        }
    }

    /// A turn starts for `player`, after `before` had one. True when a new
    /// round starts with it: when everybody's turn has come (or in a team
    /// with fewer members comes again).
    pub(crate) fn team_turn_starts(&mut self, player: usize, before: usize) -> bool {
        let again = player == before && self.s.turn > 1;
        let members = turn_members(self.def, &self.s);
        let t = &mut self.s.teams;
        (t.ready, t.ended, t.draws) = Default::default();
        let new = t.round.is_empty() || (t.round.contains(&player) && !again);
        if new {
            t.round.clear();
            t.rounds += 1;
        }
        for p in members {
            if !t.round.contains(&p) {
                t.round.push(p);
            }
        }
        new
    }

    /// The active player's turn (or their team's) is over.
    pub(crate) fn team_turn_ends(&mut self) {
        for p in turn_members(self.def, &self.s) {
            self.s.teams.went.retain(|w| *w != p);
            self.s.teams.went.push(p);
        }
    }

    /// Let a member of the team act now.
    pub(crate) fn hand_over(&mut self, to: usize) {
        let from = self.s.active_player;
        if from == to {
            return;
        }
        let t = &mut self.s.teams;
        t.draws.insert(from, self.s.turn_draws);
        self.s.turn_draws = t.draws.remove(&to).unwrap_or(0);
        self.s.active_player = to;
    }

    /// In a shared turn: a member is done with the phase, or with the whole
    /// turn.
    pub(crate) fn member_done(
        &mut self,
        player: usize,
        turn: bool,
    ) -> Result<TeamMove, EngineError> {
        let members = turn_members(self.def, &self.s);
        // In a developer match the command can come from the other side.
        if members.contains(&player) {
            self.hand_over(player);
        }
        let me = self.s.active_player;
        let last_phase = self.s.phase + 1 >= self.def.phase_ids().len()
            && self.s.extra_phases.is_empty()
            && self.s.phase_return.is_none();
        self.finish_manual_draw();
        if turn || last_phase {
            self.check_hand(me)?;
        }
        let t = &mut self.s.teams;
        let list = if turn { &mut t.ended } else { &mut t.ready };
        if !list.contains(&me) {
            list.push(me);
        }
        let done = |p: &usize| t.ended.contains(p) || t.ready.contains(p);
        if let Some(next) = members.iter().copied().find(|p| !done(p)) {
            self.hand_over(next);
            self.note(format!("Player {} acts now.", next + 1));
            return Ok(TeamMove::Handed);
        }
        Ok(if members.iter().all(|p| self.s.teams.ended.contains(p)) {
            TeamMove::Turn
        } else {
            TeamMove::Phase
        })
    }

    /// A new phase of a shared turn: everyone who has not ended the turn
    /// can act again.
    pub(crate) fn team_phase_starts(&mut self) {
        if !self.def.team_turns() {
            return;
        }
        self.s.teams.ready.clear();
        let first = turn_members(self.def, &self.s)
            .into_iter()
            .find(|p| !self.s.teams.ended.contains(p));
        if let Some(p) = first {
            self.hand_over(p);
        }
    }

    /// Whether a member of a shared turn still has to act, so the turn does
    /// not go on by itself.
    pub(crate) fn team_waits(&self) -> bool {
        self.def.team_turns()
            && self.s.next_turn.is_none()
            && turn_members(self.def, &self.s)
                .iter()
                .any(|p| !self.s.teams.ended.contains(p))
    }

    /// With teams: whoever acts left the match. A teammate goes on with a
    /// shared turn; otherwise the turn ends. False when nothing changed.
    pub(crate) fn pass_lost_turn(&mut self) -> bool {
        let active = self.s.active_player;
        if self.def.rules.teams.is_none() || self.s.turn == 0 || self.plays(active) {
            return false;
        }
        let members = turn_members(self.def, &self.s);
        let t = &self.s.teams;
        let next = members
            .iter()
            .copied()
            .find(|p| self.plays(*p) && !t.ended.contains(p) && !t.ready.contains(p));
        if let Some(p) = next {
            self.hand_over(p);
            self.note(format!("Player {} goes on with the turn.", p + 1));
            return true;
        }
        self.end_turn_now(active).is_ok()
    }
}
