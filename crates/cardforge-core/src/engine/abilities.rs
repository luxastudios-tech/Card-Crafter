//! Abilities in a match: finding triggered abilities in the event log,
//! choosing their targets, putting them on the stack and resolving it,
//! activated abilities, ongoing abilities and how long changes last.
//!
//! Order of play after every action (see [`Runner::settle`]): ongoing
//! abilities are recomputed, expired changes removed, state checks run,
//! new events are checked for triggers, win conditions are checked, and
//! then one thing happens: a target is chosen, a triggered ability is put
//! on the stack, or the top of the stack resolves. This repeats until
//! nothing is left, a player has to choose, or the match ends.

use super::conditions::{matches_memory, Ctx, Eval};
use super::effects::Exec;
use super::payment::PayInput;
use super::states::{is_stand_in, no_card};
use super::types::*;
use super::values::{self, HeldAbility};
use super::{rng, Runner};
use crate::effects::catalog;
use crate::setup::model::*;
use std::collections::BTreeMap;

/// Whether an ability does something for or asks something of its "you", so
/// that it means another thing for each player. "The Doom counter goes up"
/// and "every player loses 1 Health" don't.
fn is_about_you(a: &Ability) -> bool {
    fn steps(list: &[Step]) -> bool {
        list.iter().any(|s| {
            let own = match s {
                Step::Effect { effect, target, .. } => {
                    let to = target.as_deref().unwrap_or_else(|| {
                        catalog::builtin(effect).map_or(REF_THIS, |e| e.default_target())
                    });
                    to == REF_CONTROLLER || to == REF_TRIGGER_PLAYER
                }
                Step::May { .. } => true,
                Step::ChooseOne { chooser, .. } => *chooser == Chooser::Controller,
                _ => false,
            };
            own || s.inner().into_iter().any(steps)
        })
    }
    let target = |t: &TargetSpec| {
        let whose = match t.kind {
            TargetKind::Card => t.filter.owner,
            _ => t.player,
        };
        t.chooser == Chooser::Controller || matches!(whose, FilterOwner::Mine | FilterOwner::Ally)
    };
    a.targets.iter().any(target) || steps(&a.steps)
}

/// Resources to spend and how element costs are paid.
type CostPlan = (BTreeMap<String, i64>, Option<super::payment::ElementPlan>);

/// The decision step with this key, anywhere in the steps.
fn find_decision<'a>(list: &'a [Step], key: &str) -> Option<&'a Step> {
    list.iter().find_map(|s| match s {
        Step::May { key: k, .. } | Step::ChooseOne { key: k, .. } if k == key => Some(s),
        _ => s.inner().into_iter().find_map(|l| find_decision(l, key)),
    })
}

/// Whether steps hold a "you may" or "choose one" inside "if", "for each"
/// or a coin flip: one asked while the ability resolves.
fn asks_while_resolving(steps: &[Step], nested: bool) -> bool {
    steps.iter().any(|s| {
        let (asks, nested) = match s {
            Step::May { .. } | Step::ChooseOne { .. } => (nested, nested),
            Step::Repeat { ask, .. } => (*ask, true),
            // Steps done later ask when they are done.
            Step::Later { .. } => return false,
            Step::Remember { what, .. } => (what.is_picked(), true),
            Step::MoveOnBoard { chooser, .. } => (*chooser != Chooser::Random, true),
            Step::Bid { .. } | Step::Vote { .. } | Step::SecretPick { .. } => (true, true),
            _ => (false, true),
        };
        asks || s
            .inner()
            .into_iter()
            .any(|l| asks_while_resolving(l, nested))
    })
}

/// Whether steps hold a "Move cards" whose controller puts them in order.
fn orders_cards(steps: &[Step]) -> bool {
    steps.iter().any(|s| match s {
        Step::Effect { effect, params, .. } => {
            effect == "cardforge.move"
                && params.get("order").and_then(|v| v.as_str()) == Some("chooser")
        }
        Step::Later { .. } => false,
        _ => s.inner().into_iter().any(orders_cards),
    })
}

/// Whether steps hold some to do later.
fn schedules(steps: &[Step]) -> bool {
    steps
        .iter()
        .any(|s| matches!(s, Step::Later { .. }) || s.inner().into_iter().any(schedules))
}

/// What an ongoing ability changes, in the order they are worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OngoingKind {
    /// Who controls cards.
    Control,
    /// Which keywords cards have.
    Keywords,
    Other,
}

fn ongoing_kind(steps: &[Step]) -> OngoingKind {
    steps
        .iter()
        .map(|s| match s {
            Step::Effect { effect, .. } => match effect.as_str() {
                "cardforge.gain-control" => OngoingKind::Control,
                "cardforge.add-keyword" | "cardforge.remove-keyword" => OngoingKind::Keywords,
                _ => OngoingKind::Other,
            },
            _ => s
                .inner()
                .into_iter()
                .map(ongoing_kind)
                .min()
                .unwrap_or(OngoingKind::Other),
        })
        .min()
        .unwrap_or(OngoingKind::Other)
}

/// Most abilities that may resolve because of one command, as a guard
/// against abilities that keep triggering each other.
pub const MAX_RESOLUTIONS: usize = 200;

/// How many times ongoing abilities are looked for again, after keywords
/// they give bring new ones.
const ONGOING_PASSES: usize = 4;

impl Runner<'_> {
    pub(crate) fn next_entry_id(&mut self) -> u32 {
        self.s.next_id += 1;
        self.s.next_id as u32
    }

    pub(crate) fn next_modifier_id(&mut self) -> u64 {
        self.s.next_id += 1;
        self.s.next_id
    }

    /// Run everything that follows from the last action. Stops when nothing
    /// is left to do, a player must choose, or the match is over.
    pub(crate) fn settle(&mut self) {
        loop {
            if self.s.status != Status::Playing {
                return;
            }
            self.tidy_board();
            self.refresh_ongoing();
            self.expire_while_source();
            self.sync_control();
            self.state_checks();
            // Where cards stand may change what others get.
            if self.tidy_board() {
                self.refresh_ongoing();
            }
            self.note_arrivals();
            self.refill_markets();
            self.collect_triggers();
            self.remove_vanished_tokens();
            self.win_conditions();
            self.finish_if_decided();
            if self.s.status == Status::Playing && self.boss_phases() {
                continue;
            }
            if self.s.status != Status::Playing
                || self.s.choice.is_some()
                || self.s.priority.is_some()
            {
                return;
            }
            if self.s.building.is_some() {
                self.continue_building();
                continue;
            }
            if !self.s.pending_triggers.is_empty() {
                if self.ask_trigger_order() {
                    return;
                }
                let e = self.s.pending_triggers.remove(0);
                self.s.building = Some(e);
                continue;
            }
            if !self.s.stack.is_empty() && !self.ready_to_resolve() {
                if self.s.priority.is_some() {
                    return;
                }
                continue;
            }
            if let Some(e) = self.s.stack.pop() {
                // Something resolves while moving on from a phase (a
                // response made in its end-of-phase window): offer that
                // window again afterwards, so the response can be answered.
                if self.s.resume.is_some() {
                    self.s.phase_window = None;
                }
                if self.resolved >= MAX_RESOLUTIONS {
                    self.s.stack.clear();
                    self.s.pending_triggers.clear();
                    self.note(format!(
                        "Stopped after {MAX_RESOLUTIONS} abilities resolved in one action; the rest were removed. Check for abilities that keep triggering each other."
                    ));
                    continue;
                }
                self.resolved += 1;
                self.stack_base = self.stack_base.min(self.s.stack.len());
                self.resolve(e);
                continue;
            }
            if self.s.next_turn.is_none() && self.s.goto.is_none() && self.s.fight.is_some() {
                if self.go_on_fighting() {
                    continue;
                }
                return;
            }
            if self.s.fight.take().is_some() {
                self.note("The turn moves on, so the attack ends.");
            }
            if let Some(g) = self.s.goto.take() {
                if g.turn == self.s.turn && self.s.next_turn.is_none() {
                    let what = match g.phase {
                        Some(i) => self.def.phase_name(&self.def.phase_ids()[i]),
                        None => "the end of the turn".into(),
                    };
                    self.note(format!("The turn moves on to {what}."));
                    if let Err(err) = self.skip_to(g.phase) {
                        self.note(format!("The turn could not move on: {err}."));
                    }
                }
                continue;
            }
            if let Some(p) = self.s.next_turn.take() {
                self.start_turn(p);
                continue;
            }
            if self.go_on_secretly() {
                continue;
            }
            if self.s.secret.is_some() {
                return;
            }
            if self.run_resume() || self.pass_lost_turn() {
                continue;
            }
            return;
        }
    }

    // ------------------------------------------------------------ triggers

    /// Whether a card's abilities work where it is now.
    pub(crate) fn works_in(&self, inst: &CardInstance, zone: &Option<String>) -> bool {
        match zone {
            _ if super::is_boon(&self.s, inst) => true,
            Some(z) => self.s.zones[inst.zone].zone_id == *z,
            None => self.is_play_zone(inst.zone),
        }
    }

    pub(crate) fn source_matches(
        &self,
        holder: &CardInstance,
        f: &SourceFilter,
        card: InstanceId,
    ) -> bool {
        let Some(x) = self.s.instances.get(&card) else {
            return false;
        };
        let who = match f.who {
            // It belongs to nobody yet.
            SourceWho::Mine | SourceWho::Opponents | SourceWho::Allies | SourceWho::Team
                if x.common =>
            {
                false
            }
            // For a state, "you" is the player the event is about.
            _ if is_stand_in(holder) => x.controller == holder.controller,
            SourceWho::This => x.id == holder.id,
            SourceWho::Mine => x.controller == holder.controller,
            SourceWho::Opponents => !self.def.allied(x.controller, holder.controller),
            SourceWho::Allies => {
                x.controller != holder.controller
                    && self.def.allied(x.controller, holder.controller)
            }
            SourceWho::Team => self.def.allied(x.controller, holder.controller),
            SourceWho::Any => true,
        };
        let Some(c) = self.def.cards.get(&x.card_id) else {
            return false;
        };
        who && f.card_type_id.as_ref().is_none_or(|t| c.card_type_id == *t)
            && f.element_id
                .as_ref()
                .is_none_or(|e| values::elements(self.def, x).contains(e))
            && f.keyword_id
                .as_ref()
                .is_none_or(|k| values::has_keyword(self.def, x, k))
            && f.tag
                .as_ref()
                .is_none_or(|t| values::has_tag(self.def, x, t.trim()))
            && f.memory
                .as_ref()
                .is_none_or(|m| matches_memory(self.def, holder, m, x))
    }

    fn whose(&self, holder: &CardInstance, w: Owner, player: usize) -> bool {
        match w {
            _ if is_stand_in(holder) => player == holder.controller,
            w => self.def.is_who(w, holder.controller, player),
        }
    }

    /// Like `whose`, for a turn: a turn a team has together is each
    /// member's.
    fn whose_turn(&self, holder: &CardInstance, w: Owner, player: usize) -> bool {
        let player = super::teams::turn_seen_by(self.def, player, holder.controller);
        self.whose(holder, w, player)
    }

    /// Which triggered abilities an event sets off: (holder, ability, card
    /// the event is about, player it is about).
    fn triggers_for(
        &self,
        e: &Event,
    ) -> Vec<(CardInstance, HeldAbility, Option<InstanceId>, Option<usize>)> {
        let mut out = vec![];
        for holder in self.s.instances.values() {
            // Most cards have nothing that this event sets off: skip them
            // without copying their abilities.
            if !values::any_ability(self.def, holder, |a| {
                self.trigger_about(holder, a, e).is_some()
            }) {
                continue;
            }
            for h in values::abilities(self.def, holder) {
                if let Some((card, player)) = self.trigger_about(holder, &h.ability, e) {
                    out.push((holder.clone(), h, card, player));
                }
            }
        }
        if self.has_states() {
            let n = self.s.players.len();
            for (mut holder, h) in self.state_abilities() {
                // "You" is the one player the event is about. A turn that a
                // team has together is about each member, for an ability that
                // is about "you" at all.
                let turn = matches!(
                    e,
                    Event::TurnStarted { .. }
                        | Event::TurnEnded { .. }
                        | Event::PhaseStarted { .. }
                );
                let most = if turn && is_about_you(&h.ability) {
                    n
                } else {
                    1
                };
                let about = (0..n)
                    .map(|k| (self.s.active_player + k) % n)
                    .filter(|p| self.s.players[*p].outcome.is_none())
                    .filter_map(|p| {
                        holder.controller = p;
                        let (card, player) = self.trigger_about(&holder, &h.ability, e)?;
                        let player = if turn { Some(p) } else { player };
                        Some((holder.clone(), h.clone(), card, player))
                    })
                    .take(most);
                out.extend(about);
            }
        }
        for (holder, h) in self.boss_abilities() {
            if let Some((card, player)) = self.trigger_about(&holder, &h.ability, e) {
                out.push((holder, h, card, player));
            }
        }
        out
    }

    /// Whether `t` on `holder` triggers on `e`, and then which card and
    /// player the event is about.
    fn trigger_about(
        &self,
        holder: &CardInstance,
        a: &Ability,
        e: &Event,
    ) -> Option<(Option<InstanceId>, Option<usize>)> {
        let t = &a.trigger;
        let mut about: Option<(Option<InstanceId>, Option<usize>)> = None;
        match (t, e) {
            (
                Trigger::Played { source },
                Event::CardPlayed {
                    instance: Some(i),
                    player,
                    ..
                },
            ) => {
                if self.source_matches(holder, source, *i) {
                    about = Some((Some(*i), Some(*player)));
                }
            }
            // A token is made straight into its zone: it is not moved there
            // or played from a hand, but it does enter play. Its own "when
            // played" abilities go off (so "enters tapped" works on tokens),
            // and so does anything watching for cards entering that zone.
            // Other cards' "when a card is played" do not: making a token
            // is not playing a card.
            (
                Trigger::Played { source },
                Event::TokenCreated {
                    instance: Some(i),
                    player,
                    ..
                },
            ) => {
                if source.who == SourceWho::This && self.source_matches(holder, source, *i) {
                    about = Some((Some(*i), Some(*player)));
                }
            }
            (
                Trigger::EntersZone { zone, source },
                Event::TokenCreated {
                    instance: Some(i),
                    to,
                    ..
                },
            ) => {
                if zone.as_ref().is_none_or(|z| *z == to.zone)
                    && self.source_matches(holder, source, *i)
                {
                    about = Some((Some(*i), self.s.instances.get(i).map(|x| x.controller)));
                }
            }
            (
                Trigger::EntersZone { zone, source },
                Event::CardMoved {
                    instance: Some(i),
                    from,
                    to,
                    cause,
                    ..
                },
            ) => {
                if *cause != MoveCause::Setup
                    && from != to
                    && zone.as_ref().is_none_or(|z| *z == to.zone)
                    && self.source_matches(holder, source, *i)
                {
                    about = Some((Some(*i), self.s.instances.get(i).map(|x| x.controller)));
                }
            }
            (
                Trigger::LeavesZone { zone, source },
                Event::CardMoved {
                    instance: Some(i),
                    from,
                    to,
                    cause,
                    ..
                },
            ) => {
                if *cause != MoveCause::Setup
                    && from != to
                    && zone.as_ref().is_none_or(|z| *z == from.zone)
                    && self.source_matches(holder, source, *i)
                {
                    about = Some((Some(*i), self.s.instances.get(i).map(|x| x.controller)));
                }
            }
            (
                Trigger::Bought { source },
                Event::CardBought {
                    instance: Some(i),
                    player,
                    ..
                },
            ) => {
                if self.source_matches(holder, source, *i) {
                    about = Some((Some(*i), Some(*player)));
                }
            }
            (
                Trigger::Drawn { source },
                Event::CardMoved {
                    instance: Some(i),
                    cause,
                    from,
                    to,
                    ..
                },
            ) => {
                let drawn = *cause != MoveCause::Setup
                    && from.zone == self.def.deck_zone
                    && to.zone == self.def.hand_zone;
                if drawn && self.source_matches(holder, source, *i) {
                    about = Some((Some(*i), to.owner));
                }
            }
            (
                Trigger::Destroyed { source },
                Event::CardMoved {
                    instance: Some(i),
                    from,
                    to,
                    ..
                },
            ) => {
                let role = |z: &ZoneRef| self.def.zone(&z.zone).map(|x| x.role);
                if role(from) == Some(ZoneRole::Play)
                    && role(to) == Some(ZoneRole::Discard)
                    && self.source_matches(holder, source, *i)
                {
                    about = Some((Some(*i), from.owner));
                }
            }
            (
                Trigger::TurnedFaceUp { source },
                Event::CardStateChanged {
                    instance: Some(i),
                    state: CardStateKind::FaceDown,
                    value: false,
                    ..
                },
            ) => {
                if self.source_matches(holder, source, *i) {
                    about = Some((Some(*i), self.s.instances.get(i).map(|x| x.controller)));
                }
            }
            (
                Trigger::Flipped { source, to_back },
                Event::CardStateChanged {
                    instance: Some(i),
                    state: CardStateKind::Flipped,
                    value,
                    ..
                },
            ) => {
                if to_back.is_none_or(|b| b == *value) && self.source_matches(holder, source, *i) {
                    about = Some((Some(*i), self.s.instances.get(i).map(|x| x.controller)));
                }
            }
            (Trigger::TurnStarts { whose }, Event::TurnStarted { player, .. })
            | (Trigger::TurnEnds { whose }, Event::TurnEnded { player, .. }) => {
                if self.whose_turn(holder, *whose, *player) {
                    about = Some((None, Some(*player)));
                }
            }
            (Trigger::PhaseStarts { phase, whose }, Event::PhaseStarted { player, phase: p }) => {
                if phase == p && self.whose_turn(holder, *whose, *player) {
                    about = Some((None, Some(*player)));
                }
            }
            (
                Trigger::ValueChanged { field, source },
                Event::ValueChanged {
                    instance: Some(i),
                    field: f,
                    ..
                },
            ) => {
                if field == f && self.source_matches(holder, source, *i) {
                    about = Some((Some(*i), self.s.instances.get(i).map(|x| x.controller)));
                }
            }
            (
                Trigger::CounterChanged {
                    name,
                    added,
                    source,
                },
                Event::CounterChanged {
                    instance: Some(i),
                    name: n,
                    from,
                    to,
                    ..
                },
            ) => {
                let fits = (name.is_empty() || name == n)
                    && added.is_none_or(|a| a == (to > from))
                    && self.source_matches(holder, source, *i);
                if fits {
                    about = Some((Some(*i), self.s.instances.get(i).map(|x| x.controller)));
                }
            }
            (
                Trigger::DealsDamage { source, to },
                Event::Damaged {
                    source: Some(src),
                    instance,
                    player,
                    ..
                },
            ) => {
                let kind_fits = match to {
                    DamageTo::Any => true,
                    DamageTo::Cards => instance.is_some(),
                    DamageTo::Players => player.is_some(),
                };
                if kind_fits && self.source_matches(holder, source, *src) {
                    let who = player.or_else(|| {
                        instance
                            .and_then(|i| self.s.instances.get(&i))
                            .map(|x| x.controller)
                    });
                    about = Some((*instance, who));
                }
            }
            (
                Trigger::Damaged { source },
                Event::Damaged {
                    source: src,
                    instance: Some(i),
                    ..
                },
            ) => {
                if self.source_matches(holder, source, *i) {
                    let who = src
                        .and_then(|s| self.s.instances.get(&s))
                        .map(|x| x.controller);
                    about = Some((*src, who));
                }
            }
            (
                Trigger::Attacks { source },
                Event::Attacked {
                    attacker,
                    target,
                    target_player,
                    ..
                },
            ) => {
                if self.source_matches(holder, source, *attacker) {
                    let who = target_player.or_else(|| {
                        target
                            .and_then(|i| self.s.instances.get(&i))
                            .map(|x| x.controller)
                    });
                    about = Some((*target, who));
                }
            }
            (
                Trigger::MovedOnBoard { source },
                Event::CardPlaced {
                    instance: Some(i),
                    from: Some(_),
                    ..
                },
            ) => {
                if self.source_matches(holder, source, *i) {
                    let who = self.s.instances.get(i).map(|x| x.controller);
                    about = Some((Some(*i), who));
                }
            }
            (
                Trigger::Blocks { source },
                Event::Blocked {
                    attacker, blocker, ..
                },
            ) => {
                if self.source_matches(holder, source, *blocker) {
                    let who = self.s.instances.get(attacker).map(|x| x.controller);
                    about = Some((Some(*attacker), who));
                }
            }
            (
                Trigger::Blocked { source },
                Event::Blocked {
                    attacker, blocker, ..
                },
            ) => {
                if self.source_matches(holder, source, *attacker) {
                    let who = self.s.instances.get(blocker).map(|x| x.controller);
                    about = Some((Some(*blocker), who));
                }
            }
            (
                Trigger::ResourceChanged { resource_id, whose },
                Event::ResourceChanged {
                    player, resource, ..
                },
            ) if resource_id == resource => {
                about = (self.def)
                    .owners_of(resource, *player, self.s.players.len())
                    .into_iter()
                    .find(|p| self.whose(holder, *whose, *p))
                    .map(|p| (None, Some(p)));
            }
            (
                Trigger::StateChanged {
                    state,
                    value,
                    reaches,
                },
                Event::StateChanged { state: s, from, to },
            ) => {
                let d = super::states::find(self.def, s)?;
                let fits = state == s
                    && value.as_ref().is_none_or(|v| d.position(v) == Some(*to))
                    && reaches.is_none_or(|n| from < &n && to >= &n);
                if fits {
                    about = Some((None, Some(self.s.active_player)));
                }
            }
            _ => {}
        }
        let (card, player) = about?;
        if no_card(holder) {
            return Some((card, player));
        }
        // A card's abilities about itself work wherever it is; the rest
        // only while it is in a play zone (or the zone the ability names,
        // such as a leader zone).
        let about_itself = t.source().is_some_and(|s| s.who == SourceWho::This);
        if !about_itself && !self.works_in(holder, &a.works_in) {
            return None;
        }
        Some((card, player))
    }

    fn limit_key(inst: &CardInstance, a: &Ability) -> Option<String> {
        let l = a.limit.as_ref()?;
        let per = match l.per {
            LimitPer::Turn => "turn",
            LimitPer::Game => "game",
        };
        Some(if l.by_name || no_card(inst) {
            format!("{per}:{}/{}", inst.card_id, a.id)
        } else {
            format!("{per}:#{}/{}", inst.id, a.id)
        })
    }

    /// Why an ability with a use limit can't be used again, if it can't.
    pub(crate) fn limit_reached(
        &self,
        player: usize,
        inst: &CardInstance,
        a: &Ability,
    ) -> Option<String> {
        let (l, key) = (a.limit.as_ref()?, Self::limit_key(inst, a)?);
        let used = self.s.players[player].uses.get(&key).copied().unwrap_or(0);
        (used >= l.count.max(1)).then(|| {
            let times = match l.count.max(1) {
                1 => "once".to_string(),
                2 => "twice".to_string(),
                n => format!("{n} times"),
            };
            let per = match l.per {
                LimitPer::Turn => "per turn",
                LimitPer::Game => "per game",
            };
            let copies = if l.by_name {
                " for all copies of the card"
            } else {
                ""
            };
            format!("it can only be used {times} {per}{copies}")
        })
    }

    fn count_use(&mut self, player: usize, inst: &CardInstance, a: &Ability) {
        if let Some(key) = Self::limit_key(inst, a) {
            *self.s.players[player].uses.entry(key).or_insert(0) += 1;
        }
    }

    /// Check new log entries for triggered abilities and queue them, the
    /// active player's first (so the other players' resolve first).
    fn collect_triggers(&mut self) {
        let mut found: Vec<StackEntry> = vec![];
        while self.s.scanned < self.s.log.len() {
            let event = self.s.log[self.s.scanned].event.clone();
            self.s.scanned += 1;
            let amount = match &event {
                Event::Damaged { amount, .. } => Some(*amount),
                _ => None,
            };
            self.due_later(&event, &mut found);
            for (holder, h, card, player) in self.triggers_for(&event) {
                let controller = holder.controller;
                let source = (!no_card(&holder)).then_some(holder.id);
                if let Some(c) = &h.ability.condition {
                    let ctx = Ctx {
                        controller,
                        this: source,
                        trigger: card,
                        ..Default::default()
                    };
                    let eval = Eval {
                        def: self.def,
                        s: &self.s,
                        ctx,
                        lua: Some(&self.lua),
                    };
                    let (mut p, mut f, mut n) = (BTreeMap::new(), vec![], vec![]);
                    if !eval.eval(c, &mut p, &mut f, &mut n) {
                        continue;
                    }
                }
                if self
                    .limit_reached(controller, &holder, &h.ability)
                    .is_some()
                {
                    continue;
                }
                self.count_use(controller, &holder, &h.ability);
                let id = self.next_entry_id();
                found.push(StackEntry {
                    id,
                    controller,
                    source,
                    origin: h.origin,
                    ability: h.ability,
                    params: h.params,
                    trigger_card: card,
                    trigger_player: player,
                    trigger_amount: amount,
                    targets: BTreeMap::new(),
                    after_play: None,
                    decisions: BTreeMap::new(),
                    responds_to: None,
                    answered: false,
                    results: BTreeMap::new(),
                    secrets: BTreeMap::new(),
                });
            }
        }
        let n = self.s.players.len().max(1);
        let active = self.s.active_player;
        found.sort_by_key(|e| (e.controller + n - active) % n);
        self.s.pending_triggers.extend(found);
    }

    // ------------------------------------------------------------ targets

    pub(crate) fn opponent_of(&self, p: usize) -> usize {
        let n = self.s.players.len();
        (1..n)
            .map(|k| (p + k) % n)
            .find(|q| self.s.players[*q].outcome.is_none() && !self.def.allied(p, *q))
            .unwrap_or(p)
    }

    /// What a target spec may pick right now.
    fn candidates(&self, e: &StackEntry, spec: &TargetSpec) -> Vec<TargetValue> {
        if spec.block && !self.def.rules.combat.blocking {
            // Blocking is turned off: nothing may block.
            return vec![];
        }
        // Cards that can't block are never offered as blockers.
        // An attacker that "can't be blocked" (except by cards with a
        // keyword, such as Flying) narrows the blockers too.
        let attacker = e
            .source
            .filter(|_| spec.block)
            .and_then(|s| self.s.instances.get(&s));
        let may_block = |i: &CardInstance| {
            if !spec.block {
                return true;
            }
            if values::restricted(i, Restriction::Block) {
                return false;
            }
            attacker.is_none_or(|a| !super::fight::evades(self.def, a, i))
        };
        let combat_choice = (spec.block || e.ability.combat.is_some())
            && !self.def.rules.combat.untargetable_stops_attacks;
        let eval = Eval {
            def: self.def,
            s: &self.s,
            ctx: Ctx {
                controller: e.controller,
                this: e.source,
                trigger: e.trigger_card,
                targets: Some(&e.targets),
                ..Default::default()
            },
            lua: Some(&self.lua),
        };
        match spec.kind {
            TargetKind::Card => self
                .s
                .instances
                .values()
                .filter(|i| may_block(i) && eval.matches(i, &spec.filter))
                // "All that match" is not targeting, so protection from
                // being targeted does not stop it.
                // Nor are an attack's and a block's choices, unless the
                // combat rules say "can't be targeted" stops attacks too.
                .filter(|i| {
                    spec.chooser == Chooser::All
                        || combat_choice
                        || !values::protected(
                            self.def,
                            i,
                            Protection::Untargetable,
                            Some(e.controller),
                        )
                })
                .map(|i| TargetValue::Card { instance: i.id })
                .collect(),
            TargetKind::Player => (0..self.s.players.len())
                .filter(|p| {
                    self.s.players[*p].outcome.is_none() && eval.player_matches(*p, spec.player)
                })
                .map(|player| TargetValue::Player { player })
                .collect(),
        }
    }

    /// Choose the next target group of the entry being built, or put it on
    /// the stack when all are chosen.
    fn continue_building(&mut self) {
        let Some(mut e) = self.s.building.take() else {
            return;
        };
        let specs = e.ability.targets.clone();
        for spec in &specs {
            if e.targets.contains_key(&spec.key) {
                continue;
            }
            let options = self.candidates(&e, spec);
            if (options.len() as u32) < spec.count.min {
                self.fizzle(&e, "there are not enough targets");
                return;
            }
            let max = (spec.count.max as usize).min(options.len());
            let picked = match spec.chooser {
                Chooser::All => options,
                Chooser::Random => {
                    let mut o = options;
                    rng::shuffle(&mut self.s.rng, &mut o);
                    o.truncate(max);
                    o
                }
                Chooser::Controller | Chooser::Opponent
                    if options.len() as u32 <= spec.count.min || max == 0 =>
                {
                    options.into_iter().take(max).collect()
                }
                Chooser::Controller | Chooser::Opponent => {
                    let player = if spec.chooser == Chooser::Controller {
                        e.controller
                    } else {
                        self.opponent_of(e.controller)
                    };
                    let prompt = if spec.prompt.is_empty() {
                        format!("Choose targets for {}", self.ability_name(&e))
                    } else {
                        spec.prompt.clone()
                    };
                    self.s.choice = Some(PendingChoice {
                        player,
                        prompt: prompt.clone(),
                        options,
                        min: spec.count.min,
                        max: max as u32,
                        key: spec.key.clone(),
                        labels: vec![],
                        see: spec.see,
                        secret: false,
                        spaces: vec![],
                    });
                    self.s.building = Some(e);
                    self.emit(Event::ChoiceRequested { player, prompt });
                    return;
                }
            };
            e.targets.insert(spec.key.clone(), picked);
        }
        // Then the "you may" and "choose one" decisions, in order.
        let steps = e.ability.steps.clone();
        while let Some(step) = next_decision(&steps, &e.decisions) {
            let name = self.ability_name(&e);
            match step {
                Step::May {
                    key, prompt, cost, ..
                } => {
                    let words = self.ability_cost_words(cost);
                    if !cost.is_empty() {
                        if let Err(why) = self.plan_ability_cost(&e, cost) {
                            self.note(format!(
                                "{name}: {} cannot be paid ({}), so the answer is no.",
                                words,
                                why.join("; ")
                            ));
                            e.decisions.insert(key.clone(), 1);
                            continue;
                        }
                    }
                    let player = e.controller;
                    let prompt = if !prompt.is_empty() {
                        prompt.clone()
                    } else if cost.is_empty() {
                        format!("{name}: do you want to use it?")
                    } else {
                        format!("{name}: pay {words}?")
                    };
                    let yes = if cost.is_empty() {
                        "Yes".to_string()
                    } else {
                        format!("Pay {words}")
                    };
                    self.ask_decision(e, player, prompt, key.clone(), vec![yes, "No".into()]);
                    return;
                }
                Step::ChooseOne {
                    key,
                    prompt,
                    chooser,
                    options,
                } => {
                    let labels: Vec<String> = options.iter().map(|o| o.label.clone()).collect();
                    if *chooser == Chooser::Random || labels.len() < 2 {
                        let i = rng::below(&mut self.s.rng, labels.len().max(1) as u64) as usize;
                        if let Some(l) = labels.get(i) {
                            self.note(format!("{name}: \"{l}\" was chosen at random."));
                        }
                        e.decisions.insert(key.clone(), i);
                        continue;
                    }
                    let player = if *chooser == Chooser::Opponent {
                        self.opponent_of(e.controller)
                    } else {
                        e.controller
                    };
                    let prompt = if prompt.is_empty() {
                        format!("{name}: choose one")
                    } else {
                        prompt.clone()
                    };
                    self.ask_decision(e, player, prompt, key.clone(), labels);
                    return;
                }
                _ => break,
            }
        }
        // Then, for "one of this card's elements", which element when the
        // card has several.
        for of in element_refs(&e.ability.steps) {
            let key = element_decision_key(&of);
            if of == REF_EACH || e.decisions.contains_key(&key) {
                continue;
            }
            let card = match of.as_str() {
                REF_THIS => e.source,
                REF_TRIGGER => e.trigger_card,
                k => e.targets.get(k).and_then(|t| {
                    t.iter().find_map(|t| match t {
                        TargetValue::Card { instance } => Some(*instance),
                        TargetValue::Player { .. } => None,
                    })
                }),
            };
            let elements = card
                .and_then(|c| self.s.instances.get(&c))
                .map(|i| values::elements(self.def, i))
                .unwrap_or_default();
            if elements.len() < 2 {
                continue;
            }
            let labels = elements.iter().map(|x| self.def.element_name(x)).collect();
            let prompt = format!("{}: choose an element", self.ability_name(&e));
            let player = e.controller;
            self.ask_decision(e, player, prompt, key, labels);
            return;
        }
        // And for "an element the player picks from a list", which one.
        for list in crate::setup::ability::element_choices(&e.ability.steps) {
            let key = crate::setup::ability::element_choice_key(&list);
            if e.decisions.contains_key(&key) {
                continue;
            }
            if list.len() < 2 {
                e.decisions.insert(key, 0);
                continue;
            }
            let labels = list.iter().map(|x| self.def.pool_name(x)).collect();
            let prompt = format!("{}: choose an element", self.ability_name(&e));
            let player = e.controller;
            self.ask_decision(e, player, prompt, key, labels);
            return;
        }
        if !matches!(e.ability.trigger, Trigger::Activated { .. }) {
            let card_id = e
                .source
                .and_then(|s| self.s.instances.get(&s))
                .map(|i| i.card_id.clone());
            let ability = self.ability_name(&e);
            self.emit(Event::AbilityTriggered {
                source: e.source,
                card_id,
                controller: e.controller,
                ability,
            });
        }
        e.responds_to = self.respond_target();
        let attack = e.ability.combat.is_some().then(|| self.attack_events(&e));
        self.s.stack.push(e);
        for ev in attack.into_iter().flatten() {
            self.emit(ev);
        }
    }

    /// "Attacks" and "blocked" events for an attack ability going on the
    /// stack: the first target that is not a blocker is what it attacks.
    fn attack_events(&self, e: &StackEntry) -> Vec<Event> {
        let Some(attacker) = e.source.and_then(|s| self.s.instances.get(&s)) else {
            return vec![];
        };
        let mut target = None;
        let mut target_player = None;
        let mut blockers = vec![];
        for spec in &e.ability.targets {
            for t in e.targets.get(&spec.key).into_iter().flatten() {
                match (spec.block, t) {
                    (true, TargetValue::Card { instance }) => blockers.push(*instance),
                    (false, TargetValue::Card { instance })
                        if target.is_none() && target_player.is_none() =>
                    {
                        target = Some(*instance)
                    }
                    (false, TargetValue::Player { player })
                        if target.is_none() && target_player.is_none() =>
                    {
                        target_player = Some(*player)
                    }
                    _ => {}
                }
            }
        }
        let card_of = |id: InstanceId| self.s.instances.get(&id).map(|i| i.card_id.clone());
        let mut out = vec![Event::Attacked {
            attacker: attacker.id,
            card_id: Some(attacker.card_id.clone()),
            controller: e.controller,
            target,
            target_card_id: target.and_then(card_of),
            target_player,
        }];
        for b in blockers {
            out.push(Event::Blocked {
                attacker: attacker.id,
                attacker_card_id: Some(attacker.card_id.clone()),
                blocker: b,
                blocker_card_id: card_of(b),
            });
        }
        out
    }

    fn ask_decision(
        &mut self,
        e: StackEntry,
        player: usize,
        prompt: String,
        key: String,
        labels: Vec<String>,
    ) {
        self.s.choice = Some(PendingChoice {
            player,
            prompt: prompt.clone(),
            options: vec![],
            min: 1,
            max: 1,
            key,
            labels,
            see: false,
            secret: false,
            spaces: vec![],
        });
        self.s.building = Some(e);
        self.emit(Event::ChoiceRequested { player, prompt });
    }

    fn ability_cost_words(&self, cost: &AbilityCost) -> String {
        let mut parts: Vec<String> = cost
            .resources
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(r, n)| format!("{n} {}", self.def.resource_name(r)))
            .collect();
        let elements: Vec<(String, i64)> = cost
            .elements
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(e, n)| (e.clone(), *n))
            .collect();
        if !elements.is_empty() {
            parts.push(self.cost_words(&elements));
        }
        if cost.tap {
            parts.push("tap this card".into());
        }
        if parts.is_empty() {
            "nothing".into()
        } else {
            parts.join(", ")
        }
    }

    /// Check an optional ("you may") cost. Element costs are paid the way the
    /// ability's card pays them, without choosing cards.
    fn plan_ability_cost(
        &self,
        e: &StackEntry,
        cost: &AbilityCost,
    ) -> Result<CostPlan, Vec<String>> {
        let player = e.controller;
        let mut reasons = vec![];
        let mut resources = BTreeMap::new();
        for (r, n) in cost
            .resources
            .iter()
            .filter(|(r, n)| **n > 0 && self.def.uses_resource(r))
        {
            let have = self.s.players[player]
                .resources
                .get(r)
                .copied()
                .unwrap_or(0);
            let min = self.def.resource(r).map(|x| x.data.min_value).unwrap_or(0);
            if have - min < *n {
                reasons.push(format!(
                    "needs {n} {} (has {have})",
                    self.def.resource_name(r)
                ));
            }
            resources.insert(r.clone(), *n);
        }
        if cost.tap
            && e.source
                .and_then(|s| self.s.instances.get(&s))
                .is_none_or(|i| i.tapped)
        {
            reasons.push("the card is already tapped".into());
        }
        let elements: Vec<(String, i64)> = cost
            .elements
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(e, n)| (e.clone(), *n))
            .collect();
        let mut plan = None;
        if !elements.is_empty() {
            let card = e
                .source
                .and_then(|s| self.s.instances.get(&s))
                .and_then(|i| self.def.cards.get(&i.card_id).map(|c| (i.id, c)));
            match card {
                None => reasons.push("there is no card to pay an element cost with".into()),
                Some((id, c)) => {
                    let method = self.def.element_payment(c);
                    let none = BTreeMap::new();
                    let input = PayInput {
                        player,
                        card: id,
                        host: Some(id),
                        chosen: &[],
                        pool_split: &none,
                        planned_resources: &resources,
                    };
                    match self.plan_elements(&elements, &method, &input) {
                        Ok(p) => plan = Some(p),
                        Err(f) => reasons.extend(f),
                    }
                }
            }
        }
        if reasons.is_empty() {
            Ok((resources, plan))
        } else {
            Err(reasons)
        }
    }

    /// With "players order their triggers": when the next abilities waiting
    /// to go on the stack are several of one player's, that player picks the
    /// one to resolve last of them (it goes on the stack first). True when a
    /// choice was asked.
    fn ask_trigger_order(&mut self) -> bool {
        if !self.def.rules.turn.order_triggers {
            return false;
        }
        let Some(player) = self.s.pending_triggers.first().map(|e| e.controller) else {
            return false;
        };
        let group: Vec<StackEntry> = self
            .s
            .pending_triggers
            .iter()
            .take_while(|e| e.controller == player)
            .cloned()
            .collect();
        let labels: Vec<String> = group
            .iter()
            .map(|e| {
                let card = e
                    .source
                    .and_then(|s| self.s.instances.get(&s))
                    .map(|i| self.def.card_name(&i.card_id));
                let name = self.ability_name(e);
                match card {
                    Some(c) if !name.contains(&c) => format!("{name} ({c})"),
                    _ => name,
                }
            })
            .collect();
        // Nothing to decide when they are all the same.
        if labels.len() < 2 || labels.iter().all(|l| *l == labels[0]) {
            return false;
        }
        let prompt = format!(
            "{} abilities triggered at once. Pick the one that resolves last of them (it goes on the stack first).",
            labels.len()
        );
        self.s.choice = Some(PendingChoice {
            player,
            prompt: prompt.clone(),
            options: vec![],
            min: 1,
            max: 1,
            key: super::ORDER_KEY.into(),
            labels,
            see: false,
            secret: false,
            spaces: vec![],
        });
        self.emit(Event::ChoiceRequested { player, prompt });
        true
    }

    pub(crate) fn ability_name(&self, e: &StackEntry) -> String {
        if !e.ability.name.is_empty() {
            return e.ability.name.clone();
        }
        match &e.origin {
            AbilityOrigin::Keyword { keyword } => self.def.keyword_name(keyword),
            AbilityOrigin::State { state } => super::states::name(self.def, state),
            AbilityOrigin::Boss { player } => format!("Player {}'s boss ability", player + 1),
            AbilityOrigin::Card | AbilityOrigin::CardType { .. } => e
                .source
                .and_then(|s| self.s.instances.get(&s))
                .map(|i| format!("{}'s ability", self.def.card_name(&i.card_id)))
                .unwrap_or_else(|| "an ability".into()),
        }
    }

    fn fizzle(&mut self, e: &StackEntry, reason: &str) {
        let card_id = e
            .source
            .and_then(|s| self.s.instances.get(&s))
            .map(|i| i.card_id.clone());
        let ability = self.ability_name(e);
        self.emit(Event::AbilityFizzled {
            source: e.source,
            card_id,
            ability,
            reason: reason.into(),
        });
    }

    /// The chooser ran out of time: answer the pending choice for them.
    pub(crate) fn time_out(&mut self, player: usize) -> Result<(), EngineError> {
        let Some(c) = self.s.choice.clone() else {
            // Out of time while picking attackers or blockers: as they are.
            if super::fight::waits_for(&self.s) == Some(player) {
                return self.fight_on(player);
            }
            return Err(EngineError::Invalid(
                "there is nothing to choose right now".into(),
            ));
        };
        if player != c.player && !self.s.developer_mode {
            return Err(EngineError::Invalid(format!(
                "Player {} has to make this choice",
                c.player + 1
            )));
        }
        let (picks, what) = if !c.labels.is_empty() {
            let may = c.labels.len() == 2 && c.labels[0] == "Yes" && c.labels[1] == "No";
            // Keep or mulligan; putting cards on the bottom afterwards uses
            // the same key, and is a pick like any other.
            let keep = c.key == super::MULLIGAN_KEY
                && self.s.mulligan.as_ref().is_some_and(|m| m.bottom_left == 0);
            // These options name cards the other players may not see.
            let secret = c.secret
                || c.key == super::MULLIGAN_KEY
                || c.key
                    .strip_prefix(super::RESOLVE_PREFIX)
                    .is_some_and(|k| k.starts_with("order:"));
            let no_bid = c
                .key
                .strip_prefix(super::RESOLVE_PREFIX)
                .is_some_and(|k| k.starts_with(super::contests::BID_KEY));
            let i = if keep || no_bid {
                0
            } else if may {
                1
            } else {
                super::rng::below(&mut self.s.rng, c.labels.len() as u64) as usize
            };
            let what = if keep {
                "kept their hand".to_string()
            } else if may || no_bid {
                "skipped it".to_string()
            } else if secret {
                "a random choice was made".to_string()
            } else {
                format!("\"{}\" was picked at random", c.labels[i])
            };
            (vec![i], what)
        } else if c.min == 0 || c.options.is_empty() {
            (vec![], "skipped it".to_string())
        } else {
            let mut all: Vec<usize> = (0..c.options.len()).collect();
            super::rng::shuffle(&mut self.s.rng, &mut all);
            all.truncate(c.min as usize);
            all.sort_unstable();
            (all, "a random choice was made".to_string())
        };
        self.note(format!(
            "Player {} ran out of time on \"{}\": {what}.",
            c.player + 1,
            c.prompt
        ));
        self.choose(c.player, &picks)
    }

    /// Answer the pending choice.
    pub(crate) fn choose(&mut self, player: usize, picks: &[usize]) -> Result<(), EngineError> {
        let Some(c) = self.s.choice.clone() else {
            return Err(EngineError::Invalid(
                "there is nothing to choose right now".into(),
            ));
        };
        if player != c.player && !self.s.developer_mode {
            return Err(EngineError::Invalid(format!(
                "Player {} has to make this choice",
                c.player + 1
            )));
        }
        if !c.labels.is_empty() {
            let [i] = picks else {
                return Err(EngineError::Invalid("choose exactly 1".into()));
            };
            let label = c
                .labels
                .get(*i)
                .ok_or_else(|| EngineError::Invalid(format!("there is no option {i}")))?
                .clone();
            self.s.choice = None;
            if c.key == super::MULLIGAN_KEY {
                let _ = label;
                self.answer_mulligan(*i);
                return Ok(());
            }
            if let Some(rest) = c.key.strip_prefix(super::REPLACE_PREFIX) {
                let mut parts = rest.split(':').filter_map(|x| x.parse::<usize>().ok());
                if let (Some(id), Some(from), Some(to)) = (parts.next(), parts.next(), parts.next())
                {
                    let id = id as InstanceId;
                    let fits = self.fitting_replacements(id, from, to);
                    if let Some(f) = fits.get(*i) {
                        let k = f.0;
                        if let Some(inst) = self.s.instances.get_mut(&id) {
                            inst.replace_pick = Some(k);
                        }
                        self.note(format!("Player {} chose: {label}.", c.player + 1));
                    }
                }
                return Ok(());
            }
            if let Some(k) = c.key.strip_prefix(super::RESOLVE_PREFIX) {
                if let Some(top) = self.s.stack.last_mut() {
                    top.decisions.insert(k.to_string(), *i);
                    if c.secret {
                        top.secrets
                            .insert(k.to_string(), (c.player, c.labels.len()));
                    }
                }
                return Ok(());
            }
            if c.key == super::ORDER_KEY {
                if *i < self.s.pending_triggers.len() {
                    let e = self.s.pending_triggers.remove(*i);
                    self.note(format!(
                        "Player {} puts {label} on the stack first.",
                        c.player + 1
                    ));
                    self.s.building = Some(e);
                }
                return Ok(());
            }
            let Some(mut b) = self.s.building.take() else {
                return Ok(());
            };
            let mut answer = *i;
            if let Some(Step::May { cost, .. }) = find_decision(&b.ability.steps, &c.key) {
                if answer == 0 && !cost.is_empty() {
                    let cost = cost.clone();
                    match self.plan_ability_cost(&b, &cost) {
                        Ok((resources, plan)) => {
                            for (r, n) in &resources {
                                let have = self.s.players[b.controller]
                                    .resources
                                    .get(r)
                                    .copied()
                                    .unwrap_or(0);
                                self.set_resource(b.controller, r, have - n);
                            }
                            if let Some(plan) = plan {
                                self.pay_elements(b.controller, &plan);
                            }
                            if let (true, Some(src)) = (cost.tap, b.source) {
                                self.set_card_state(src, CardStateKind::Tapped, true);
                            }
                        }
                        Err(why) => {
                            self.note(format!(
                                "The cost cannot be paid ({}), so the answer is no.",
                                why.join("; ")
                            ));
                            answer = 1;
                        }
                    }
                }
            }
            if answer == *i {
                self.note(format!("Player {} chose \"{label}\".", player + 1));
            }
            b.decisions.insert(c.key, answer);
            self.s.building = Some(b);
            return Ok(());
        }
        let n = picks.len() as u32;
        if n < c.min || n > c.max {
            return Err(EngineError::Invalid(if c.min == c.max {
                format!("choose exactly {}", c.min)
            } else {
                format!("choose from {} to {}", c.min, c.max)
            }));
        }
        let mut chosen = vec![];
        for i in picks {
            let v = *c
                .options
                .get(*i)
                .ok_or_else(|| EngineError::Invalid(format!("there is no option {i}")))?;
            if chosen.contains(&v) {
                return Err(EngineError::Invalid(
                    "the same option was chosen twice".into(),
                ));
            }
            chosen.push(v);
        }
        self.s.choice = None;
        if let Some(b) = self.s.building.as_mut() {
            b.targets.insert(c.key, chosen);
        }
        Ok(())
    }

    // ------------------------------------------------------------ resolving

    fn resolve(&mut self, mut e: StackEntry) {
        if let Some(zone) = &e.after_play {
            if let Some(i) = e.source.and_then(|s| self.s.instances.get(&s)) {
                if self.is_play_zone(i.zone) {
                    let (id, owner) = (i.id, i.owner);
                    if let Some(z) = self.zone_index(zone, Some(owner)) {
                        self.move_card(id, z, Position::Top, MoveCause::Effect);
                    }
                }
            }
            return;
        }
        // Chosen card targets that no longer qualify are dropped; "all"
        // targets are looked up again.
        let mut had = false;
        let mut left = false;
        for spec in e.ability.targets.clone() {
            if spec.chooser == Chooser::All {
                let now = self.candidates(&e, &spec);
                e.targets.insert(spec.key.clone(), now);
                continue;
            }
            let options = self.candidates(&e, &spec);
            if let Some(list) = e.targets.get_mut(&spec.key) {
                if !list.is_empty() && spec.count.min > 0 {
                    had = true;
                }
                list.retain(|t| options.contains(t));
                if !list.is_empty() {
                    left = true;
                }
            }
        }
        if had && !left {
            self.fizzle(&e, "its targets are no longer there");
            return;
        }
        let ex = Exec {
            controller: e.controller,
            source: e.source,
            trigger_card: e.trigger_card,
            trigger_player: e.trigger_player,
            trigger_amount: e.trigger_amount,
            targets: e.targets.clone(),
            params: e.params.clone(),
            each: None,
            ongoing: None,
            decisions: e.decisions.clone(),
            responds_to: e.responds_to,
            ability: Some(e.ability.id.clone()),
            path: String::new(),
        };
        let steps = e.ability.steps.clone();
        // A decision inside "if" or "for each" is asked when it is reached:
        // the match goes back to just before the ability resolved, the
        // player answers, and the ability resolves again with the answer
        // (the engine is deterministic, so the same things happen up to it).
        // Putting cards in order, and picking between several "instead"
        // changes on one card, are asked the same way.
        let asks = asks_while_resolving(&steps, false)
            || orders_cards(&steps)
            || self.s.instances.values().any(|i| {
                i.modifiers
                    .iter()
                    .filter(|m| matches!(m.kind, ModKind::Replace { .. }))
                    .count()
                    > 1
            });
        let before = asks.then(|| (self.s.clone(), self.events.len()));
        self.resolving = asks;
        self.last_excess = 0;
        self.results = e.results.clone();
        self.luck.clear();
        self.revealed.clear();
        self.repeat_budget = super::steps::REPEAT_BUDGET;
        self.scheduling = schedules(&steps).then(|| e.clone());
        self.exec_steps(&steps, &ex);
        self.resolving = false;
        self.scheduling = None;
        if let (Some(p), Some((state, events))) = (self.pause.take(), before) {
            self.s = state;
            self.events.truncate(events);
            let name = self.ability_name(&e);
            e.answered = true;
            // Shown on the way here, so everybody knows them now.
            e.secrets.retain(|k, _| !self.revealed.contains(k));
            self.s.stack.push(e);
            let mut prompt = format!("{name}: {}", p.prompt);
            if let Some(so_far) = self.luck_so_far() {
                prompt = format!("{prompt} (so far: {so_far})");
            }
            self.s.choice = Some(PendingChoice {
                player: p.player,
                prompt: prompt.clone(),
                options: vec![],
                min: 1,
                max: 1,
                key: format!("{}{}", super::RESOLVE_PREFIX, p.key),
                labels: p.labels,
                see: false,
                secret: p.secret,
                spaces: p.spaces,
            });
            self.emit(Event::ChoiceRequested {
                player: p.player,
                prompt,
            });
            return;
        }
        if e.ability.tap_after {
            let src = e
                .source
                .and_then(|s| self.s.instances.get(&s))
                .filter(|i| self.is_play_zone(i.zone) && !i.tapped)
                .map(|i| i.id);
            if let Some(src) = src {
                self.set_card_state(src, CardStateKind::Tapped, true);
            }
        }
        let card_id = e
            .source
            .and_then(|s| self.s.instances.get(&s))
            .map(|i| i.card_id.clone());
        let ability = self.ability_name(&e);
        self.emit(Event::AbilityResolved {
            source: e.source,
            card_id,
            controller: e.controller,
            ability,
        });
    }

    // ------------------------------------------------------------ activated

    pub(crate) fn activate(
        &mut self,
        player: usize,
        id: InstanceId,
        ability_id: &str,
        payment: &[InstanceId],
        pool_payment: &BTreeMap<String, i64>,
        x: Option<i64>,
    ) -> Result<(), EngineError> {
        let inst = self
            .s
            .instances
            .get(&id)
            .ok_or_else(|| EngineError::Invalid(format!("there is no card {id} in this match")))?
            .clone();
        if inst.controller != player || inst.common {
            return Err(EngineError::Invalid("you do not control this card".into()));
        }
        let held = values::usable_abilities(self.def, &inst)
            .into_iter()
            .find(|h| h.ability.id == ability_id);
        let Some(h) = held else {
            return Err(EngineError::Invalid("this card has no such ability".into()));
        };
        let Trigger::Activated {
            once_per_turn,
            zone,
            speed,
            ..
        } = &h.ability.trigger
        else {
            return Err(EngineError::Invalid(
                "this ability is not one a player uses".into(),
            ));
        };
        self.check_timing(player, *speed)?;
        let mut reasons = vec![];
        if !self.works_in(&inst, zone) {
            let place = zone
                .as_ref()
                .map(|z| self.def.zone_name(z))
                .unwrap_or_else(|| "play".into());
            reasons.push(format!("it can only be used while the card is in {place}"));
        }
        if h.ability.combat.is_some() && super::is_boon(&self.s, &inst) {
            reasons.push("an upgrade does not attack".into());
        }
        if *once_per_turn && inst.used_this_turn.iter().any(|u| u == ability_id) {
            reasons.push("it was already used this turn".into());
        }
        if let Some(why) = self.limit_reached(player, &inst, &h.ability) {
            reasons.push(why);
        }
        if h.ability.cost.tap && inst.tapped {
            reasons.push("it has to be tapped to use this, and it is already tapped".into());
        }
        let eval = Eval {
            def: self.def,
            s: &self.s,
            ctx: Ctx {
                controller: player,
                this: Some(id),
                ..Default::default()
            },
            lua: Some(&self.lua),
        };
        let (mut p, mut notes) = (BTreeMap::new(), vec![]);
        if let Some(c) = &h.ability.condition {
            let mut f = vec![];
            if !eval.eval(c, &mut p, &mut f, &mut notes) {
                reasons.push(f.join("; "));
            }
        }
        // "Pay X": the player's X joins the cost of its resource or element.
        let mut x_paid = None;
        let mut extra_elements: Vec<(String, i64)> = vec![];
        let mut cost_resources = h.ability.cost.resources.clone();
        if let Some(xc) = &h.ability.cost.x {
            let lo = xc.min.unwrap_or(0).clamp(0, MAX_X);
            let hi = xc.max.unwrap_or(MAX_X).clamp(lo, MAX_X);
            let v = x.unwrap_or(lo);
            if v < lo || v > hi {
                reasons.push(format!("X must be from {lo} to {hi}"));
            }
            let v = v.clamp(lo, hi);
            x_paid = Some(v);
            if v > 0 {
                if let Some(r) = &xc.resource_id {
                    *cost_resources.entry(r.clone()).or_insert(0) += v;
                } else if let Some(e) = &xc.element_id {
                    extra_elements.push((e.clone(), v));
                }
            }
        }
        if self.has_no_move(id, &h.ability) {
            reasons.push("there is no free space it can move to".into());
        }
        let mut resources = BTreeMap::new();
        for (r, n) in cost_resources
            .iter()
            .filter(|(r, _)| self.def.uses_resource(r))
        {
            let have = self.s.players[player]
                .resources
                .get(r)
                .copied()
                .unwrap_or(0);
            let min = self.def.resource(r).map(|x| x.data.min_value).unwrap_or(0);
            if have - min < *n {
                reasons.push(format!(
                    "needs {n} {} (has {have})",
                    self.def.resource_name(r)
                ));
            }
            resources.insert(r.clone(), *n);
        }
        let mut cost: Vec<(String, i64)> = h
            .ability
            .cost
            .elements
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(e, n)| (e.clone(), *n))
            .collect();
        for (e, n) in extra_elements {
            match cost.iter_mut().find(|(k, _)| *k == e) {
                Some(c) => c.1 += n,
                None => cost.push((e, n)),
            }
        }
        let card = self.def.cards.get(&inst.card_id).ok_or_else(|| {
            EngineError::Invalid("this card no longer exists in the project".into())
        })?;
        let method = self.def.element_payment(card);
        let input = PayInput {
            player,
            card: id,
            host: Some(id),
            chosen: payment,
            pool_split: pool_payment,
            planned_resources: &resources,
        };
        let plan = match self.plan_elements(&cost, &method, &input) {
            Ok(p) => Some(p),
            Err(f) => {
                reasons.push(format!("element cost: {}", f.join("; ")));
                None
            }
        };
        let entry = StackEntry {
            id: 0,
            controller: player,
            source: Some(id),
            origin: h.origin.clone(),
            ability: h.ability.clone(),
            params: h.params.clone(),
            trigger_card: None,
            trigger_player: Some(player),
            trigger_amount: None,
            targets: BTreeMap::new(),
            after_play: None,
            decisions: BTreeMap::new(),
            responds_to: None,
            answered: false,
            results: BTreeMap::new(),
            secrets: BTreeMap::new(),
        };
        for spec in &h.ability.targets {
            if spec.chooser != Chooser::All
                && (self.candidates(&entry, spec).len() as u32) < spec.count.min
            {
                reasons.push("there are not enough targets".into());
                break;
            }
        }
        if !reasons.is_empty() {
            return Err(EngineError::PlayRefused(reasons));
        }
        for n in notes {
            self.note(n);
        }
        if inst.face_down {
            // Used from face down (a trap): it is revealed first.
            self.set_card_state(id, CardStateKind::FaceDown, false);
        }
        for (r, n) in &resources {
            let have = self.s.players[player]
                .resources
                .get(r)
                .copied()
                .unwrap_or(0);
            self.set_resource(player, r, have - n);
        }
        if let Some(plan) = plan {
            self.pay_elements(player, &plan);
        }
        if h.ability.cost.tap {
            self.set_card_state(id, CardStateKind::Tapped, true);
        }
        if *once_per_turn {
            if let Some(i) = self.s.instances.get_mut(&id) {
                i.used_this_turn.push(ability_id.to_string());
            }
        }
        self.count_use(player, &inst, &h.ability);
        let card_id = Some(inst.card_id.clone());
        let name = if h.ability.name.is_empty() {
            format!("{}'s ability", self.def.card_name(&inst.card_id))
        } else {
            h.ability.name.clone()
        };
        self.emit(Event::AbilityActivated {
            source: Some(id),
            card_id,
            controller: player,
            ability: name,
        });
        let id = self.next_entry_id();
        let mut decisions = BTreeMap::new();
        if let Some(v) = x_paid {
            decisions.insert(X_DECISION.to_string(), v.max(0) as usize);
        }
        self.s.building = Some(StackEntry {
            id,
            decisions,
            ..entry
        });
        Ok(())
    }

    // ------------------------------------------------------------ ongoing and durations

    /// Remove every change from ongoing abilities and apply them again.
    fn refresh_ongoing(&mut self) {
        // Ongoing changes carry id 0: they are rebuilt every time, so the
        // state (and its hash) only changes when the board does.
        for i in self.s.instances.values_mut() {
            i.modifiers
                .retain(|m| !matches!(m.origin, ModOrigin::Ongoing { .. }));
        }
        for p in self.s.players.iter_mut() {
            p.cost_changes
                .retain(|m| !matches!(m.origin, ModOrigin::Ongoing { .. }));
            p.replacements
                .retain(|m| !matches!(m.origin, ModOrigin::Ongoing { .. }));
        }
        // Abilities that change who controls cards run first, with every
        // card back with the player it would be with without them, so "you
        // control all enemy Units" keeps the Units it took. Then the ones
        // that change keywords, so what the others see does not depend on
        // the order the cards came into the match in.
        let taken: Vec<(InstanceId, usize)> = self
            .s
            .instances
            .values_mut()
            .filter(|i| {
                !i.modifiers
                    .iter()
                    .any(|m| matches!(m.kind, ModKind::Control { .. }))
            })
            .filter_map(|i| {
                let base = i.control_base?;
                Some((i.id, std::mem::replace(&mut i.controller, base)))
            })
            .collect();
        let mut done = Default::default();
        self.ongoing_passes(OngoingKind::Control, &mut done);
        for (id, controller) in taken {
            if let Some(i) = self.s.instances.get_mut(&id) {
                i.controller = controller;
            }
        }
        self.ongoing_passes(OngoingKind::Keywords, &mut done);
        self.ongoing_passes(OngoingKind::Other, &mut done);
    }

    /// Run the ongoing abilities of one kind. A keyword given by an ongoing
    /// ability brings its own ongoing abilities: further passes run the ones
    /// not run yet, until no new ones appear (at most a few passes).
    fn ongoing_passes(
        &mut self,
        kind: OngoingKind,
        done: &mut std::collections::BTreeSet<(InstanceId, String, String)>,
    ) {
        for _ in 0..ONGOING_PASSES {
            let mut work = vec![];
            for holder in self.s.instances.values() {
                let fits = |a: &Ability| {
                    matches!(a.trigger, Trigger::Ongoing { .. })
                        && (kind == OngoingKind::Other || ongoing_kind(&a.steps) == kind)
                };
                if !values::any_ability(self.def, holder, fits) {
                    continue;
                }
                for h in values::abilities(self.def, holder) {
                    let Trigger::Ongoing { zone } = &h.ability.trigger else {
                        continue;
                    };
                    if !fits(&h.ability) || !self.works_in(holder, zone) {
                        continue;
                    }
                    let key = (
                        holder.id,
                        h.ability.id.clone(),
                        serde_json::to_string(&h.params).unwrap_or_default(),
                    );
                    if done.insert(key) {
                        work.push((Some(holder.id), holder.controller, h));
                    }
                }
            }
            if self.has_states() || !self.s.bosses.is_empty() {
                let list = self.state_abilities().into_iter();
                for (holder, h) in list.chain(self.boss_abilities()) {
                    let a = &h.ability;
                    let fits = matches!(a.trigger, Trigger::Ongoing { .. })
                        && (kind == OngoingKind::Other || ongoing_kind(&a.steps) == kind);
                    if fits && done.insert((holder.id, holder.card_id, a.id.clone())) {
                        work.push((None, holder.controller, h));
                    }
                }
            }
            if work.is_empty() {
                break;
            }
            self.run_ongoing(work);
        }
    }

    fn run_ongoing(&mut self, work: Vec<(Option<InstanceId>, usize, values::HeldAbility)>) {
        for (holder, controller, h) in work {
            let mut targets = BTreeMap::new();
            let entry = StackEntry {
                id: 0,
                controller,
                source: holder,
                origin: h.origin.clone(),
                ability: h.ability.clone(),
                params: h.params.clone(),
                trigger_card: None,
                trigger_player: None,
                trigger_amount: None,
                targets: BTreeMap::new(),
                after_play: None,
                decisions: BTreeMap::new(),
                responds_to: None,
                answered: false,
                results: BTreeMap::new(),
                secrets: BTreeMap::new(),
            };
            for spec in &h.ability.targets {
                targets.insert(spec.key.clone(), self.candidates(&entry, spec));
            }
            if let Some(c) = &h.ability.condition {
                let eval = Eval {
                    def: self.def,
                    s: &self.s,
                    ctx: Ctx {
                        controller,
                        this: holder,
                        targets: Some(&targets),
                        ..Default::default()
                    },
                    lua: Some(&self.lua),
                };
                let (mut p, mut f, mut n) = (BTreeMap::new(), vec![], vec![]);
                if !eval.eval(c, &mut p, &mut f, &mut n) {
                    continue;
                }
            }
            let ex = Exec {
                controller,
                source: holder,
                trigger_card: None,
                trigger_player: None,
                trigger_amount: None,
                targets,
                params: h.params.clone(),
                each: None,
                ongoing: Some(h.ability.id.clone()),
                decisions: BTreeMap::new(),
                responds_to: None,
                ability: None,
                path: String::new(),
            };
            self.exec_steps(&h.ability.steps, &ex);
        }
    }

    fn expire_while_source(&mut self) {
        let zones: BTreeMap<InstanceId, usize> =
            self.s.instances.values().map(|i| (i.id, i.zone)).collect();
        for i in self.s.instances.values_mut() {
            i.modifiers.retain(|m| match m.until {
                Until::WhileSourceIn { source, zone } => zones.get(&source) == Some(&zone),
                _ => true,
            });
        }
        for p in self.s.players.iter_mut() {
            p.cost_changes.retain(|m| match m.until {
                Until::WhileSourceIn { source, zone } => zones.get(&source) == Some(&zone),
                _ => true,
            });
            p.replacements.retain(|m| match m.until {
                Until::WhileSourceIn { source, zone } => zones.get(&source) == Some(&zone),
                _ => true,
            });
        }
    }

    /// Remove changes that last until the end of the phase being left.
    pub(crate) fn expire_phase(&mut self, phase: usize) {
        let turn = self.s.turn;
        for i in self.s.instances.values_mut() {
            i.modifiers.retain(|m| !matches!(m.until, Until::EndOfPhase { turn: t, phase: p } if t == turn && p == phase));
        }
        for pl in self.s.players.iter_mut() {
            pl.cost_changes.retain(|m| !matches!(m.until, Until::EndOfPhase { turn: t, phase: p } if t == turn && p == phase));
            pl.replacements.retain(|m| !matches!(m.until, Until::EndOfPhase { turn: t, phase: p } if t == turn && p == phase));
        }
    }

    /// At the end of a turn: remove "this turn" changes and count down
    /// changes that last some turns.
    pub(crate) fn expire_turn(&mut self) {
        let turn = self.s.turn;
        for i in self.s.instances.values_mut() {
            i.modifiers.retain_mut(|m| match &mut m.until {
                Until::EndOfTurn { turn: t } => *t > turn,
                Until::EndOfPhase { turn: t, .. } => *t > turn,
                Until::TurnEnds { remaining } => {
                    *remaining = remaining.saturating_sub(1);
                    *remaining > 0
                }
                _ => true,
            });
            i.used_this_turn.clear();
        }
        for p in self.s.players.iter_mut() {
            p.cost_changes.retain_mut(|m| match &mut m.until {
                Until::EndOfTurn { turn: t } => *t > turn,
                Until::EndOfPhase { turn: t, .. } => *t > turn,
                Until::TurnEnds { remaining } => {
                    *remaining = remaining.saturating_sub(1);
                    *remaining > 0
                }
                _ => true,
            });
            p.replacements.retain_mut(|m| match &mut m.until {
                Until::EndOfTurn { turn: t } => *t > turn,
                Until::EndOfPhase { turn: t, .. } => *t > turn,
                Until::TurnEnds { remaining } => {
                    *remaining = remaining.saturating_sub(1);
                    *remaining > 0
                }
                _ => true,
            });
        }
    }

    /// When a lasting change made now ends.
    pub(crate) fn until(&self, d: Duration, source: Option<InstanceId>) -> Until {
        match d {
            Duration::Permanent => Until::Permanent,
            Duration::EndOfTurn => Until::EndOfTurn { turn: self.s.turn },
            Duration::EndOfPhase => Until::EndOfPhase {
                turn: self.s.turn,
                phase: self.s.phase,
            },
            Duration::Turns { turns } => Until::TurnEnds {
                remaining: turns.max(1),
            },
            Duration::WhileSourceInZone => match source.and_then(|s| self.s.instances.get(&s)) {
                Some(i) => Until::WhileSourceIn {
                    source: i.id,
                    zone: i.zone,
                },
                None => Until::Permanent,
            },
        }
    }
}
