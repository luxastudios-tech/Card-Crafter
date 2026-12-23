//! Responding to each other's actions (rules: `turn.responses`).
//!
//! With responses on, nothing on the stack resolves until every player
//! still in the match has passed on it in a row. The player who holds
//! **priority** may play a Response-speed card, use a Response-speed
//! ability, or pass. Responding puts something new on the stack, and the
//! round of passing starts again for it. A phase can also open a window
//! before it ends (`Phase::response_window`).
//!
//! With responses off none of this runs: the stack resolves on its own, as
//! it always did, and matches play exactly as before.

use super::play::PlayArgs;
use super::types::*;
use super::{values, Runner};
use crate::setup::model::{Card, ResolveMode, Speed, Trigger};
use std::collections::BTreeMap;

impl Runner<'_> {
    pub(crate) fn responses_on(&self) -> bool {
        self.def.rules.turn.responses.enabled
    }

    /// The next player after `p` who is still playing.
    pub(crate) fn next_player(&self, p: usize) -> usize {
        let n = self.s.players.len();
        for k in 1..=n {
            let q = (p + k) % n;
            if self.s.players[q].outcome.is_none() {
                return q;
            }
        }
        p
    }

    /// Whether `player` may act at `speed` right now: while someone may
    /// respond, only the player holding priority, and only at Response
    /// speed; otherwise on their own turn (any player in developer matches).
    pub(crate) fn check_timing(&self, player: usize, speed: Speed) -> Result<(), EngineError> {
        if let Some(pr) = &self.s.priority {
            if pr.player != player {
                return Err(EngineError::Invalid(format!(
                    "Player {} may respond now; wait until they respond or pass",
                    pr.player + 1
                )));
            }
            if speed != Speed::Response {
                return Err(EngineError::Invalid(
                    "only Response-speed cards and abilities can be used in response".into(),
                ));
            }
            return Ok(());
        }
        if let Some(x) = &self.s.secret {
            if x.playing == Some(player) || x.picking.contains(&player) {
                return Ok(());
            }
        }
        if player != self.s.active_player && !self.s.developer_mode {
            return Err(EngineError::NotYourTurn);
        }
        Ok(())
    }

    /// The topmost stack entry a new entry would respond to (internal
    /// "after it is played" entries are skipped).
    pub(crate) fn respond_target(&self) -> Option<u32> {
        if !self.responses_on() {
            return None;
        }
        // Only entries that were waiting before this action: abilities that
        // trigger together do not respond to each other.
        let base = self.stack_base.min(self.s.stack.len());
        self.s.stack[..base]
            .iter()
            .rev()
            .find(|e| e.after_play.is_none())
            .map(|e| e.id)
    }

    /// Give priority to `first` and skip players who cannot respond (when
    /// auto-pass is on).
    pub(crate) fn open_window(&mut self, first: usize) {
        self.s.priority = Some(Priority {
            player: first,
            passed: vec![],
        });
        self.auto_pass();
    }

    pub(crate) fn auto_pass(&mut self) {
        if !self.def.rules.turn.responses.auto_pass || self.s.always_ask {
            return;
        }
        // Each pass either moves priority on or closes the window, so this
        // ends after at most one round.
        for _ in 0..=self.s.players.len() {
            let Some(p) = self.s.priority.as_ref().map(|p| p.player) else {
                return;
            };
            if self.can_respond(p) {
                return;
            }
            self.pass_one(p);
        }
    }

    /// The Pass command.
    pub(crate) fn pass(&mut self, player: usize) -> Result<(), EngineError> {
        match &self.s.priority {
            None => {
                return Err(EngineError::Invalid(
                    "there is nothing to respond to right now".into(),
                ))
            }
            Some(p) if p.player != player => {
                return Err(EngineError::Invalid(format!(
                    "Player {} may respond now, not you",
                    p.player + 1
                )))
            }
            _ => {}
        }
        self.emit(Event::Passed { player });
        self.pass_one(player);
        self.auto_pass();
        Ok(())
    }

    /// `player` passes: priority moves on, or, when everyone still playing
    /// has passed in a row, the window closes.
    fn pass_one(&mut self, player: usize) {
        let next = self.next_player(player);
        let living: Vec<usize> = (0..self.s.players.len())
            .filter(|p| self.s.players[*p].outcome.is_none())
            .collect();
        let Some(pr) = self.s.priority.as_mut() else {
            return;
        };
        if !pr.passed.contains(&player) {
            pr.passed.push(player);
        }
        if living.iter().all(|p| pr.passed.contains(p)) {
            self.s.priority = None;
            match self.def.rules.turn.responses.resolve {
                ResolveMode::OneAtATime => {
                    if let Some(top) = self.s.stack.last_mut() {
                        top.answered = true;
                    }
                }
                ResolveMode::WholeChain => {
                    for e in &mut self.s.stack {
                        e.answered = true;
                    }
                }
            }
        } else {
            pr.player = next;
        }
    }

    /// Called by `settle` before the top of the stack resolves. Returns
    /// true when the top may resolve now.
    pub(crate) fn ready_to_resolve(&mut self) -> bool {
        if !self.responses_on() {
            return true;
        }
        let Some(top) = self.s.stack.last() else {
            return true;
        };
        if top.answered || top.after_play.is_some() {
            return true;
        }
        if self.s.priority.is_none() {
            let first = self.next_player(top.controller);
            self.open_window(first);
        }
        // Auto-pass may have closed the window again.
        self.s.priority.is_none()
            && self
                .s
                .stack
                .last()
                .is_some_and(|t| t.answered || t.after_play.is_some())
    }

    /// Move on from the current phase, first offering the phase's response
    /// window when it has one. `then` says what to keep doing afterwards.
    pub(crate) fn advance_phase(&mut self, then: Resume) -> Result<(), EngineError> {
        if self.s.next_turn.is_some() {
            return Ok(());
        }
        let (turn, idx) = (self.s.turn, self.s.phase);
        let window = self.responses_on()
            && self
                .def
                .rules
                .phases
                .get(idx)
                .is_some_and(|p| p.response_window)
            && self.s.phase_window != Some((turn, idx));
        if window {
            self.s.phase_window = Some((turn, idx));
            self.s.resume = Some(then);
            let first = self.next_player(self.s.active_player);
            self.open_window(first);
            return Ok(());
        }
        self.next_phase(self.s.active_player)?;
        if let Resume::EndTurn { turn: t } = then {
            if self.s.turn == t && self.s.next_turn.is_none() && !self.team_waits() {
                self.s.resume = Some(then);
            }
        }
        Ok(())
    }

    /// Called by `settle` when nothing else is left: carry on with a
    /// "next phase" or "end turn" that a response window interrupted.
    pub(crate) fn run_resume(&mut self) -> bool {
        let Some(r) = self.s.resume.take() else {
            return false;
        };
        let turn = match r {
            Resume::NextPhase { turn } | Resume::EndTurn { turn } => turn,
        };
        if turn != self.s.turn || self.s.status != Status::Playing {
            return true;
        }
        if let Err(e) = self.advance_phase(r) {
            self.note(format!("The turn could not move on: {e}."));
        }
        true
    }

    pub(crate) fn card_speed(&self, card: &Card) -> Speed {
        self.def
            .card_types
            .get(&card.card_type_id)
            .map(|(_, t)| t.speed)
            .unwrap_or_default()
    }

    /// Whether `player` has any card or ability they could use in response
    /// now. Tried on a copy of the match, so nothing changes. Cards paid by
    /// giving up cards, or placed on a card, are tried with the likely picks
    /// (the cheapest payment sets and up to twelve cards to go on).
    pub(crate) fn can_respond(&self, player: usize) -> bool {
        {
            for id in self.playable_sources(player) {
                let Some(card) = self
                    .s
                    .instances
                    .get(&id)
                    .and_then(|i| self.def.cards.get(&i.card_id))
                else {
                    continue;
                };
                if self.card_speed(card) != Speed::Response {
                    continue;
                }
                let mut probe = Runner::new(self.def, self.s.trial_copy());
                if probe.plan_play(player, id, PlayArgs::default()).is_ok() {
                    return true;
                }
                // Cards paid by giving up picked cards, or placed on a card:
                // try the likely picks too.
                let ontos = super::actions::onto_cards(
                    self.def,
                    &self.s,
                    player,
                    card,
                    super::actions::MAX_ONTO,
                );
                let (pool, total) = super::actions::sacrifice_pool(self.def, &self.s, player, card);
                let pays = super::actions::payment_sets(&pool, total);
                let onto_choices: Vec<Option<InstanceId>> = std::iter::once(None)
                    .chain(ontos.into_iter().map(Some))
                    .collect();
                let pay_choices: Vec<&[InstanceId]> = std::iter::once(&[][..])
                    .chain(pays.iter().map(|p| p.as_slice()))
                    .collect();
                for onto in &onto_choices {
                    for pay in &pay_choices {
                        if onto.is_none() && pay.is_empty() {
                            continue;
                        }
                        let mut probe = Runner::new(self.def, self.s.trial_copy());
                        let args = PlayArgs {
                            onto: *onto,
                            payment: pay,
                            ..Default::default()
                        };
                        if probe.plan_play(player, id, args).is_ok() {
                            return true;
                        }
                    }
                }
            }
        }
        for inst in self.s.instances.values() {
            if inst.controller != player {
                continue;
            }
            for h in values::usable_abilities(self.def, inst) {
                let Trigger::Activated { speed, .. } = &h.ability.trigger else {
                    continue;
                };
                if *speed != Speed::Response {
                    continue;
                }
                let mut probe = Runner::new(self.def, self.s.trial_copy());
                if probe
                    .activate(player, inst.id, &h.ability.id, &[], &BTreeMap::new(), None)
                    .is_ok()
                {
                    return true;
                }
            }
        }
        false
    }
}
