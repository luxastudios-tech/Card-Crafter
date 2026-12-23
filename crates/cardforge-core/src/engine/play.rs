//! Playing a card: where it may go, whether its summoning requirements are
//! met, and what it costs. Requirements are the condition trees creators
//! build in Game setup; nothing here assumes mana or any particular game.

use super::conditions::{Ctx, Eval};
use super::payment::{ElementPlan, PayInput};
use super::types::*;
use super::{values, MoveCause, Runner};
use crate::setup::model::{Ability, AbilityCost, Trigger};
use serde::Serialize;
use std::collections::BTreeMap;

/// What playing a card would do, once every check has passed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayPlan {
    pub to: ZoneRef,
    #[serde(skip)]
    pub zone_index: usize,
    /// Resource id -> amount paid (summoning costs and resource-backed elements).
    pub payments: BTreeMap<String, i64>,
    /// Element id -> amount taken from pools.
    pub pool_payments: BTreeMap<String, i64>,
    /// Cards moved away to pay.
    pub payment_cards: Vec<InstanceId>,
    /// The card it is placed on.
    pub onto: Option<InstanceId>,
    /// The space of the board it goes to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<Space>,
    /// Cards given up as materials, and the zone each goes to (empty: the
    /// discard zone).
    pub materials: Vec<(InstanceId, String)>,
    /// Things the engine does not check yet, in words.
    pub notes: Vec<String>,
    /// The card's X, when it uses one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<i64>,
    /// The player's cost changes this play uses up (ids).
    #[serde(skip)]
    pub(crate) used_changes: Vec<u64>,
    #[serde(skip)]
    pub(crate) elements: ElementPlan,
}

/// The choices a player makes when playing a card.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlayArgs<'a> {
    pub zone: Option<&'a str>,
    pub onto: Option<InstanceId>,
    /// The space of the board (default: the first free one).
    pub space: Option<Space>,
    pub payment: &'a [InstanceId],
    pub pool_payment: Option<&'a BTreeMap<String, i64>>,
    /// X, for cards whose X the player chooses.
    pub x: Option<i64>,
    /// Cards offered as materials; `None`: the first matching cards.
    pub materials: Option<&'a [InstanceId]>,
    /// An ability plays the card: it may come from any zone and anyone's
    /// control, at any time, ignoring plays-per-turn limits.
    pub by_effect: bool,
    /// With `by_effect`: skip summoning requirements and costs.
    pub free: bool,
}

impl Runner<'_> {
    pub(crate) fn plan_play(
        &mut self,
        player: usize,
        id: InstanceId,
        args: PlayArgs<'_>,
    ) -> Result<PlayPlan, EngineError> {
        let inst = self
            .s
            .instances
            .get(&id)
            .ok_or_else(|| EngineError::Invalid(format!("there is no card {id} in this match")))?
            .clone();
        if inst.controller != player && !args.by_effect {
            return Err(EngineError::Invalid("you do not control this card".into()));
        }
        if super::leader_locked(self.def, &self.s, id) {
            return Err(EngineError::Invalid(format!(
                "{} never leaves the {}",
                self.def.card_name(&inst.card_id),
                self.def.zone_name(&self.s.zones[inst.zone].zone_id)
            )));
        }
        if args.by_effect {
            // Abilities play cards while they resolve, outside the normal timing.
        } else if let Some(card) = self.def.cards.get(&inst.card_id) {
            self.check_timing(player, self.card_speed(card))?;
        } else {
            self.check_timing(player, Default::default())?;
        }
        let hand = self.zone_index(&self.def.hand_zone, Some(player));
        let in_play = self.is_play_zone(inst.zone);
        if args.by_effect && self.is_play_zone(inst.zone) {
            return Err(EngineError::Invalid("it is already in play".into()));
        }
        if !args.by_effect
            && Some(inst.zone) != hand
            && super::leader_playable_from_start(self.def, &self.s, player) != Some(id)
            && super::secondary_play_zone(self.def)
                != Some(self.s.zones[inst.zone].zone_id.as_str())
            && (in_play || inst.attached_to.is_some() || values::playable_here(&inst).is_none())
        {
            return Err(EngineError::Invalid(format!(
                "only cards in your {} can be played",
                self.def.zone_name(&self.def.hand_zone)
            )));
        }
        let card = self.def.cards.get(&inst.card_id).ok_or_else(|| {
            EngineError::Invalid("this card no longer exists in the project".into())
        })?;
        let allowed = self.def.play_zones(card);
        if allowed.is_empty() {
            return Err(EngineError::Invalid(format!(
                "there is no zone {} cards can be played to; add a zone with the Play role or set play zones on the card type",
                self.def.type_name(&card.card_type_id)
            )));
        }
        let target = args
            .zone
            .map(String::from)
            .unwrap_or_else(|| allowed[0].clone());
        let mut reasons = vec![];
        if !allowed.contains(&target) {
            let names: Vec<String> = allowed.iter().map(|z| self.def.zone_name(z)).collect();
            reasons.push(format!(
                "{} cards can only be played to {}",
                self.def.type_name(&card.card_type_id),
                names.join(" or ")
            ));
        }
        let zone_index = self.zone_index(&target, Some(player)).ok_or_else(|| {
            EngineError::Invalid(format!("zone \"{target}\" is not part of this game"))
        })?;
        if let Some(onto) = args.onto {
            let o = self.s.instances.get(&onto).ok_or_else(|| {
                EngineError::Invalid(format!("there is no card {onto} in this match"))
            })?;
            if o.zone != zone_index || o.controller != player || o.attached_to.is_some() {
                reasons.push(format!(
                    "it can only be placed on a card you control in {}",
                    self.def.zone_name(&target)
                ));
            }
        } else if let Some(max) = self.def.zone(&target).and_then(|z| z.max_cards) {
            let in_zone = self.s.zones[zone_index]
                .cards
                .iter()
                .filter(|c| {
                    self.s
                        .instances
                        .get(c)
                        .is_some_and(|i| i.attached_to.is_none())
                })
                .count();
            if in_zone >= max as usize {
                reasons.push(format!(
                    "{} is full ({max} cards)",
                    self.def.zone_name(&target)
                ));
            }
        }
        let mut space = None;
        if args.onto.is_none() && super::spaces::stands(self.def, &target, &inst.card_id) {
            let open = super::spaces::open_spaces(self.def, &self.s, zone_index, player, true);
            // A space in a player's own lane may leave out whose it is.
            let wanted = args.space.map(|s| Space {
                side: open.first().and_then(|o| o.side),
                ..s
            });
            space = wanted.or(open.first().copied());
            match space {
                Some(s) if !open.contains(&s) => reasons.push(format!(
                    "it can't go to {}",
                    super::spaces::space_words(self.def, s)
                )),
                None => reasons.push("there is no free space it can go to".into()),
                _ => {}
            }
        } else if args.space.is_some() {
            reasons.push("it doesn't go to a space of the board".into());
        }
        if let Some(max) = self
            .def
            .card_types
            .get(&card.card_type_id)
            .and_then(|(_, t)| t.restrictions.max_plays_per_turn)
            .filter(|_| !args.by_effect)
        {
            let played = self.s.players[player]
                .plays_this_turn
                .get(&card.card_type_id)
                .copied()
                .unwrap_or(0);
            if played >= max {
                let ty = self.def.type_name(&card.card_type_id);
                reasons.push(if max == 0 {
                    format!("{ty} cards cannot be played")
                } else {
                    format!(
                        "you can play {max} {ty} card{} per turn, and you already did this turn",
                        if max == 1 { "" } else { "s" }
                    )
                });
            }
        }

        // X is worked out before costs: costs and requirements read it.
        let x = if self.def.uses_x(card) {
            match self.work_out_x(player, id, card, args.x) {
                Ok(v) => Some(v),
                Err(why) => {
                    reasons.push(why);
                    Some(0)
                }
            }
        } else {
            None
        };
        let old_x = inst.x;
        if let Some(i) = self.s.instances.get_mut(&id) {
            i.x = x;
        }
        let inst = self.s.instances.get(&id).cloned().unwrap_or(inst);
        let card = self.def.cards.get(&inst.card_id).expect("checked above");
        let materials = std::cell::RefCell::new(super::conditions::Materials {
            offered: args.materials.map(|m| m.to_vec()),
            used: vec![],
        });
        let eval = Eval {
            def: self.def,
            s: &self.s,
            ctx: Ctx {
                controller: player,
                this: Some(id),
                onto: args.onto,
                materials: Some(&materials),
                ..Default::default()
            },
            lua: Some(&self.lua),
        };
        let mut payments = BTreeMap::new();
        let mut notes = vec![];
        let free = args.by_effect && args.free;
        for rid in self.def.requirement_ids(card).into_iter().filter(|_| !free) {
            let Some((name, req)) = self.def.requirements.get(&rid) else {
                reasons.push("one of its summoning requirements no longer exists".into());
                continue;
            };
            let mut fails = vec![];
            if !eval.eval(&req.condition, &mut payments, &mut fails, &mut notes) {
                reasons.push(format!("{name}: {}", fails.join("; ")));
            }
        }
        let materials = materials.into_inner();
        if let Some(offered) = &materials.offered {
            let extra = offered
                .iter()
                .filter(|o| !materials.used.iter().any(|(u, _)| u == *o))
                .count();
            if extra > 0 && reasons.is_empty() {
                reasons.push(format!(
                    "{extra} of the chosen materials {} not needed",
                    if extra == 1 { "is" } else { "are" }
                ));
            }
        }
        if materials.used.iter().any(|(_, to)| to.is_empty()) && self.discard_zone(player).is_err()
        {
            reasons.push("materials go to the discard zone, and the game rules have none".into());
        }
        if let Some(onto) = args.onto {
            if materials.used.iter().any(|(m, _)| *m == onto) {
                reasons.push("the card it is placed on can't also be a material".into());
            }
        }
        let cost = values::element_cost_in(self.def, &self.s, &inst);
        let used_changes = self.changes_used(&inst);
        let method = self.def.element_payment(card);
        let empty = BTreeMap::new();
        let input = PayInput {
            player,
            card: id,
            host: args.onto,
            chosen: args.payment,
            pool_split: args.pool_payment.unwrap_or(&empty),
            planned_resources: &payments,
        };
        let elements = match self.plan_elements(&cost, &method, &input) {
            _ if free => ElementPlan::default(),
            Ok(p) => p,
            Err(f) => {
                reasons.push(format!("element cost: {}", f.join("; ")));
                ElementPlan::default()
            }
        };
        if !reasons.is_empty() {
            if let Some(i) = self.s.instances.get_mut(&id) {
                i.x = old_x;
            }
            return Err(EngineError::PlayRefused(reasons));
        }
        notes.extend(elements.notes.iter().cloned());
        for (r, n) in &elements.resources {
            *payments.entry(r.clone()).or_insert(0) += n;
        }
        Ok(PlayPlan {
            to: self.zone_ref(zone_index),
            zone_index,
            pool_payments: elements.pools.clone(),
            payment_cards: elements.moves.iter().map(|(i, _)| *i).collect(),
            onto: args.onto,
            space,
            materials: materials.used,
            payments,
            notes,
            x,
            used_changes,
            elements: ElementPlan {
                resources: BTreeMap::new(),
                notes: vec![],
                ..elements
            },
        })
    }

    pub(crate) fn execute_play(
        &mut self,
        player: usize,
        id: InstanceId,
        plan: PlayPlan,
        face_down: bool,
    ) {
        for n in &plan.notes {
            self.emit(Event::Note { text: n.clone() });
        }
        for (resource, amount) in &plan.payments {
            let have = self.s.players[player]
                .resources
                .get(resource)
                .copied()
                .unwrap_or(0);
            self.set_resource(player, resource, have - amount);
        }
        self.pay_elements(player, &plan.elements);
        self.use_up_changes(player, &plan.used_changes);
        // Materials go to their zone (each to its owner's copy of it).
        for (m, to) in &plan.materials {
            let Some(owner) = self.s.instances.get(m).map(|i| i.owner) else {
                continue;
            };
            let zone = if to.is_empty() {
                self.discard_zone(owner).ok()
            } else {
                self.player_zone(to, owner).ok()
            };
            if let Some(z) = zone {
                self.move_card(*m, z, Position::Top, MoveCause::Payment);
            }
        }
        if let Some(t) = self
            .s
            .instances
            .get(&id)
            .and_then(|i| self.def.cards.get(&i.card_id))
            .map(|c| c.card_type_id.clone())
        {
            let limited = self
                .def
                .card_types
                .get(&t)
                .is_some_and(|(_, d)| d.restrictions.max_plays_per_turn.is_some());
            if limited {
                *self.s.players[player].plays_this_turn.entry(t).or_insert(0) += 1;
            }
        }
        // Played from another zone through an effect that says where it
        // goes afterwards (read before the move clears its changes).
        let playable_after = self
            .s
            .instances
            .get(&id)
            .and_then(values::playable_here)
            .flatten();
        self.move_card_as(
            id,
            plan.zone_index,
            Position::Bottom,
            MoveCause::Play,
            face_down,
        );
        if let Some(i) = self.s.instances.get_mut(&id) {
            i.x = plan.x;
        }
        if let Some(x) = plan.x {
            let name = self
                .s
                .instances
                .get(&id)
                .map(|i| self.def.card_name(&i.card_id));
            if !face_down {
                self.note(format!(
                    "{} is played with X = {x}",
                    name.unwrap_or_default()
                ));
            }
        }
        // The space it was played to, or that of the card it goes on.
        let space = plan.space.or_else(|| {
            let under = self.s.instances.get_mut(&plan.onto?)?;
            under.place.take()
        });
        if let Some(to) = space.filter(|_| {
            self.s
                .instances
                .get(&id)
                .is_some_and(|i| i.zone == plan.zone_index)
        }) {
            self.place(id, to);
        }
        if let Some(onto) = plan.onto {
            // The old card goes under the new one; what was attached to it
            // now belongs to the new card.
            let moved: Vec<InstanceId> = self
                .s
                .instances
                .values()
                .filter(|i| i.attached_to == Some(onto))
                .map(|i| i.id)
                .collect();
            for m in moved {
                if let Some(i) = self.s.instances.get_mut(&m) {
                    i.attached_to = Some(id);
                }
            }
            self.attach(onto, id);
        }
        let card_id = self.s.instances.get(&id).map(|i| i.card_id.clone());
        self.emit(Event::CardPlayed {
            instance: Some(id),
            card_id: card_id.clone(),
            player,
            to: plan.to,
            face_down,
        });
        let after = card_id
            .as_ref()
            .and_then(|c| self.def.cards.get(c))
            .and_then(|c| self.def.after_play(c));
        if let Some(zone) = playable_after.or(after) {
            // Resolves after the card's "when played" abilities, which are
            // put on the stack above it.
            let entry = StackEntry {
                id: self.next_entry_id(),
                controller: player,
                source: Some(id),
                origin: AbilityOrigin::Card,
                ability: Ability {
                    ability_version: 1,
                    id: "after-play".into(),
                    name: "After it is played".into(),
                    trigger: Trigger::Played {
                        source: Default::default(),
                    },
                    condition: None,
                    cost: AbilityCost::default(),
                    targets: vec![],
                    steps: vec![],
                    tap_after: false,
                    combat: None,
                    text: String::new(),
                    limit: None,
                    works_in: None,
                    link: None,
                },
                params: Default::default(),
                trigger_card: Some(id),
                trigger_player: Some(player),
                trigger_amount: None,
                targets: BTreeMap::new(),
                after_play: Some(zone),
                decisions: BTreeMap::new(),
                responds_to: None,
                answered: false,
                results: BTreeMap::new(),
                secrets: BTreeMap::new(),
            };
            self.s.stack.push(entry);
        }
    }

    /// An ability plays a card for `player` (see `cardforge.play-card`):
    /// from any zone, taken under that player's control, and played as if
    /// they played it, so "when played" abilities trigger for them.
    pub(crate) fn play_by_effect(
        &mut self,
        player: usize,
        id: InstanceId,
        zone: Option<&str>,
        pay: bool,
    ) {
        let args = PlayArgs {
            zone,
            by_effect: true,
            free: !pay,
            ..Default::default()
        };
        let name = self
            .s
            .instances
            .get(&id)
            .map(|i| self.def.card_name(&i.card_id))
            .unwrap_or_default();
        match self.plan_play(player, id, args) {
            Ok(plan) => {
                if self
                    .s
                    .instances
                    .get(&id)
                    .is_some_and(|i| i.attached_to.is_some())
                {
                    self.detach(id);
                }
                if let Some(i) = self.s.instances.get_mut(&id) {
                    i.controller = player;
                }
                let face_down = matches!(
                    values::play_face(self.def, &self.s.instances[&id]),
                    crate::setup::model::PlayFace::Down
                );
                self.execute_play(player, id, plan, face_down);
            }
            Err(EngineError::PlayRefused(reasons)) => {
                self.note(format!(
                    "{name} could not be played: {}.",
                    reasons.join("; ")
                ));
            }
            Err(e) => self.note(format!("{name} could not be played: {e}.")),
        }
    }
}

impl Runner<'_> {
    /// The X a card is played with: the player's choice (within the rule's
    /// bounds), or counted from the board, a resource or a pool.
    pub(crate) fn work_out_x(
        &self,
        player: usize,
        id: InstanceId,
        card: &crate::setup::model::Card,
        chosen: Option<i64>,
    ) -> Result<i64, String> {
        use crate::setup::model::{XSource, MAX_X};
        let rule = self.def.x_rule(card).unwrap_or_default();
        let lo = rule.min.unwrap_or(0).clamp(0, MAX_X);
        let hi = rule.max.unwrap_or(MAX_X).clamp(lo, MAX_X);
        let counted = match rule.source {
            XSource::Choose => {
                let v = chosen.unwrap_or(lo);
                if v < lo || v > hi {
                    return Err(format!("X must be from {lo} to {hi}"));
                }
                return Ok(v);
            }
            XSource::Count => {
                let filter = rule.filter.clone().unwrap_or_default();
                let eval = Eval {
                    def: self.def,
                    s: &self.s,
                    ctx: Ctx {
                        controller: player,
                        this: Some(id),
                        ..Default::default()
                    },
                    lua: None,
                };
                self.s
                    .instances
                    .values()
                    .filter(|i| eval.matches(i, &filter))
                    .count() as i64
            }
            XSource::Resource => rule
                .resource_id
                .as_ref()
                .and_then(|r| self.s.players[player].resources.get(r))
                .copied()
                .unwrap_or(0),
            XSource::Pool => rule
                .element_id
                .as_ref()
                .and_then(|e| self.s.players[player].pools.get(e))
                .copied()
                .unwrap_or(0),
        };
        Ok(counted.clamp(lo, hi))
    }

    /// The player's limited cost changes ("the next card you play") that
    /// would change this card's cost, so playing it uses them up.
    fn changes_used(&self, inst: &CardInstance) -> Vec<u64> {
        use crate::setup::model::ALL_ELEMENTS;
        let Some(p) = self.s.players.get(inst.controller) else {
            return vec![];
        };
        let Some(card) = self.def.cards.get(&inst.card_id) else {
            return vec![];
        };
        let x = inst.x.unwrap_or(0);
        let elements = self.def.element_cost(card, x);
        p.cost_changes
            .iter()
            .filter(|c| c.uses.is_some())
            .filter(|c| {
                c.card_type
                    .as_deref()
                    .is_none_or(|t| t == card.card_type_id)
            })
            .filter(|c| match (&c.resource, &c.element) {
                (_, Some(e)) if e == ALL_ELEMENTS => !elements.is_empty(),
                (_, Some(e)) => c.amount > 0 || elements.iter().any(|(k, _)| k == e),
                (Some(r), None) => c.amount > 0 || self.def.cost_of(card, r, x) > 0,
                (None, None) => {
                    c.amount > 0
                        || self
                            .def
                            .resources
                            .iter()
                            .any(|r| self.def.cost_of(card, &r.id, x) > 0)
                }
            })
            .map(|c| c.id)
            .collect()
    }

    /// Count down the uses of the cost changes a play used.
    fn use_up_changes(&mut self, player: usize, used: &[u64]) {
        if used.is_empty() {
            return;
        }
        let list = &mut self.s.players[player].cost_changes;
        for c in list.iter_mut().filter(|c| used.contains(&c.id)) {
            if let Some(n) = c.uses.as_mut() {
                *n = n.saturating_sub(1);
            }
        }
        list.retain(|c| c.uses != Some(0));
    }
}
