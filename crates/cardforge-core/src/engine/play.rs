//! Playing a card: where it may go, whether its summoning requirements are
//! met, and what it costs. Requirements are the condition trees creators
//! build in Game setup; nothing here assumes mana or any particular game.

use super::def::GameDef;
use super::types::*;
use super::{MoveCause, Runner};
use crate::setup::model::{Card, Comparison, Condition, Owner};
use serde::Serialize;
use std::collections::BTreeMap;

/// What playing a card would do, once every check has passed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayPlan {
    pub to: ZoneRef,
    #[serde(skip)]
    pub zone_index: usize,
    /// Resource id -> amount paid.
    pub payments: BTreeMap<String, i64>,
    /// Things the engine does not check yet, in words.
    pub notes: Vec<String>,
}

impl Runner<'_> {
    pub(crate) fn plan_play(&mut self, player: usize, id: InstanceId, zone: Option<&str>) -> Result<PlayPlan, EngineError> {
        let inst = self.s.instances.get(&id).ok_or_else(|| EngineError::Invalid(format!("there is no card {id} in this match")))?.clone();
        if inst.controller != player {
            return Err(EngineError::Invalid("you do not control this card".into()));
        }
        if player != self.s.active_player && !self.s.developer_mode {
            return Err(EngineError::NotYourTurn);
        }
        let hand = self.zone_index(&self.def.hand_zone, Some(player));
        if Some(inst.zone) != hand {
            return Err(EngineError::Invalid(format!("only cards in your {} can be played", self.def.zone_name(&self.def.hand_zone))));
        }
        let card = self.def.cards.get(&inst.card_id).ok_or_else(|| EngineError::Invalid("this card no longer exists in the project".into()))?;
        let allowed = self.def.play_zones(card);
        if allowed.is_empty() {
            return Err(EngineError::Invalid(format!(
                "there is no zone {} cards can be played to; add a zone with the Play role or set play zones on the card type",
                self.def.type_name(&card.card_type_id)
            )));
        }
        let target = zone.map(String::from).unwrap_or_else(|| allowed[0].clone());
        let mut reasons = vec![];
        if !allowed.contains(&target) {
            let names: Vec<String> = allowed.iter().map(|z| self.def.zone_name(z)).collect();
            reasons.push(format!("{} cards can only be played to {}", self.def.type_name(&card.card_type_id), names.join(" or ")));
        }
        let zone_index = self
            .zone_index(&target, Some(player))
            .ok_or_else(|| EngineError::Invalid(format!("zone \"{target}\" is not part of this game")))?;
        if let Some(max) = self.def.zone(&target).and_then(|z| z.max_cards) {
            if self.s.zones[zone_index].cards.len() >= max as usize {
                reasons.push(format!("{} is full ({max} cards)", self.def.zone_name(&target)));
            }
        }

        let check = Check { def: self.def, s: &self.s, player, card };
        let mut payments = BTreeMap::new();
        let mut notes = vec![];
        for rid in self.def.requirement_ids(card) {
            let Some((name, req)) = self.def.requirements.get(&rid) else {
                reasons.push("one of its summoning requirements no longer exists".into());
                continue;
            };
            let mut fails = vec![];
            if !check.eval(&req.condition, &mut payments, &mut fails, &mut notes) {
                reasons.push(format!("{name}: {}", fails.join("; ")));
            }
        }
        let element_cost = self.def.element_cost(card);
        if !element_cost.is_empty() {
            notes.push("Element costs are not paid yet; element pools arrive with the effect engine.".into());
        }
        if !reasons.is_empty() {
            return Err(EngineError::PlayRefused(reasons));
        }
        Ok(PlayPlan { to: self.zone_ref(zone_index), zone_index, payments, notes })
    }

    pub(crate) fn execute_play(&mut self, player: usize, id: InstanceId, plan: PlayPlan) {
        for n in &plan.notes {
            self.emit(Event::Note { text: n.clone() });
        }
        for (resource, amount) in &plan.payments {
            let have = self.s.players[player].resources.get(resource).copied().unwrap_or(0);
            self.set_resource(player, resource, have - amount);
        }
        self.move_card(id, plan.zone_index, Position::Bottom, MoveCause::Play);
        let card_id = self.s.instances.get(&id).map(|i| i.card_id.clone());
        self.emit(Event::CardPlayed { instance: Some(id), card_id, player, to: plan.to });
    }
}

/// Evaluates summoning conditions for one card and player.
struct Check<'a> {
    def: &'a GameDef,
    s: &'a MatchState,
    player: usize,
    card: &'a Card,
}

impl Check<'_> {
    /// True when the condition holds. Payments it needs are added to `pay`;
    /// unmet parts are described in `fails`.
    fn eval(&self, c: &Condition, pay: &mut BTreeMap<String, i64>, fails: &mut Vec<String>, notes: &mut Vec<String>) -> bool {
        match c {
            Condition::All { conditions } => {
                let mut ok = true;
                for c in conditions {
                    ok &= self.eval(c, pay, fails, notes);
                }
                ok
            }
            Condition::Any { conditions } => {
                if conditions.is_empty() {
                    return true;
                }
                let mut branch_fails = vec![];
                for c in conditions {
                    let mut p = pay.clone();
                    let mut f = vec![];
                    let mut n = vec![];
                    if self.eval(c, &mut p, &mut f, &mut n) {
                        *pay = p;
                        notes.extend(n);
                        return true;
                    }
                    branch_fails.push(f.join(" and "));
                }
                fails.push(format!("one of these is needed: {}", branch_fails.join(", or ")));
                false
            }
            Condition::Not { condition } => {
                let mut p = pay.clone();
                let (mut f, mut n) = (vec![], vec![]);
                if self.eval(condition, &mut p, &mut f, &mut n) {
                    fails.push(format!("must not be true: {}", self.describe(condition)));
                    false
                } else {
                    true
                }
            }
            Condition::ResourceCost { resource_id, amount } => {
                let amount = amount.unwrap_or_else(|| self.def.cost_of(self.card, resource_id));
                if amount <= 0 {
                    return true;
                }
                let have = self.have(resource_id);
                let planned = pay.get(resource_id).copied().unwrap_or(0);
                let min = self.def.resource(resource_id).map(|r| r.data.min_value).unwrap_or(0);
                if have - min >= planned + amount {
                    *pay.entry(resource_id.clone()).or_insert(0) += amount;
                    true
                } else {
                    fails.push(format!(
                        "needs {amount} {} to pay (has {})",
                        self.def.resource_name(resource_id),
                        (have - planned).max(0)
                    ));
                    false
                }
            }
            Condition::ResourceAtLeast { resource_id, amount } => {
                let have = self.have(resource_id);
                if have >= *amount {
                    true
                } else {
                    fails.push(format!("needs at least {amount} {} (has {have})", self.def.resource_name(resource_id)));
                    false
                }
            }
            Condition::CardCount { zone, owner, card_type_id, element_id, comparison, count } => {
                let n = self.count(zone, *owner, card_type_id.as_deref(), element_id.as_deref());
                let ok = match comparison {
                    Comparison::AtLeast => n >= *count as usize,
                    Comparison::AtMost => n <= *count as usize,
                    Comparison::Exactly => n == *count as usize,
                };
                if !ok {
                    fails.push(format!("needs {} (there are {n})", self.describe(c)));
                }
                ok
            }
            Condition::Custom { description, .. } => {
                notes.push(format!("Custom requirement \"{description}\" is not checked yet; custom effects arrive in a later milestone."));
                true
            }
        }
    }

    fn have(&self, resource_id: &str) -> i64 {
        self.s.players[self.player].resources.get(resource_id).copied().unwrap_or(0)
    }

    fn count(&self, zone: &str, owner: Owner, type_id: Option<&str>, element_id: Option<&str>) -> usize {
        let owned = |p: usize| match owner {
            Owner::Mine => p == self.player,
            Owner::Opponent => p != self.player,
            Owner::Any => true,
        };
        self.s
            .zones
            .iter()
            .filter(|z| z.zone_id == zone)
            .flat_map(|z| z.cards.iter().map(move |id| (z, id)))
            .filter_map(|(z, id)| self.s.instances.get(id).map(|i| (z, i)))
            .filter(|(z, i)| owned(z.owner.unwrap_or(i.controller)))
            .filter_map(|(_, i)| self.def.cards.get(&i.card_id))
            .filter(|c| type_id.is_none_or(|t| c.card_type_id == t))
            .filter(|c| element_id.is_none_or(|e| self.def.elements_of(c).iter().any(|x| x == e)))
            .count()
    }

    fn describe(&self, c: &Condition) -> String {
        match c {
            Condition::All { conditions } => conditions.iter().map(|c| self.describe(c)).collect::<Vec<_>>().join(" and "),
            Condition::Any { conditions } => conditions.iter().map(|c| self.describe(c)).collect::<Vec<_>>().join(" or "),
            Condition::Not { condition } => format!("not ({})", self.describe(condition)),
            Condition::ResourceCost { resource_id, amount } => match amount {
                Some(a) => format!("pay {a} {}", self.def.resource_name(resource_id)),
                None => format!("pay the card's {} cost", self.def.resource_name(resource_id)),
            },
            Condition::ResourceAtLeast { resource_id, amount } => {
                format!("at least {amount} {}", self.def.resource_name(resource_id))
            }
            Condition::CardCount { zone, owner, card_type_id, element_id, comparison, count } => {
                let cmp = match comparison {
                    Comparison::AtLeast => "at least",
                    Comparison::AtMost => "at most",
                    Comparison::Exactly => "exactly",
                };
                let mut what = vec![];
                if let Some(e) = element_id {
                    what.push(self.def.element_name(e));
                }
                if let Some(t) = card_type_id {
                    what.push(self.def.type_name(t));
                }
                what.push(if *count == 1 { "card".into() } else { "cards".into() });
                let whose = match owner {
                    Owner::Mine => "your",
                    Owner::Opponent => "an opponent's",
                    Owner::Any => "any player's",
                };
                format!("{cmp} {count} {} in {whose} {}", what.join(" "), self.def.zone_name(zone))
            }
            Condition::Custom { description, .. } => description.clone(),
        }
    }
}
