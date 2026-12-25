//! Paying element costs. How a cost is paid is chosen by the creator per
//! card type (with a project default): from element pools (or a resource
//! that backs an element), by sacrificing cards, with cards attached to a
//! card, by only having enough cards, or by a custom effect. Nothing here
//! assumes one game's rules.

use super::scripts::{self, Call, ScriptCtx};
use super::types::*;
use super::{values, Runner};
use crate::setup::ability::{Step, Trigger, ELEMENT_REF, REF_CONTROLLER, REF_THIS};
use crate::setup::model::{CardStateKind, ElementPayment, ZoneRole};
use serde_json::Value;
use std::collections::BTreeMap;

/// The element key that any element can pay.
pub const ANY: &str = "any";

/// What paying an element cost will do, once it is known to be payable.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ElementPlan {
    /// Element id -> amount taken from the player's pool.
    pub pools: BTreeMap<String, i64>,
    /// Resource id -> amount taken (elements backed by a resource).
    pub resources: BTreeMap<String, i64>,
    /// Cards moved to pay: (card, zone index). Attached cards are detached.
    pub moves: Vec<(InstanceId, usize)>,
    pub notes: Vec<String>,
    /// A custom payment effect to run when paying.
    pub custom: Option<CustomPay>,
    /// Cards tapped to add to the pools first ("tap automatically").
    pub taps: Vec<AutoTap>,
}

/// A card tapped while paying: its ability adds `amount` to a pool.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoTap {
    pub card: InstanceId,
    pub ability_id: String,
    pub once_per_turn: bool,
    pub element: String,
    pub amount: i64,
}

/// A card that can be tapped to add to a pool, and what it can add.
struct PoolSource {
    card: InstanceId,
    ability_id: String,
    once_per_turn: bool,
    elements: Vec<String>,
    amount: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomPay {
    pub effect_id: String,
    pub params: serde_json::Map<String, serde_json::Value>,
    pub cost: Vec<(String, i64)>,
    pub card: InstanceId,
    pub chosen: Vec<InstanceId>,
}

/// Who pays and with what.
pub struct PayInput<'a> {
    pub player: usize,
    /// The card being played or whose ability is used; never a payment card.
    pub card: InstanceId,
    /// The card whose attached cards pay ("attached" method).
    pub host: Option<InstanceId>,
    /// Cards the player chose to pay with.
    pub chosen: &'a [InstanceId],
    /// How the player splits an "any element" cost between pools.
    pub pool_split: &'a BTreeMap<String, i64>,
    /// Resources already planned to be spent by the same action.
    pub planned_resources: &'a BTreeMap<String, i64>,
}

impl Runner<'_> {
    fn element_label(&self, e: &str) -> String {
        if e == ANY {
            "any element".into()
        } else {
            self.def.element_name(e)
        }
    }

    pub(crate) fn cost_words(&self, cost: &[(String, i64)]) -> String {
        cost.iter()
            .map(|(e, n)| format!("{n} {}", self.element_label(e)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Check an element cost and plan its payment. Errors are unmet parts in words.
    pub(crate) fn plan_elements(
        &self,
        cost: &[(String, i64)],
        method: &ElementPayment,
        input: &PayInput<'_>,
    ) -> Result<ElementPlan, Vec<String>> {
        let mut plan = ElementPlan::default();
        if cost.is_empty() {
            if !input.chosen.is_empty() && !matches!(method, ElementPayment::Custom { .. }) {
                return Err(vec!["no cards are needed to pay this cost".into()]);
            }
            return Ok(plan);
        }
        match method {
            ElementPayment::Pool { auto_tap } => {
                let none = BTreeMap::new();
                if let Err(fails) = self.pay_from_pools(cost, input, &none, &mut plan) {
                    if !*auto_tap || !input.pool_split.is_empty() {
                        return Err(fails);
                    }
                    let Some(taps) = self.plan_auto_taps(cost, input) else {
                        return Err(fails);
                    };
                    let mut extra: BTreeMap<String, i64> = BTreeMap::new();
                    for t in &taps {
                        *extra.entry(t.element.clone()).or_insert(0) += t.amount;
                    }
                    plan = ElementPlan::default();
                    self.pay_from_pools(cost, input, &extra, &mut plan)
                        .map_err(|_| fails)?;
                    plan.taps = taps;
                }
            }
            ElementPayment::Sacrifice {
                from_zone,
                to_zone,
                by_field,
            } => {
                let zone = self.zone_index(from_zone, Some(input.player));
                let ok = |i: &CardInstance| {
                    Some(i.zone) == zone && i.controller == input.player && i.attached_to.is_none()
                };
                let what = format!("cards from your {}", self.def.zone_name(from_zone));
                let used = self.assign_cards(cost, input, by_field.as_deref(), ok, &what)?;
                for id in used {
                    let owner = self.s.instances[&id].owner;
                    match self.zone_index(to_zone, Some(owner)) {
                        Some(z) => plan.moves.push((id, z)),
                        None => {
                            return Err(vec![format!(
                                "zone \"{to_zone}\" is not part of this game"
                            )])
                        }
                    }
                }
            }
            ElementPayment::Attached { consume, to_zone } => {
                let Some(host) = input.host else {
                    return Err(vec![format!(
                        "{} must be paid with attached cards, so it has to be placed on a card",
                        self.cost_words(cost)
                    )]);
                };
                let auto: Vec<InstanceId>;
                let chosen = if input.chosen.is_empty() {
                    auto = self.auto_attached(cost, host);
                    if auto.is_empty() {
                        return Err(vec![format!(
                            "needs {} from attached cards (none fit)",
                            self.cost_words(cost)
                        )]);
                    }
                    &auto
                } else {
                    input.chosen
                };
                let sub = PayInput { chosen, ..*input };
                let used = self.assign_cards(
                    cost,
                    &sub,
                    None,
                    |i| i.attached_to == Some(host),
                    "attached cards",
                )?;
                if *consume {
                    for id in used {
                        let owner = self.s.instances[&id].owner;
                        let z = match to_zone {
                            Some(z) => self.zone_index(z, Some(owner)),
                            None => self.discard_zone(owner).ok(),
                        };
                        match z {
                            Some(z) => plan.moves.push((id, z)),
                            None => {
                                return Err(vec![
                                    "there is no zone to put the used attached cards in".into(),
                                ])
                            }
                        }
                    }
                }
            }
            ElementPayment::CountOnly { zone } => {
                let mut fails = vec![];
                for (e, n) in cost {
                    let have = self
                        .s
                        .instances
                        .values()
                        .filter(|i| {
                            self.s.zones[i.zone].zone_id == *zone
                                && i.controller == input.player
                                && i.id != input.card
                        })
                        .filter(|i| e == ANY || values::elements(self.def, i).contains(e))
                        .count() as i64;
                    if have < *n {
                        fails.push(format!(
                            "needs {n} {} cards in your {} (has {have})",
                            self.element_label(e),
                            self.def.zone_name(zone)
                        ));
                    }
                }
                if !fails.is_empty() {
                    return Err(fails);
                }
            }
            ElementPayment::Custom {
                description,
                effect_id: None,
                ..
            } => {
                plan.notes.push(format!(
                    "Element cost ({}) is paid by the custom rule \"{description}\", which is only described, so it is not checked; give it a custom payment effect to run it.",
                    self.cost_words(cost)
                ));
            }
            ElementPayment::Custom {
                description,
                effect_id: Some(id),
                params,
            } => {
                let Some(script) = self.def.script(id) else {
                    return Err(vec![format!(
                        "{description}: the custom payment effect \"{id}\" is not installed"
                    )]);
                };
                let ctx = ScriptCtx {
                    controller: input.player,
                    source: Some(input.card),
                    cost: cost.to_vec(),
                    payment: input.chosen.to_vec(),
                    ..Default::default()
                };
                match scripts::run(
                    &self.lua,
                    self.def,
                    &self.s,
                    script,
                    Call::PayCheck,
                    params,
                    &ctx,
                    self.s.rng,
                ) {
                    Ok(out) => match out.verdict {
                        Some((true, _)) => {}
                        Some((false, reason)) => {
                            return Err(vec![reason
                                .filter(|r| !r.trim().is_empty())
                                .unwrap_or_else(|| format!("{description}: cannot be paid now"))])
                        }
                        None => {
                            return Err(vec![format!(
                                "{description}: the payment effect gave no answer"
                            )])
                        }
                    },
                    Err(e) => return Err(vec![format!("{description}: {e}")]),
                }
                plan.custom = Some(CustomPay {
                    effect_id: id.clone(),
                    params: params.clone(),
                    cost: cost.to_vec(),
                    card: input.card,
                    chosen: input.chosen.to_vec(),
                });
            }
        }
        Ok(plan)
    }

    /// Spend from the pools. `extra` is what cards tapped automatically add.
    fn pay_from_pools(
        &self,
        cost: &[(String, i64)],
        input: &PayInput<'_>,
        extra: &BTreeMap<String, i64>,
        plan: &mut ElementPlan,
    ) -> Result<(), Vec<String>> {
        let player = &self.s.players[input.player];
        let mut fails = vec![];
        let pool = |e: &str, plan: &ElementPlan| {
            player.pools.get(e).copied().unwrap_or(0) + extra.get(e).copied().unwrap_or(0)
                - plan.pools.get(e).copied().unwrap_or(0)
        };
        let mut any = 0;
        for (e, n) in cost {
            if e == ANY {
                any += n;
                continue;
            }
            let backing = self
                .def
                .element_data
                .get(e)
                .and_then(|d| d.backing_resource_id.clone())
                .filter(|r| self.def.uses_resource(r));
            if let Some(r) = backing {
                let have = player.resources.get(&r).copied().unwrap_or(0);
                let min = self.def.resource(&r).map(|x| x.data.min_value).unwrap_or(0);
                let planned = input.planned_resources.get(&r).copied().unwrap_or(0)
                    + plan.resources.get(&r).copied().unwrap_or(0);
                if have - min - planned >= *n {
                    *plan.resources.entry(r).or_insert(0) += n;
                } else {
                    fails.push(format!(
                        "needs {n} {} to pay {} (has {})",
                        self.def.resource_name(&r),
                        self.def.element_name(e),
                        (have - planned).max(0)
                    ));
                }
                continue;
            }
            let have = pool(e, plan);
            if have >= *n {
                *plan.pools.entry(e.clone()).or_insert(0) += n;
            } else {
                fails.push(format!(
                    "needs {n} in the {} pool (has {})",
                    self.def.element_name(e),
                    have.max(0)
                ));
            }
        }
        if any > 0 && fails.is_empty() {
            if input.pool_split.is_empty() {
                let mut left = any;
                // Colorless points first: they can pay nothing else.
                for (e, _) in std::iter::once(&(ANY.to_string(), String::new()))
                    .chain(self.def.elements.iter())
                {
                    let take = pool(e, plan).max(0).min(left);
                    if take > 0 {
                        *plan.pools.entry(e.clone()).or_insert(0) += take;
                        left -= take;
                    }
                }
                if left > 0 {
                    fails.push(format!(
                        "needs {any} from any element pool (has {})",
                        any - left
                    ));
                }
            } else {
                // The player's own numbers: they may be anything.
                let total = input
                    .pool_split
                    .values()
                    .fold(0i64, |t, n| t.saturating_add(*n));
                if total != any {
                    fails.push(format!("the chosen pool payment adds up to {total}, but {any} from any element is needed"));
                }
                for (e, n) in input.pool_split {
                    if *n < 0 || !self.def.is_pool(e) {
                        fails.push(format!(
                            "the pool payment names an element that is not part of this game ({e})"
                        ));
                    } else if pool(e, plan) < *n {
                        fails.push(format!(
                            "needs {n} in the {} pool (has {})",
                            self.def.pool_name(e),
                            pool(e, plan).max(0)
                        ));
                    } else {
                        *plan.pools.entry(e.clone()).or_insert(0) += n;
                    }
                }
            }
        } else if !input.pool_split.is_empty() && any == 0 {
            fails.push("a pool payment was chosen, but nothing costs \"any element\"".into());
        }
        if fails.is_empty() {
            Ok(())
        } else {
            Err(fails)
        }
    }

    /// The player's untapped cards with an ability that only taps the card
    /// to add a fixed amount to their own pool (such as a land's "tap for
    /// an element"). Abilities with conditions, targets or other costs are
    /// left for the player to use by hand.
    fn pool_sources(&self, input: &PayInput<'_>) -> Vec<PoolSource> {
        let pools = self.def.pools();
        let elements: Vec<&String> = pools.iter().map(|(id, _)| id).collect();
        let mut out = vec![];
        for i in self.s.instances.values() {
            if i.controller != input.player
                || i.tapped
                || i.id == input.card
                || input.chosen.contains(&i.id)
            {
                continue;
            }
            for h in values::abilities(self.def, i) {
                let a = &h.ability;
                let Trigger::Activated {
                    once_per_turn,
                    zone,
                    ..
                } = &a.trigger
                else {
                    continue;
                };
                let cost_ok = a.cost.tap
                    && a.cost.resources.values().all(|n| *n <= 0)
                    && a.cost.elements.values().all(|n| *n <= 0);
                if !cost_ok
                    || a.condition.is_some()
                    || !a.targets.is_empty()
                    || !self.works_in(i, zone)
                    || (*once_per_turn && i.used_this_turn.contains(&a.id))
                    || a.limit.is_some()
                {
                    continue;
                }
                let [Step::Effect {
                    effect,
                    params,
                    target,
                }] = a.steps.as_slice()
                else {
                    continue;
                };
                if effect != "cardforge.modify-pool"
                    || target.as_deref().unwrap_or(REF_CONTROLLER) != REF_CONTROLLER
                    || params
                        .get("mode")
                        .and_then(|m| m.as_str())
                        .is_some_and(|m| m != "add")
                {
                    continue;
                }
                let resolve = |v: Option<&Value>| -> Option<Value> {
                    let v = v?;
                    match v.as_object() {
                        Some(o) if o.contains_key("$param") => o
                            .get("$param")
                            .and_then(|p| p.as_str())
                            .and_then(|p| h.params.get(p))
                            .cloned(),
                        Some(o) if o.contains_key(crate::setup::ability::ELEMENT_CHOICE_REF) => {
                            crate::setup::ability::element_choice(v).map(Value::from)
                        }
                        Some(o) if o.contains_key(ELEMENT_REF) => {
                            if o.get(ELEMENT_REF).and_then(|x| x.as_str()) == Some(REF_THIS) {
                                // A card with no element makes colorless points.
                                let els = values::elements(self.def, i);
                                Some(if els.is_empty() {
                                    Value::from(ANY)
                                } else {
                                    Value::from(els)
                                })
                            } else {
                                None
                            }
                        }
                        Some(_) => None,
                        None => Some(v.clone()),
                    }
                };
                let Some(amount) = resolve(params.get("amount")).and_then(|v| v.as_i64()) else {
                    continue;
                };
                let can_make: Vec<String> = match resolve(params.get("element")) {
                    Some(Value::String(e)) => vec![e],
                    Some(Value::Array(a)) => a
                        .iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect(),
                    _ => vec![],
                };
                let can_make: Vec<String> = can_make
                    .into_iter()
                    .filter(|e| elements.contains(&e))
                    .collect();
                if amount <= 0 || can_make.is_empty() {
                    continue;
                }
                out.push(PoolSource {
                    card: i.id,
                    ability_id: a.id.clone(),
                    once_per_turn: *once_per_turn,
                    elements: can_make,
                    amount,
                });
                break;
            }
        }
        // Cards that make only one element go first, so flexible ones are
        // kept for what only they can pay.
        out.sort_by_key(|s| (s.elements.len(), s.card));
        out
    }

    /// Which cards to tap so the pools cover `cost`, or `None` when even
    /// tapping every source would not be enough.
    fn plan_auto_taps(&self, cost: &[(String, i64)], input: &PayInput<'_>) -> Option<Vec<AutoTap>> {
        let player = &self.s.players[input.player];
        let have = |e: &str| player.pools.get(e).copied().unwrap_or(0).max(0);
        let backed = |e: &str| {
            self.def
                .element_data
                .get(e)
                .and_then(|d| d.backing_resource_id.as_deref())
                .is_some_and(|r| self.def.uses_resource(r))
        };
        let mut specific: BTreeMap<String, i64> = BTreeMap::new();
        let mut any = 0;
        for (e, n) in cost {
            if e == ANY {
                any += n;
            } else if !backed(e) {
                *specific.entry(e.clone()).or_insert(0) += n;
            }
        }
        let sources = self.pool_sources(input);
        let mut used = vec![false; sources.len()];
        let mut made: BTreeMap<String, i64> = BTreeMap::new();
        let mut taps = vec![];
        let mut tap =
            |k: usize, e: &str, used: &mut Vec<bool>, made: &mut BTreeMap<String, i64>| {
                used[k] = true;
                *made.entry(e.to_string()).or_insert(0) += sources[k].amount;
                taps.push(AutoTap {
                    card: sources[k].card,
                    ability_id: sources[k].ability_id.clone(),
                    once_per_turn: sources[k].once_per_turn,
                    element: e.to_string(),
                    amount: sources[k].amount,
                });
            };
        for (e, n) in &specific {
            for k in 0..sources.len() {
                if have(e) + made.get(e).copied().unwrap_or(0) >= *n {
                    break;
                }
                if !used[k] && sources[k].elements.contains(e) {
                    tap(k, e, &mut used, &mut made);
                }
            }
            if have(e) + made.get(e).copied().unwrap_or(0) < *n {
                return None;
            }
        }
        if any > 0 {
            let spare = |made: &BTreeMap<String, i64>| -> i64 {
                self.def
                    .pools()
                    .iter()
                    .map(|(e, _)| {
                        let n = specific.get(e).copied().unwrap_or(0);
                        (have(e) + made.get(e).copied().unwrap_or(0) - n).max(0)
                    })
                    .sum()
            };
            // Colorless sources first: they can pay nothing else.
            let mut order: Vec<usize> = (0..sources.len()).collect();
            order.sort_by_key(|k| sources[*k].elements[0] != ANY);
            for k in order {
                if spare(&made) >= any {
                    break;
                }
                if !used[k] {
                    let e = sources[k].elements[0].clone();
                    tap(k, &e, &mut used, &mut made);
                }
            }
            if spare(&made) < any {
                return None;
            }
        }
        if taps.is_empty() {
            None
        } else {
            Some(taps)
        }
    }

    /// Cards attached to `host`, picked in order until the cost is covered.
    fn auto_attached(&self, cost: &[(String, i64)], host: InstanceId) -> Vec<InstanceId> {
        let attached: Vec<&CardInstance> = self
            .s
            .instances
            .values()
            .filter(|i| i.attached_to == Some(host))
            .collect();
        let mut used: Vec<InstanceId> = vec![];
        let mut order: Vec<&(String, i64)> = cost.iter().filter(|(e, _)| e != ANY).collect();
        order.extend(cost.iter().filter(|(e, _)| e == ANY));
        for (e, n) in order {
            let mut got = 0;
            for i in &attached {
                if got >= *n {
                    break;
                }
                if !used.contains(&i.id) && (e == ANY || values::elements(self.def, i).contains(e))
                {
                    used.push(i.id);
                    got += 1;
                }
            }
        }
        used
    }

    /// Match chosen cards to the cost: specific elements first, then "any".
    /// Each card gives 1 point, or its `by_field` value.
    fn assign_cards(
        &self,
        cost: &[(String, i64)],
        input: &PayInput<'_>,
        by_field: Option<&str>,
        allowed: impl Fn(&CardInstance) -> bool,
        what: &str,
    ) -> Result<Vec<InstanceId>, Vec<String>> {
        let mut cards: Vec<&CardInstance> = vec![];
        for id in input.chosen {
            let Some(i) = self.s.instances.get(id) else {
                return Err(vec![format!("there is no card {id} in this match")]);
            };
            if *id == input.card || cards.iter().any(|c| c.id == *id) || !allowed(i) {
                return Err(vec![format!(
                    "{} cannot be used to pay; use {what}",
                    self.def.card_name(&i.card_id)
                )]);
            }
            cards.push(i);
        }
        if cards.is_empty() {
            return Err(vec![format!(
                "choose {what} to pay {}",
                self.cost_words(cost)
            )]);
        }
        let used = self.assign(cost, &cards, by_field, what)?;
        if used.len() < cards.len() {
            return Err(vec!["more cards were chosen than the cost needs".into()]);
        }
        // Every chosen card must be needed.
        for skip in &used {
            let fewer: Vec<&CardInstance> =
                cards.iter().copied().filter(|c| c.id != *skip).collect();
            if self.assign(cost, &fewer, by_field, what).is_ok() {
                return Err(vec![format!(
                    "more cards were chosen than the cost needs; {} is not needed",
                    self.def.card_name(&self.s.instances[skip].card_id)
                )]);
            }
        }
        Ok(used)
    }

    fn assign(
        &self,
        cost: &[(String, i64)],
        cards: &[&CardInstance],
        by_field: Option<&str>,
        what: &str,
    ) -> Result<Vec<InstanceId>, Vec<String>> {
        let points = |i: &CardInstance| {
            by_field
                .map(|f| values::number_value(self.def, i, f).unwrap_or(0).max(0))
                .unwrap_or(1)
        };
        let mut used: Vec<InstanceId> = vec![];
        let mut fails = vec![];
        let mut order: Vec<&(String, i64)> = cost.iter().filter(|(e, _)| e != ANY).collect();
        order.extend(cost.iter().filter(|(e, _)| e == ANY));
        for (e, n) in order {
            let mut got = 0;
            for i in cards {
                if got >= *n {
                    break;
                }
                if !used.contains(&i.id) && (e == ANY || values::elements(self.def, i).contains(e))
                {
                    used.push(i.id);
                    got += points(i);
                }
            }
            if got < *n {
                fails.push(format!(
                    "needs {n} {} from {what} (the chosen cards give {got})",
                    self.element_label(e)
                ));
            }
        }
        if fails.is_empty() {
            Ok(used)
        } else {
            Err(fails)
        }
    }

    /// Take what a plan says: pools, resources and cards.
    pub(crate) fn pay_elements(&mut self, player: usize, plan: &ElementPlan) {
        for n in &plan.notes {
            self.emit(Event::Note { text: n.clone() });
        }
        // Cards tapped automatically add to the pools, which then pay.
        let mut made: BTreeMap<String, i64> = BTreeMap::new();
        for t in &plan.taps {
            self.set_card_state(t.card, CardStateKind::Tapped, true);
            if t.once_per_turn {
                if let Some(i) = self.s.instances.get_mut(&t.card) {
                    i.used_this_turn.push(t.ability_id.clone());
                }
            }
            *made.entry(t.element.clone()).or_insert(0) += t.amount;
            let name = self
                .s
                .instances
                .get(&t.card)
                .map(|i| self.def.card_name(&i.card_id))
                .unwrap_or_default();
            self.note(format!(
                "{name} was tapped automatically for {} {}.",
                t.amount,
                self.def.pool_name(&t.element)
            ));
        }
        for (e, n) in &plan.pools {
            let have = self.s.players[player].pools.get(e).copied().unwrap_or(0);
            let add = made.remove(e).unwrap_or(0);
            self.set_pool(player, e, have + add - n);
        }
        for (e, n) in made {
            let have = self.s.players[player].pools.get(&e).copied().unwrap_or(0);
            self.set_pool(player, &e, have + n);
        }
        for (r, n) in &plan.resources {
            let have = self.s.players[player]
                .resources
                .get(r)
                .copied()
                .unwrap_or(0);
            self.set_resource(player, r, have - n);
        }
        if let Some(c) = &plan.custom {
            self.run_custom_payment(player, c);
        }
        for (id, zone) in &plan.moves {
            let was_attached = self
                .s
                .instances
                .get(id)
                .is_some_and(|i| i.attached_to.is_some());
            if was_attached {
                self.detach(*id);
            }
            self.move_card(*id, *zone, Position::Top, MoveCause::Payment);
        }
    }

    /// Whether a zone has the Play role.
    pub(crate) fn is_play_zone(&self, zone: usize) -> bool {
        self.def
            .zone(&self.s.zones[zone].zone_id)
            .is_some_and(|z| z.role == ZoneRole::Play)
    }
}
