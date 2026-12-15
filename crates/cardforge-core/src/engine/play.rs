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
    /// Cards given up as materials, and the zone each goes to (empty: the
    /// discard zone).
    pub materials: Vec<(InstanceId, String)>,
    /// Things the engine does not check yet, in words.
    pub notes: Vec<String>,
    #[serde(skip)]
    pub(crate) elements: ElementPlan,
}

/// The choices a player makes when playing a card.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlayArgs<'a> {
    pub zone: Option<&'a str>,
    pub onto: Option<InstanceId>,
    pub payment: &'a [InstanceId],
    pub pool_payment: Option<&'a BTreeMap<String, i64>>,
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
        let cost = values::element_cost(self.def, &inst);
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
            materials: materials.used,
            payments,
            notes,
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
                },
                params: Default::default(),
                trigger_card: Some(id),
                trigger_player: Some(player),
                targets: BTreeMap::new(),
                after_play: Some(zone),
                decisions: BTreeMap::new(),
                responds_to: None,
                answered: false,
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
