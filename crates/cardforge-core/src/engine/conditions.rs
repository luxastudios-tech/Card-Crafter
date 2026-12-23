//! Conditions and card filters, evaluated against the match state. Used by
//! summoning requirements (where "this" is the card being played) and by
//! abilities (where "this" is the ability's card).

use super::def::GameDef;
use super::scripts::{self, Call, LuaHost, ScriptCtx};
use super::types::*;
use super::values;
use crate::setup::board::Near;
use crate::setup::model::*;
use std::collections::BTreeMap;

/// What names in a condition refer to.
#[derive(Debug, Clone, Default)]
pub struct Ctx<'a> {
    pub controller: usize,
    pub this: Option<InstanceId>,
    pub trigger: Option<InstanceId>,
    pub each: Option<TargetValue>,
    pub targets: Option<&'a BTreeMap<String, Vec<TargetValue>>>,
    /// The card a played card is placed on (evolution).
    pub onto: Option<InstanceId>,
    /// The card a filter's "only if" condition is looking at.
    pub candidate: Option<InstanceId>,
    /// Playing a card with material requirements: the cards on offer and
    /// those used so far.
    pub materials: Option<&'a std::cell::RefCell<Materials>>,
    /// Numbers made earlier by the ability resolving now.
    pub results: Option<&'a BTreeMap<String, i64>>,
}

/// Materials for playing a card: what the player offered, and which of
/// them requirements have used (with the zone each goes to).
#[derive(Debug, Clone, Default)]
pub struct Materials {
    /// Offered cards; `None`: any matching cards, first found first.
    pub offered: Option<Vec<InstanceId>>,
    pub used: Vec<(InstanceId, String)>,
}

pub struct Eval<'a> {
    pub def: &'a GameDef,
    pub s: &'a MatchState,
    pub ctx: Ctx<'a>,
    /// Runs custom condition effects; `None` where scripts cannot run.
    pub lua: Option<&'a LuaHost>,
}

pub(crate) fn compare(n: i64, cmp: Comparison, v: i64) -> bool {
    match cmp {
        Comparison::AtLeast => n >= v,
        Comparison::AtMost => n <= v,
        Comparison::Exactly => n == v,
    }
}

fn cmp_words(c: Comparison) -> &'static str {
    match c {
        Comparison::AtLeast => "at least",
        Comparison::AtMost => "at most",
        Comparison::Exactly => "exactly",
    }
}

impl Eval<'_> {
    /// Cards a name refers to: "this", "trigger", "each" or a target group.
    pub fn subject(&self, name: &str) -> Vec<InstanceId> {
        let card = |t: &TargetValue| match t {
            TargetValue::Card { instance } => Some(*instance),
            TargetValue::Player { .. } => None,
        };
        match name {
            REF_THIS => self.ctx.this.into_iter().collect(),
            REF_TRIGGER => self.ctx.trigger.into_iter().collect(),
            REF_EACH if self.ctx.each.is_some() => {
                self.ctx.each.as_ref().and_then(card).into_iter().collect()
            }
            REF_CANDIDATE => self.ctx.candidate.into_iter().collect(),
            key => self
                .ctx
                .targets
                .and_then(|t| t.get(key))
                .map(|v| v.iter().filter_map(card).collect())
                .unwrap_or_default(),
        }
    }

    fn this(&self) -> Option<&CardInstance> {
        self.ctx.this.and_then(|t| self.s.instances.get(&t))
    }

    fn all_subjects(&self, name: &str, f: impl Fn(&CardInstance) -> bool) -> bool {
        let ids = self.subject(name);
        !ids.is_empty()
            && ids
                .iter()
                .all(|id| self.s.instances.get(id).is_some_and(&f))
    }

    pub fn player_matches(&self, p: usize, who: FilterOwner) -> bool {
        self.def.is_who(who.into(), self.ctx.controller, p)
    }

    /// Whether a card matches a filter, relative to the controller and "this".
    pub fn matches(&self, inst: &CardInstance, f: &CardFilter) -> bool {
        if inst.attached_to.is_some() {
            return false;
        }
        if f.exclude_self && Some(inst.id) == self.ctx.this {
            return false;
        }
        let zone = &self.s.zones[inst.zone];
        let in_zone = match &f.zone {
            Some(z) => zone.zone_id == *z,
            None => self
                .def
                .zone(&zone.zone_id)
                .is_some_and(|z| z.role == ZoneRole::Play),
        };
        let theirs = if inst.common {
            // A market's cards are neither yours nor an opponent's.
            f.owner == FilterOwner::Any
        } else {
            self.player_matches(inst.controller, f.owner)
        };
        if !in_zone || !theirs {
            return false;
        }
        let Some(card) = self.def.cards.get(&inst.card_id) else {
            return false;
        };
        f.card_type_id
            .as_ref()
            .is_none_or(|t| card.card_type_id == *t)
            && f.card_id.as_ref().is_none_or(|c| inst.card_id == *c)
            && f.element_id
                .as_ref()
                .is_none_or(|e| values::elements(self.def, inst).contains(e))
            && f.keyword_id
                .as_ref()
                .is_none_or(|k| values::has_keyword(self.def, inst, k))
            && f.tag
                .as_ref()
                .is_none_or(|t| values::has_tag(self.def, inst, t))
            && f.field.as_ref().is_none_or(|ft| {
                values::number_value(self.def, inst, &ft.field)
                    .is_some_and(|n| compare(n, ft.comparison, ft.value))
            })
            && f.tapped.is_none_or(|t| inst.tapped == t)
            && f.face_down.is_none_or(|d| inst.face_down == d)
            && f.flipped
                .is_none_or(|d| crate::setup::back::front_of(&inst.card_id).is_some() == d)
            && f.top.is_none_or(|n| {
                zone.cards
                    .iter()
                    .position(|c| *c == inst.id)
                    .is_some_and(|k| k < n as usize)
            })
            && f.exclude.iter().all(|key| {
                self.ctx
                    .targets
                    .and_then(|t| t.get(key))
                    .is_none_or(|list| !list.contains(&TargetValue::Card { instance: inst.id }))
            })
            && f.lane
                .is_none_or(|n| inst.place.is_some_and(|p| p.column + 1 == n))
            && f.near.as_ref().is_none_or(|t| {
                self.subject(&t.of)
                    .iter()
                    .filter_map(|id| self.s.instances.get(id))
                    .any(|of| super::board::near(self.def, self.s, t, of, inst))
            })
            && f.memory.as_ref().is_none_or(|m| {
                self.this()
                    .is_some_and(|t| matches_memory(self.def, t, m, inst))
            })
            && f.condition
                .as_ref()
                .is_none_or(|c| self.candidate_meets(inst, c))
    }

    /// A filter's "only if" condition, with `candidate` naming the card.
    fn candidate_meets(&self, inst: &CardInstance, c: &Condition) -> bool {
        let eval = Eval {
            def: self.def,
            s: self.s,
            ctx: Ctx {
                candidate: Some(inst.id),
                ..self.ctx.clone()
            },
            lua: self.lua,
        };
        let (mut pay, mut fails, mut notes) = (BTreeMap::new(), vec![], vec![]);
        eval.eval(c, &mut pay, &mut fails, &mut notes)
    }

    /// True when the condition holds. Payments it needs are added to `pay`;
    /// unmet parts are described in `fails`, things not checked in `notes`.
    pub fn eval(
        &self,
        c: &Condition,
        pay: &mut BTreeMap<String, i64>,
        fails: &mut Vec<String>,
        notes: &mut Vec<String>,
    ) -> bool {
        let fail = |fails: &mut Vec<String>, text: String| {
            fails.push(text);
            false
        };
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
                    let (mut f, mut n) = (vec![], vec![]);
                    let used = self.materials_used();
                    if self.eval(c, &mut p, &mut f, &mut n) {
                        *pay = p;
                        notes.extend(n);
                        return true;
                    }
                    self.restore_materials(used);
                    branch_fails.push(f.join(" and "));
                }
                fail(
                    fails,
                    format!("one of these is needed: {}", branch_fails.join(", or ")),
                )
            }
            Condition::Not { condition } => {
                let mut p = pay.clone();
                let (mut f, mut n) = (vec![], vec![]);
                let used = self.materials_used();
                let held = self.eval(condition, &mut p, &mut f, &mut n);
                self.restore_materials(used);
                if held {
                    fail(
                        fails,
                        format!("must not be true: {}", self.describe(condition)),
                    )
                } else {
                    true
                }
            }
            Condition::ResourceCost {
                resource_id,
                amount,
            } => {
                let amount = amount.unwrap_or_else(|| {
                    self.ctx
                        .this
                        .and_then(|t| self.s.instances.get(&t))
                        .map(|i| values::resource_cost_in(self.def, self.s, i, resource_id))
                        .unwrap_or(0)
                });
                if amount <= 0 || !self.def.uses_resource(resource_id) {
                    // Nothing to pay, or the rules turned the resource off.
                    return true;
                }
                let have = self.have(resource_id);
                let planned = pay.get(resource_id).copied().unwrap_or(0);
                let min = self
                    .def
                    .resource(resource_id)
                    .map(|r| r.data.min_value)
                    .unwrap_or(0);
                if have - min >= planned + amount {
                    *pay.entry(resource_id.clone()).or_insert(0) += amount;
                    true
                } else {
                    fail(
                        fails,
                        format!(
                            "needs {amount} {} to pay (has {})",
                            self.def.resource_name(resource_id),
                            (have - planned).max(0)
                        ),
                    )
                }
            }
            Condition::ResourceAtLeast {
                resource_id,
                amount,
            } if self.def.uses_resource(resource_id) => {
                let have = self.have(resource_id);
                if have >= *amount {
                    true
                } else {
                    fail(
                        fails,
                        format!(
                            "needs at least {amount} {} (has {have})",
                            self.def.resource_name(resource_id)
                        ),
                    )
                }
            }
            // A resource the rules turned off never holds a requirement back.
            Condition::ResourceAtLeast { .. } => true,
            Condition::CardCount {
                zone,
                owner,
                card_type_id,
                element_id,
                keyword_id,
                comparison,
                count,
            } => {
                let n = self.count(
                    zone,
                    *owner,
                    card_type_id.as_deref(),
                    element_id.as_deref(),
                    keyword_id.as_deref(),
                );
                if compare(n as i64, *comparison, *count as i64) {
                    true
                } else {
                    fail(fails, format!("needs {} (there are {n})", self.describe(c)))
                }
            }
            Condition::ValueCompare {
                subject,
                field,
                comparison,
                value,
            } => {
                let ok = self.all_subjects(subject, |i| {
                    values::number_value(self.def, i, field)
                        .is_some_and(|n| compare(n, *comparison, *value))
                });
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::HasKeyword {
                subject,
                keyword_id,
            } => {
                let ok =
                    self.all_subjects(subject, |i| values::has_keyword(self.def, i, keyword_id));
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::HasTag { subject, tag } => {
                let ok = self.all_subjects(subject, |i| values::has_tag(self.def, i, tag.trim()));
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::HasElement {
                subject,
                element_id,
            } => {
                let ok = self.all_subjects(subject, |i| {
                    values::elements(self.def, i).contains(element_id)
                });
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::InZone { subject, zone } => {
                let ok = self.all_subjects(subject, |i| self.s.zones[i.zone].zone_id == *zone);
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::TurnOf { owner } => {
                let turn = super::teams::turn_seen_by(
                    self.def,
                    self.s.active_player,
                    self.ctx.controller,
                );
                let ok = self.def.is_who(*owner, self.ctx.controller, turn);
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::Counters {
                subject,
                name,
                comparison,
                count,
            } => {
                let ok = self.all_subjects(subject, |i| {
                    compare(
                        i.counters.get(name).copied().unwrap_or(0),
                        *comparison,
                        *count,
                    )
                });
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::CardState {
                subject,
                state,
                value,
            } => {
                let ok = self.all_subjects(subject, |i| card_state(i, *state) == *value);
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::PhaseIs { phase } => {
                let ok = self.def.phase_ids().get(self.s.phase) == Some(phase);
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::PoolAtLeast { element_id, amount } => {
                let have = self.s.players[self.ctx.controller]
                    .pools
                    .get(element_id)
                    .copied()
                    .unwrap_or(0);
                have >= *amount
                    || fail(
                        fails,
                        format!(
                            "needs at least {amount} in the {} pool (has {have})",
                            self.def.pool_name(element_id)
                        ),
                    )
            }
            Condition::ElementRelation {
                from,
                to,
                label,
                first_element_only,
            } => {
                let ok = self.relation(from, to, label, *first_element_only);
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::PlaceOn { filter } => {
                let ok = self
                    .ctx
                    .onto
                    .and_then(|o| self.s.instances.get(&o))
                    .is_some_and(|o| {
                        // The zone is the one the card is played to; check the rest.
                        let f = CardFilter {
                            zone: Some(self.s.zones[o.zone].zone_id.clone()),
                            owner: FilterOwner::Mine,
                            ..filter.clone()
                        };
                        self.matches(o, &f)
                    });
                ok || fail(
                    fails,
                    format!("must be placed on {}", self.describe_filter(filter)),
                )
            }
            Condition::Materials { filter, count, to } => {
                let Some(cell) = self.ctx.materials else {
                    return fail(fails, format!("needs {}", self.describe(c)));
                };
                let mut m = cell.borrow_mut();
                let f = CardFilter {
                    owner: FilterOwner::Mine,
                    ..filter.clone()
                };
                let taken: Vec<InstanceId> = m.used.iter().map(|(i, _)| *i).collect();
                let pool: Vec<InstanceId> = match &m.offered {
                    Some(o) => o.clone(),
                    None => self
                        .s
                        .zones
                        .iter()
                        .flat_map(|z| z.cards.iter().copied())
                        .collect(),
                };
                let found: Vec<InstanceId> = pool
                    .into_iter()
                    .filter(|id| Some(*id) != self.ctx.this && !taken.contains(id))
                    .filter(|id| {
                        self.s
                            .instances
                            .get(id)
                            .is_some_and(|i| self.matches(i, &f))
                    })
                    .take(*count as usize)
                    .collect();
                if found.len() < *count as usize {
                    drop(m);
                    return fail(
                        fails,
                        format!("needs {} (has {})", self.describe(c), found.len()),
                    );
                }
                // An empty zone means the player's discard zone.
                m.used.extend(found.into_iter().map(|i| (i, to.clone())));
                true
            }
            Condition::Result {
                key,
                comparison,
                value,
            } => {
                let n = self.ctx.results.and_then(|r| r.get(key)).copied();
                compare(n.unwrap_or(0), *comparison, *value)
                    || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::Remembers {
                key,
                comparison,
                value,
            } => {
                let ok = match (self.this().and_then(|t| t.memory.get(key)), value) {
                    (Some(Remembered::Number { value: n }), Some(v)) => {
                        compare(*n, *comparison, *v)
                    }
                    (m, v) => m.is_some() && v.is_none(),
                };
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::MatchesMemory {
                subject,
                key,
                same_name,
            } => {
                let test = MemoryTest {
                    key: key.clone(),
                    same_name: *same_name,
                };
                let ok = self.this().is_some_and(|t| {
                    self.all_subjects(subject, |i| matches_memory(self.def, t, &test, i))
                });
                ok || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::MatchState {
                state,
                value,
                comparison,
                amount,
            } => {
                super::states::is(
                    self.def,
                    self.s,
                    state,
                    value.as_deref(),
                    *comparison,
                    *amount,
                ) || fail(fails, format!("needs {}", self.describe(c)))
            }
            Condition::Matching {
                filter,
                comparison,
                count,
            } => {
                let n = self
                    .s
                    .instances
                    .values()
                    .filter(|i| self.matches(i, filter))
                    .count();
                compare(n as i64, *comparison, i64::from(*count))
                    || fail(fails, format!("needs {} (has {n})", self.describe(c)))
            }
            Condition::Custom {
                description,
                effect_id: None,
                ..
            } => {
                notes.push(format!("Custom condition \"{description}\" is only described, so it is not checked; give it a custom condition effect to check it."));
                true
            }
            Condition::Custom {
                description,
                effect_id: Some(id),
                params,
            } => match self.custom_check(id, params) {
                Ok((true, _)) => true,
                Ok((false, reason)) => fail(
                    fails,
                    reason
                        .filter(|r| !r.trim().is_empty())
                        .unwrap_or_else(|| description.clone()),
                ),
                Err(e) => fail(fails, format!("{description}: {e}")),
            },
        }
    }

    fn materials_used(&self) -> usize {
        self.ctx.materials.map_or(0, |m| m.borrow().used.len())
    }

    fn restore_materials(&self, len: usize) {
        if let Some(m) = self.ctx.materials {
            m.borrow_mut().used.truncate(len);
        }
    }

    /// Run a custom condition effect. Read-only and repeatable: its random
    /// numbers come from the match's generator without advancing it.
    fn custom_check(
        &self,
        id: &str,
        params: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<(bool, Option<String>), String> {
        let script = self
            .def
            .script(id)
            .ok_or_else(|| format!("the custom effect \"{id}\" is not installed"))?;
        let host = self
            .lua
            .ok_or_else(|| "custom conditions cannot be checked here".to_string())?;
        let ctx = ScriptCtx {
            controller: self.ctx.controller,
            source: self.ctx.this,
            trigger_card: self.ctx.trigger,
            // A filter's condition hands the card it looks at to the script
            // as its target.
            targets: self
                .ctx
                .each
                .or(self
                    .ctx
                    .candidate
                    .map(|instance| TargetValue::Card { instance }))
                .into_iter()
                .collect(),
            groups: self.ctx.targets.cloned().unwrap_or_default(),
            ..Default::default()
        };
        let out = scripts::run(
            host,
            self.def,
            self.s,
            script,
            Call::Check,
            params,
            &ctx,
            self.s.rng,
        )?;
        Ok(out.verdict.unwrap_or((false, None)))
    }

    fn relation(&self, from: &str, to: &str, label: &str, first_only: bool) -> bool {
        let pick = |id: &InstanceId| -> Vec<String> {
            let els = self
                .s
                .instances
                .get(id)
                .map(|i| values::elements(self.def, i))
                .unwrap_or_default();
            if first_only {
                els.into_iter().take(1).collect()
            } else {
                els
            }
        };
        let a: Vec<String> = self.subject(from).iter().flat_map(pick).collect();
        let b: Vec<String> = self.subject(to).iter().flat_map(pick).collect();
        a.iter().any(|x| {
            self.def.element_data.get(x).is_some_and(|d| {
                b.iter().any(|y| {
                    d.relations
                        .get(y)
                        .is_some_and(|l| l.eq_ignore_ascii_case(label))
                })
            })
        })
    }

    fn have(&self, resource_id: &str) -> i64 {
        self.s.players[self.ctx.controller]
            .resources
            .get(resource_id)
            .copied()
            .unwrap_or(0)
    }

    fn count(
        &self,
        zone: &str,
        owner: Owner,
        type_id: Option<&str>,
        element_id: Option<&str>,
        keyword_id: Option<&str>,
    ) -> usize {
        let who = FilterOwner::from(owner);
        let f = CardFilter {
            zone: Some(zone.to_string()),
            owner: who,
            card_type_id: type_id.map(String::from),
            element_id: element_id.map(String::from),
            keyword_id: keyword_id.map(String::from),
            ..Default::default()
        };
        self.s
            .instances
            .values()
            .filter(|i| self.matches(i, &f))
            .count()
    }

    pub fn describe_filter(&self, f: &CardFilter) -> String {
        let mut what = vec![];
        if let Some(e) = &f.element_id {
            what.push(self.def.element_name(e));
        }
        if let Some(c) = &f.card_id {
            what.push(self.def.card_name(c));
        } else if let Some(t) = &f.card_type_id {
            what.push(self.def.type_name(t));
        }
        what.push("card".into());
        if let Some(k) = &f.keyword_id {
            what.push(format!("with {}", self.def.keyword_name(k)));
        }
        if let Some(t) = &f.tag {
            what.push(format!("tagged {t}"));
        }
        if let Some(n) = &f.near {
            what.push(match n.how {
                Near::SameLane if self.def.rules.board.as_ref().is_some_and(|b| b.is_lanes()) => {
                    "in the same lane".into()
                }
                Near::SameLane => "in the same column".into(),
                Near::SameRow => "in the same row".into(),
                Near::Opposite => "opposite".into(),
                Near::NextTo => "next to it".into(),
                Near::Within => format!("within {} spaces", n.spaces),
            });
        }
        if let Some(n) = f.lane {
            what.push(match &self.def.rules.board {
                Some(b) if b.is_lanes() => format!("in {}", b.lane_name(n.saturating_sub(1))),
                _ => format!("in column {n}"),
            });
        }
        if let Some(c) = &f.condition {
            what.push(format!("where {}", self.describe(c)));
        }
        what.join(" ")
    }

    pub fn describe(&self, c: &Condition) -> String {
        let subj = |s: &str| match s {
            REF_THIS => "this card".to_string(),
            REF_TRIGGER => "that card".to_string(),
            REF_EACH => "each card".to_string(),
            REF_CANDIDATE => "it".to_string(),
            k => format!("the {k} target"),
        };
        match c {
            Condition::All { conditions } => conditions
                .iter()
                .map(|c| self.describe(c))
                .collect::<Vec<_>>()
                .join(" and "),
            Condition::Any { conditions } => conditions
                .iter()
                .map(|c| self.describe(c))
                .collect::<Vec<_>>()
                .join(" or "),
            Condition::Not { condition } => format!("not ({})", self.describe(condition)),
            Condition::ResourceCost {
                resource_id,
                amount,
            } => match amount {
                Some(a) => format!("pay {a} {}", self.def.resource_name(resource_id)),
                None => format!(
                    "pay the card's {} cost",
                    self.def.resource_name(resource_id)
                ),
            },
            Condition::ResourceAtLeast {
                resource_id,
                amount,
            } => format!("at least {amount} {}", self.def.resource_name(resource_id)),
            Condition::CardCount {
                zone,
                owner,
                card_type_id,
                element_id,
                keyword_id,
                comparison,
                count,
            } => {
                let mut what = vec![];
                if let Some(k) = keyword_id {
                    what.push(self.def.keyword_name(k));
                }
                if let Some(e) = element_id {
                    what.push(self.def.element_name(e));
                }
                if let Some(t) = card_type_id {
                    what.push(self.def.type_name(t));
                }
                what.push(if *count == 1 {
                    "card".into()
                } else {
                    "cards".into()
                });
                let whose = match owner {
                    Owner::Mine => "your",
                    Owner::Opponent => "an opponent's",
                    Owner::Ally => "a teammate's",
                    Owner::Team => "your team's",
                    Owner::Any => "any player's",
                };
                format!(
                    "{} {count} {} in {whose} {}",
                    cmp_words(*comparison),
                    what.join(" "),
                    self.def.zone_name(zone)
                )
            }
            Condition::ValueCompare {
                subject,
                field,
                comparison,
                value,
            } => format!(
                "{}'s {field} to be {} {value}",
                subj(subject),
                cmp_words(*comparison)
            ),
            Condition::HasKeyword {
                subject,
                keyword_id,
            } => format!(
                "{} to have {}",
                subj(subject),
                self.def.keyword_name(keyword_id)
            ),
            Condition::HasTag { subject, tag } => {
                format!("{} to be tagged {}", subj(subject), tag.trim())
            }
            Condition::HasElement {
                subject,
                element_id,
            } => format!(
                "{} to be {}",
                subj(subject),
                self.def.element_name(element_id)
            ),
            Condition::InZone { subject, zone } => {
                format!("{} to be in {}", subj(subject), self.def.zone_name(zone))
            }
            Condition::TurnOf { owner } => match owner {
                Owner::Mine => "your turn".into(),
                Owner::Opponent => "an opponent's turn".into(),
                Owner::Ally => "a teammate's turn".into(),
                Owner::Team => "your team's turn".into(),
                Owner::Any => "any turn".into(),
            },
            Condition::PhaseIs { phase } => format!("the {} phase", self.def.phase_name(phase)),
            Condition::Counters {
                subject,
                name,
                comparison,
                count,
            } => format!(
                "{} to have {} {count} {name} counters",
                subj(subject),
                cmp_words(*comparison)
            ),
            Condition::CardState {
                subject,
                state,
                value,
            } => {
                let word = match (state, value) {
                    (CardStateKind::Tapped, true) => "tapped",
                    (CardStateKind::Tapped, false) => "untapped",
                    (CardStateKind::FaceDown, true) => "face down",
                    (CardStateKind::FaceDown, false) => "face up",
                    (CardStateKind::Flipped, true) => "showing its back side",
                    (CardStateKind::Flipped, false) => "showing its front",
                };
                format!("{} to be {word}", subj(subject))
            }
            Condition::PoolAtLeast { element_id, amount } => format!(
                "at least {amount} in the {} pool",
                self.def.pool_name(element_id)
            ),
            Condition::ElementRelation {
                from, to, label, ..
            } => format!("{} to be \"{label}\" against {}", subj(from), subj(to)),
            Condition::PlaceOn { filter } => format!("placed on {}", self.describe_filter(filter)),
            Condition::Materials { filter, count, to } => {
                let f = CardFilter {
                    owner: FilterOwner::Mine,
                    ..filter.clone()
                };
                let to = if to.is_empty() {
                    String::new()
                } else {
                    format!(", sent to {}", self.def.zone_name(to))
                };
                format!(
                    "{count} material{} ({}){to}",
                    if *count == 1 { "" } else { "s" },
                    self.describe_filter(&f)
                )
            }
            Condition::Result {
                key,
                comparison,
                value,
            } => format!(
                "the {} result to be {} {value}",
                key.replace('_', " "),
                cmp_words(*comparison)
            ),
            Condition::Remembers {
                key,
                comparison,
                value,
            } => {
                let what = key.replace('_', " ");
                match value {
                    Some(v) => format!(
                        "this card's remembered {what} to be {} {v}",
                        cmp_words(*comparison)
                    ),
                    None => format!("this card to remember a {what}"),
                }
            }
            Condition::MatchesMemory { subject, key, .. } => format!(
                "{} to match this card's remembered {}",
                subj(subject),
                key.replace('_', " ")
            ),
            Condition::MatchState {
                state,
                value,
                comparison,
                amount,
            } => {
                let name = super::states::name(self.def, state);
                match value {
                    Some(v) => {
                        let word = super::states::find(self.def, state)
                            .and_then(|d| d.values.iter().find(|x| x.id == *v))
                            .map_or(v.as_str(), |x| x.name.as_str());
                        format!("{name} to be {word}")
                    }
                    None => format!(
                        "{name} to be {} {}",
                        cmp_words(*comparison),
                        amount.unwrap_or(0)
                    ),
                }
            }
            Condition::Matching {
                filter,
                comparison,
                count,
            } => format!(
                "{} {count} {}{}",
                cmp_words(*comparison),
                match filter.owner {
                    FilterOwner::Mine => "of your ",
                    FilterOwner::Opponent => "opposing ",
                    FilterOwner::Ally => "of your teammates' ",
                    FilterOwner::Team => "of your team's ",
                    FilterOwner::Any => "",
                },
                self.describe_filter(filter)
            ),
            Condition::Custom { description, .. } => description.clone(),
        }
    }
}

/// Whether a card is in a state.
pub(crate) fn card_state(i: &CardInstance, state: CardStateKind) -> bool {
    match state {
        CardStateKind::Tapped => i.tapped,
        CardStateKind::FaceDown => i.face_down,
        CardStateKind::Flipped => crate::setup::back::front_of(&i.card_id).is_some(),
    }
}

/// Whether a card matches what another card remembers.
pub(crate) fn matches_memory(
    def: &GameDef,
    holder: &CardInstance,
    test: &MemoryTest,
    x: &CardInstance,
) -> bool {
    match holder.memory.get(&test.key) {
        None | Some(Remembered::Number { .. }) => false,
        Some(Remembered::Element { id }) => values::elements(def, x).contains(id),
        Some(Remembered::CardType { id }) => def
            .cards
            .get(&x.card_id)
            .is_some_and(|c| c.card_type_id == *id),
        Some(Remembered::Targets { cards, .. }) if test.same_name && !cards.is_empty() => {
            let id = crate::setup::back::front_of(&x.card_id).unwrap_or(&x.card_id);
            cards.iter().any(|c| c == id)
        }
        Some(Remembered::Targets { list, .. }) => list.iter().any(|t| match t {
            TargetValue::Card { instance } => *instance == x.id,
            TargetValue::Player { player } => *player == x.controller,
        }),
    }
}
