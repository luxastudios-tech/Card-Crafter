//! The computer opponent and the combat system: which cards attack what,
//! which block, and what that is worth. A whole attack is tried at once,
//! with the likely blocks, because one attacker on its own says little.

use super::super::{fight, spaces};
use super::*;
use crate::setup::combat::Reach;

/// An attacker and its target.
type Pick = (InstanceId, TargetValue);
/// A blocker and the attacker it blocks.
type Guard = (InstanceId, InstanceId);

/// Most cards each attacker considers attacking.
const MAX_CARD_TARGETS: usize = 4;
/// Most spaces tried for one card.
const MAX_SPACES: usize = 7;

impl Thinker<'_> {
    // ------------------------------------------------------------- attacking

    /// What happens when these cards attack too: the state once the attack
    /// is over, and how good that is.
    fn try_attack(&mut self, s: &MatchState, picks: &[Pick]) -> Option<(MatchState, f64)> {
        let mut n = s.clone();
        for (id, target) in picks {
            n = self.step(
                &n,
                self.me,
                &Command::Attack {
                    instance: *id,
                    target: Some(*target),
                },
            )?;
        }
        let n = self.step(&n, self.me, &Command::FightOn)?;
        let n = self.settle(n, 0);
        let v = self.eval(&n);
        Some((n, v))
    }

    /// The targets worth trying for an attacker: players, then the cards it
    /// can destroy or that are worth most.
    fn attack_options(&self, s: &MatchState, targets: Vec<TargetValue>) -> Vec<TargetValue> {
        let (mut players, mut cards) = (vec![], vec![]);
        for t in targets {
            match &t {
                TargetValue::Player { .. } => players.push(t),
                TargetValue::Card { instance } => {
                    let worth = s
                        .instances
                        .get(instance)
                        .map_or(0.0, |i| self.card_value(i));
                    cards.push((t, worth));
                }
            }
        }
        cards.sort_by(|a, b| b.1.total_cmp(&a.1));
        players.extend(cards.into_iter().take(MAX_CARD_TARGETS).map(|c| c.0));
        players
    }

    /// The best attack from here (adding to the attackers already picked):
    /// the picks, the state after it and its value. `brief` looks at fewer.
    fn best_attack(&mut self, s: &MatchState, brief: bool) -> Option<(Vec<Pick>, MatchState, f64)> {
        let declared: HashSet<InstanceId> = s
            .fight
            .iter()
            .flat_map(|f| f.attacks.iter().map(|a| a.attacker))
            .collect();
        let mut options: Vec<(InstanceId, Vec<TargetValue>)> = fight::attacks(self.def, s, self.me)
            .into_iter()
            .filter(|(id, _)| !declared.contains(id))
            .filter(|(id, _)| fight::power(self.def, &s.instances[id], true) > 0)
            .map(|(id, t)| (id, self.attack_options(s, t)))
            .collect();
        if options.is_empty() {
            return None;
        }
        options.sort_by_key(|(id, _)| {
            std::cmp::Reverse(fight::power(self.def, &s.instances[id], true))
        });
        let mut best: Option<(Vec<Pick>, MatchState, f64)> = None;
        let mut consider = |t: &mut Self, picks: Vec<Pick>| -> Option<f64> {
            let (n, v) = t.try_attack(s, &picks)?;
            if best.as_ref().is_none_or(|b| v > b.2) {
                best = Some((picks, n, v));
            }
            Some(v)
        };
        // Everyone at one player: the one closest to losing, and with it any
        // win that is there.
        let mut players: Vec<usize> = s
            .players
            .iter()
            .filter(|p| !self.def.allied(p.index, self.me) && p.outcome.is_none())
            .map(|p| p.index)
            .collect();
        if let Some(c) = fight::system(self.def) {
            players.sort_by_key(|p| s.players[*p].resources.get(&c.resource).copied());
        }
        for player in players.into_iter().take(if brief { 1 } else { 2 }) {
            let at = TargetValue::Player { player };
            let all: Vec<Pick> = options
                .iter()
                .filter(|(_, t)| t.contains(&at))
                .map(|(id, _)| (*id, at))
                .collect();
            if all.len() > 1 {
                consider(self, all);
            }
        }
        // Each attacker alone, at everything worth it.
        let mut alone: Vec<(Pick, f64)> = vec![];
        for (id, targets) in &options {
            let some = if brief { 2 } else { targets.len() };
            for t in targets.iter().take(some) {
                if self.out_of_budget() && !alone.is_empty() {
                    break;
                }
                let pick = (*id, *t);
                if let Some(v) = consider(self, vec![pick]) {
                    alone.push((pick, v));
                }
            }
        }
        // Then together, the best first, as long as each one helps.
        alone.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut together: Vec<Pick> = vec![];
        let mut value = f64::NEG_INFINITY;
        for (pick, _) in &alone {
            if together.iter().any(|p| p.0 == pick.0) {
                continue;
            }
            if self.out_of_budget() && !together.is_empty() {
                break;
            }
            let mut more = together.clone();
            more.push(*pick);
            if let Some(v) = consider(self, more.clone()) {
                if v > value {
                    value = v;
                    together = more;
                }
            }
        }
        best
    }

    /// Attacking as one move of the turn: the first command of the best
    /// attack, also when the phase for it comes later in the turn.
    pub(super) fn attack_plan(
        &mut self,
        s: &MatchState,
        depth: u32,
    ) -> Option<(Command, MatchState, f64)> {
        let c = fight::system(self.def)?;
        let mut now = s.clone();
        let mut first = None;
        if !c.phase.is_empty() && s.fight.is_none() {
            let at = self.def.phase_ids().iter().position(|p| *p == c.phase)?;
            // Nothing that could attack: no need to look ahead.
            let fit = |i: &CardInstance| {
                i.controller == self.me && !i.tapped && fight::power(self.def, i, true) > 0
            };
            if at < s.phase || !s.instances.values().any(fit) {
                return None;
            }
            while now.phase < at {
                let turn = now.turn;
                now = self.step(&now, self.me, &Command::NextPhase)?;
                now = self.settle(now, 0);
                first = Some(Command::NextPhase);
                if now.turn != turn || !self.free_turn(&now) {
                    return None;
                }
            }
        }
        let (picks, n, v) = self.best_attack(&now, depth == 0)?;
        let (instance, target) = picks.into_iter().next()?;
        Some((
            first.unwrap_or(Command::Attack {
                instance,
                target: Some(target),
            }),
            n,
            v,
        ))
    }

    /// The move while an attack waits for this player.
    pub(super) fn decide_fight(&mut self, real: &MatchState) -> AiMove {
        let say = |command: Command, reason: &str| AiMove {
            command,
            reason: reason.into(),
            weighed: vec![],
        };
        let Some(f) = &real.fight else {
            return say(Command::EndTurn, "nothing more to do this turn");
        };
        let s = self.belief(real);
        match f.step {
            FightStep::Attackers => {
                let stop = self
                    .step(&s, self.me, &Command::FightOn)
                    .map(|n| self.settle(n, 0))
                    .map(|n| self.eval(&n));
                match (self.best_attack(&s, false), stop) {
                    (Some((picks, end, v)), stop) if stop.is_none_or(|w| v > w + 1e-6) => {
                        let (instance, target) = picks[0];
                        let reason = self.explain(&s, &end);
                        say(
                            Command::Attack {
                                instance,
                                target: Some(target),
                            },
                            &reason,
                        )
                    }
                    _ => say(Command::FightOn, "these are its attackers"),
                }
            }
            FightStep::Blockers => {
                let want = self.best_blocks(&s);
                let now: Vec<Guard> = f
                    .attacks
                    .iter()
                    .flat_map(|a| a.blockers.iter().map(|b| (*b, a.attacker)))
                    .filter(|(b, _)| {
                        real.instances
                            .get(b)
                            .is_some_and(|i| i.controller == self.me)
                    })
                    .collect();
                if let Some((instance, _)) =
                    now.iter().find(|(b, _)| !want.iter().any(|(w, _)| w == b))
                {
                    return say(
                        Command::Block {
                            instance: *instance,
                            attacker: None,
                        },
                        "keeping that card out of the fight",
                    );
                }
                match want.iter().find(|w| !now.contains(w)) {
                    Some((instance, attacker)) => say(
                        Command::Block {
                            instance: *instance,
                            attacker: Some(*attacker),
                        },
                        "to hold that attacker off",
                    ),
                    None if want.is_empty() => say(Command::FightOn, "letting the attack through"),
                    None => say(Command::FightOn, "these are its blockers"),
                }
            }
            _ => say(Command::FightOn, "splitting the damage"),
        }
    }

    // -------------------------------------------------------------- blocking

    /// The attack with this player's blockers taken out.
    fn unblocked(&self, s: &MatchState) -> MatchState {
        let mut s = s.clone();
        if let Some(f) = &mut s.fight {
            for a in &mut f.attacks {
                if fight::defender_in(&s.instances, &a.target) == Some(self.me) {
                    a.blockers.clear();
                }
            }
        }
        s
    }

    fn try_blocks(&mut self, s: &MatchState, blocks: &[Guard]) -> Option<f64> {
        let n = self.with_blocks(s, self.me, blocks)?;
        let n = self.settle(n, 0);
        Some(self.eval(&n))
    }

    fn with_blocks(
        &mut self,
        s: &MatchState,
        player: usize,
        blocks: &[Guard],
    ) -> Option<MatchState> {
        let mut n = s.clone();
        for (b, a) in blocks {
            // One that no longer fits (too many blockers) stays out.
            if let Some(x) = self.step(
                &n,
                player,
                &Command::Block {
                    instance: *b,
                    attacker: Some(*a),
                },
            ) {
                n = x;
            }
        }
        self.step(&n, player, &Command::FightOn)
    }

    /// The best blocks it finds: the quick guess, changed one card at a time
    /// as long as that helps.
    fn best_blocks(&mut self, s: &MatchState) -> Vec<Guard> {
        let s = self.unblocked(s);
        let quick = self.quick_blocks(&s, self.me);
        let mut best = quick.clone();
        let mut value = self.try_blocks(&s, &quick).unwrap_or(f64::NEG_INFINITY);
        if !quick.is_empty() {
            if let Some(v) = self.try_blocks(&s, &[]) {
                if v > value {
                    (best, value) = (vec![], v);
                }
            }
        }
        let options = fight::blocks(self.def, &s, self.me);
        for _ in 0..3 {
            let mut better: Option<(Vec<Guard>, f64)> = None;
            for (b, attackers) in &options {
                let without: Vec<Guard> = best.iter().filter(|x| x.0 != *b).cloned().collect();
                let mut tries: Vec<Vec<Guard>> = attackers
                    .iter()
                    .filter(|a| !best.contains(&(*b, **a)))
                    .map(|a| {
                        let mut t = without.clone();
                        t.push((*b, *a));
                        t
                    })
                    .collect();
                if without.len() < best.len() {
                    tries.push(without);
                }
                for t in tries {
                    if self.out_of_budget() {
                        break;
                    }
                    if let Some(v) = self.try_blocks(&s, &t) {
                        if v > value + 1e-6 && better.as_ref().is_none_or(|x| v > x.1) {
                            better = Some((t, v));
                        }
                    }
                }
            }
            match better {
                Some(x) => (best, value) = x,
                None => break,
            }
        }
        best
    }

    /// Sensible blocks from the numbers on the cards alone: trades that pay,
    /// and whatever it takes to stay in the match.
    fn quick_blocks(&self, s: &MatchState, player: usize) -> Vec<Guard> {
        let (Some(c), Some(f)) = (fight::system(self.def), &s.fight) else {
            return vec![];
        };
        let lethal = super::super::effects::lethal_at(self.def, &c.health);
        let health =
            |i: &CardInstance| values::number_value(self.def, i, &c.health).unwrap_or(0) - lethal;
        let options = fight::blocks(self.def, s, player);
        // What a point of the attacked resource is worth, and how many are
        // left before it is lost for.
        let have = s.players[player]
            .resources
            .get(&c.resource)
            .copied()
            .unwrap_or(0);
        let (each, left) = self
            .prof
            .goals
            .iter()
            .find_map(|g| match g {
                Goal::KeepAbove {
                    resource,
                    value,
                    span,
                } if *resource == c.resource => {
                    Some((self.set.w.goal / span.max(1.0), have - value))
                }
                _ => None,
            })
            .unwrap_or((0.1, i64::MAX));
        let mut attacks: Vec<(&Strike, i64)> = f
            .attacks
            .iter()
            .filter(|a| fight::defender(s, &a.target) == Some(player))
            .filter_map(|a| {
                Some((
                    a,
                    fight::power(self.def, s.instances.get(&a.attacker)?, true),
                ))
            })
            .collect();
        attacks.sort_by_key(|a| std::cmp::Reverse(a.1));
        let mut coming: i64 = attacks
            .iter()
            .filter(|(a, _)| matches!(a.target, TargetValue::Player { .. }))
            .map(|(_, n)| n)
            .sum();
        let mut out: Vec<Guard> = vec![];
        for (a, hits) in attacks {
            let attacker = &s.instances[&a.attacker];
            let at_player = matches!(a.target, TargetValue::Player { .. });
            let saved = match &a.target {
                TargetValue::Player { .. } if coming >= left => 50.0,
                TargetValue::Player { .. } => each * hits as f64,
                TargetValue::Card { instance } => s
                    .instances
                    .get(instance)
                    .filter(|t| health(t) <= hits)
                    .map_or(0.0, |t| self.card_value(t)),
            };
            let pick = options
                .iter()
                .filter(|(b, list)| list.contains(&a.attacker) && !out.iter().any(|o| o.0 == *b))
                .filter_map(|(b, _)| {
                    let i = s.instances.get(b)?;
                    let mut v = saved;
                    if fight::power(self.def, i, false) >= health(attacker) {
                        v += self.card_value(attacker);
                    }
                    if hits >= health(i) {
                        v -= self.card_value(i);
                    }
                    Some((*b, v))
                })
                .max_by(|x, y| x.1.total_cmp(&y.1).then(y.0.cmp(&x.0)));
            if let Some((b, v)) = pick {
                if v > 0.0 {
                    out.push((b, a.attacker));
                    if at_player {
                        coming -= hits;
                    }
                }
            }
        }
        out
    }

    /// While looking ahead: the player an attack waits for blocks in the
    /// likely way, or goes on. `None` when it is this player's free move.
    pub(super) fn fight_step(&mut self, s: &MatchState) -> Option<MatchState> {
        let player = fight::waits_for(s)?;
        let step = s.fight.as_ref()?.step;
        if step == FightStep::Attackers && player == self.me {
            return None;
        }
        if step == FightStep::Blockers {
            let blocks = self.quick_blocks(s, player);
            return self.with_blocks(s, player, &blocks);
        }
        self.step(s, player, &Command::FightOn)
    }

    // ----------------------------------------------------------------- board

    /// Spaces worth trying for a card: in lanes the front of each lane, on a
    /// grid some near the other side's cards and some near its own edge.
    pub(super) fn spaces_to_try(
        &self,
        s: &MatchState,
        zone_id: &str,
        card_id: &str,
    ) -> Vec<Option<Space>> {
        let Some(b) = &self.def.rules.board else {
            return vec![None];
        };
        if !spaces::stands(self.def, zone_id, card_id) {
            return vec![None];
        }
        let zone = s
            .zones
            .iter()
            .position(|z| z.zone_id == zone_id && z.owner.is_none_or(|o| o == self.me));
        let open = zone
            .map(|z| spaces::open_spaces(self.def, s, z, self.me, true))
            .unwrap_or_default();
        if open.len() <= MAX_SPACES {
            // With none free it is refused, unless it goes on a card.
            let mut out: Vec<Option<Space>> = open.into_iter().map(Some).collect();
            if out.is_empty() {
                out.push(None);
            }
            return out;
        }
        if b.is_lanes() {
            let mut seen = HashSet::new();
            return open
                .into_iter()
                .filter(|x| seen.insert(x.column))
                .map(Some)
                .collect();
        }
        let others: Vec<Space> = s
            .instances
            .values()
            .filter(|i| i.controller != self.me)
            .filter_map(|i| i.place)
            .collect();
        let mut near = open.clone();
        near.sort_by_key(|x| {
            others
                .iter()
                .map(|o| spaces::distance(b, *x, *o))
                .min()
                .unwrap_or(0)
        });
        let mut out: Vec<Space> = near.into_iter().take(MAX_SPACES / 2 + 1).collect();
        for x in open {
            if out.len() >= MAX_SPACES {
                break;
            }
            if !out.contains(&x) {
                out.push(x);
            }
        }
        out.into_iter().map(Some).collect()
    }

    /// What standing where it does is worth for a fighter: an open lane, or
    /// having come closer to the other side.
    pub(super) fn place_worth(&self, s: &MatchState, i: &CardInstance) -> f64 {
        let (Some(b), Some(at)) = (&self.def.rules.board, i.place) else {
            return 0.0;
        };
        if i.face_down {
            return 0.0;
        }
        let power: i64 = match fight::system(self.def) {
            Some(_) => fight::power(self.def, i, true),
            None => self
                .prof
                .power_fields
                .iter()
                .filter_map(|f| values::number_value(self.def, i, f))
                .max()
                .unwrap_or(0),
        };
        if power <= 0 {
            return 0.0;
        }
        if b.is_lanes() {
            let lane = fight::system(self.def).is_none_or(|c| c.reach == Reach::Lane);
            let met = s.instances.values().any(|x| {
                x.controller != i.controller && x.place.is_some_and(|p| p.column == at.column)
            });
            return if lane && !met {
                0.08 * power as f64
            } else {
                0.0
            };
        }
        0.04 * f64::from(spaces::from_edge(b, i.controller, at))
    }
}
