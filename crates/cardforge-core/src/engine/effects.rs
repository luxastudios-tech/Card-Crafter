//! Running ability steps and the official built-in effects. Each built-in
//! is described in [`crate::effects::catalog`] the same way a custom effect
//! describes itself, so parameters arrive here already checked. Custom
//! effects (Lua) run through [`super::scripts`].

use super::conditions::{Ctx, Eval};
use super::types::*;
use super::{values, GameDef, MoveCause, Runner};
use crate::effects::catalog;
use crate::setup::model::*;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What the steps of one ability are running with.
#[derive(Debug, Clone, Default)]
pub struct Exec {
    pub controller: usize,
    pub source: Option<InstanceId>,
    pub trigger_card: Option<InstanceId>,
    pub trigger_player: Option<usize>,
    /// The damage dealt in the event that set this off (`$damage`).
    pub trigger_amount: Option<i64>,
    pub targets: BTreeMap<String, Vec<TargetValue>>,
    /// Keyword parameter values.
    pub params: Map<String, Value>,
    pub each: Option<TargetValue>,
    /// Set when running an ongoing ability (its id): changes are rebuilt
    /// after every action and make no log entries.
    pub ongoing: Option<String>,
    /// Answers to the ability's "you may" and "choose one" steps.
    pub decisions: BTreeMap<String, usize>,
    /// The stack entry this ability responds to (see `cardforge.negate`).
    pub responds_to: Option<u32>,
    /// The id of the ability whose steps run (set for abilities resolving
    /// from the stack; their actions are reported with `EffectApplied`).
    pub ability: Option<String>,
    /// Which time of each "repeat" around this step it is ("#2"), so every
    /// time has its own answers to decisions.
    pub path: String,
}

/// A "you may" or "choose one" inside "if" or "for each", reached while
/// the ability resolves without an answer yet: the ability stops, the match
/// goes back to just before it resolved, and the player is asked.
#[derive(Debug, Clone)]
pub(crate) struct Paused {
    /// The answer's key in the ability's decisions.
    pub key: String,
    pub player: usize,
    pub prompt: String,
    pub labels: Vec<String>,
    /// The other players must not learn the answer yet.
    pub secret: bool,
    /// The spaces of the board the labels stand for, when it picks one.
    pub spaces: Vec<Option<Space>>,
}

impl Exec {
    /// A decision's key: inside "for each", one answer per target.
    pub(crate) fn decision_key(&self, key: &str) -> String {
        let key = format!("{key}{}", self.path);
        match &self.each {
            Some(TargetValue::Card { instance }) => format!("{key}@c{instance}"),
            Some(TargetValue::Player { player }) => format!("{key}@p{player}"),
            None => key,
        }
    }
}

/// The value at which a card field counts as lethal: the highest "at or
/// below" of the state checks on that field that send cards to a
/// discard zone (default 0).
pub(crate) fn lethal_at(def: &GameDef, field: &str) -> i64 {
    def.rules
        .state_checks
        .iter()
        .filter(|c| c.field == field)
        .filter(|c| def.zone(&c.move_to).map(|z| z.role) == Some(ZoneRole::Discard))
        .map(|c| c.at_or_below)
        .max()
        .unwrap_or(0)
}

fn int(v: Option<&Value>) -> i64 {
    v.and_then(super::def::number).unwrap_or(0)
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
}

impl Runner<'_> {
    fn emit_damage(
        &mut self,
        source: Option<InstanceId>,
        card: Option<InstanceId>,
        player: Option<usize>,
        amount: i64,
    ) {
        let id_of = |r: &Self, i: Option<InstanceId>| {
            i.and_then(|i| r.s.instances.get(&i))
                .map(|x| x.card_id.clone())
        };
        let (source_card_id, card_id) = (id_of(self, source), id_of(self, card));
        self.emit(Event::Damaged {
            source,
            source_card_id,
            instance: card,
            card_id,
            player,
            amount,
        });
    }

    /// A prompt asked inside "for each" names the target it is about.
    pub(crate) fn each_prompt(&self, prompt: String, ex: &Exec) -> String {
        match &ex.each {
            Some(TargetValue::Card { instance }) => {
                let name = self
                    .s
                    .instances
                    .get(instance)
                    .map(|i| self.def.card_name(&i.card_id))
                    .unwrap_or_else(|| "a card".into());
                format!("{prompt} ({name})")
            }
            Some(TargetValue::Player { player }) => format!("{prompt} (Player {})", player + 1),
            None => prompt,
        }
    }

    pub(crate) fn exec_steps(&mut self, steps: &[Step], ex: &Exec) {
        for step in steps {
            if self.s.status != Status::Playing || self.pause.is_some() {
                return;
            }
            match step {
                Step::Effect {
                    effect,
                    params,
                    target,
                } => {
                    if !ex.path.is_empty() && !self.spend_repeat() {
                        return;
                    }
                    let targets = self.resolve_ref(
                        target.as_deref().unwrap_or_else(|| {
                            catalog::builtin(effect)
                                .map(|e| e.default_target())
                                .unwrap_or(REF_THIS)
                        }),
                        ex,
                    );
                    let params = self.resolve_params(effect, params, ex);
                    if let (None, Some(ability)) = (&ex.ongoing, &ex.ability) {
                        let card_id = ex
                            .source
                            .and_then(|s| self.s.instances.get(&s))
                            .map(|i| i.card_id.clone());
                        self.emit(Event::EffectApplied {
                            source: ex.source,
                            card_id,
                            controller: ex.controller,
                            ability: ability.clone(),
                            effect: effect.clone(),
                            targets: targets.clone(),
                        });
                    }
                    self.run_effect(effect, &params, &targets, ex);
                }
                Step::If {
                    condition,
                    then,
                    otherwise,
                } => {
                    let ok = self.holds(condition, ex);
                    self.exec_steps(if ok { then } else { otherwise }, ex);
                }
                Step::ForEach { target, steps } => {
                    for v in self.resolve_ref(target, ex) {
                        let inner = Exec {
                            each: Some(v),
                            ..ex.clone()
                        };
                        self.exec_steps(steps, &inner);
                    }
                }
                Step::CoinFlip { heads, tails } => {
                    let won = super::rng::below(&mut self.s.rng, 2) == 0;
                    let side = if won { "heads" } else { "tails" };
                    self.note(format!("Coin flip: {side}."));
                    self.luck.push(side.into());
                    self.exec_steps(if won { heads } else { tails }, ex);
                }
                Step::May {
                    key,
                    prompt,
                    steps,
                    otherwise,
                    ..
                } => {
                    let k = ex.decision_key(key);
                    if !ex.decisions.contains_key(&k) && self.resolving && ex.ongoing.is_none() {
                        let prompt = if prompt.is_empty() {
                            "Do you want to?".to_string()
                        } else {
                            prompt.clone()
                        };
                        self.pause = Some(Paused {
                            spaces: vec![],
                            secret: false,
                            key: k,
                            player: ex.controller,
                            prompt: self.each_prompt(prompt, ex),
                            labels: vec!["Yes".into(), "No".into()],
                        });
                        return;
                    }
                    let yes = ex.decisions.get(&k) == Some(&0);
                    self.exec_steps(if yes { steps } else { otherwise }, ex);
                }
                Step::ChooseOne {
                    key,
                    prompt,
                    chooser,
                    options,
                } => {
                    let k = ex.decision_key(key);
                    let mut pick = ex.decisions.get(&k).copied();
                    if pick.is_none() && self.resolving && ex.ongoing.is_none() {
                        if *chooser == Chooser::Random || options.len() < 2 {
                            let i = super::rng::below(&mut self.s.rng, options.len().max(1) as u64)
                                as usize;
                            if let Some(o) = options.get(i) {
                                self.note(format!("\"{}\" was chosen at random.", o.label));
                            }
                            pick = Some(i);
                        } else {
                            let player = if *chooser == Chooser::Opponent {
                                self.opponent_of(ex.controller)
                            } else {
                                ex.controller
                            };
                            let prompt = if prompt.is_empty() {
                                "Choose one".to_string()
                            } else {
                                prompt.clone()
                            };
                            self.pause = Some(Paused {
                                spaces: vec![],
                                secret: false,
                                key: k,
                                player,
                                prompt: self.each_prompt(prompt, ex),
                                labels: options.iter().map(|o| o.label.clone()).collect(),
                            });
                            return;
                        }
                    }
                    if let Some(o) = pick.and_then(|i| options.get(i)) {
                        self.exec_steps(&o.steps, ex);
                    }
                }
                Step::RollDice {
                    key,
                    count,
                    sides,
                    plus,
                    keep,
                } => self.roll_dice(key, [count, sides], plus.as_ref(), *keep, ex),
                Step::RandomTable { key, rows } => self.random_table(key, rows, ex),
                Step::Repeat { .. } => self.repeat(step, ex),
                Step::Later { when, steps } => self.do_later(when, steps, ex),
                Step::Remember { key, what } => self.remember(key, what, ex),
                Step::SetState { state, change } => self.state_step(state, change, ex),
                Step::MoveOnBoard { .. } => self.move_on_board(step, ex),
                Step::Bid { .. } => self.bid(step, ex),
                Step::Vote { .. } => self.vote(step, ex),
                Step::SecretPick { .. } => self.secret_pick(step, ex),
            }
        }
    }

    /// What a name in a step refers to.
    pub(crate) fn resolve_ref(&self, name: &str, ex: &Exec) -> Vec<TargetValue> {
        let card = |i: Option<InstanceId>| {
            i.filter(|i| self.s.instances.contains_key(i))
                .map(|instance| TargetValue::Card { instance })
                .into_iter()
                .collect()
        };
        match name {
            REF_THIS => card(ex.source),
            REF_TRIGGER => card(ex.trigger_card),
            REF_CONTROLLER => vec![TargetValue::Player {
                player: ex.controller,
            }],
            REF_OPPONENT | REF_ALLIES | REF_TEAM => (0..self.s.players.len())
                .filter(|p| {
                    let who = match name {
                        REF_OPPONENT => Owner::Opponent,
                        REF_ALLIES => Owner::Ally,
                        _ => Owner::Team,
                    };
                    self.def.is_who(who, ex.controller, *p) && self.s.players[*p].outcome.is_none()
                })
                .map(|player| TargetValue::Player { player })
                .collect(),
            REF_TRIGGER_PLAYER => ex
                .trigger_player
                .map(|player| TargetValue::Player { player })
                .into_iter()
                .collect(),
            REF_EACH if ex.each.is_some() => ex.each.into_iter().collect(),
            key => match key.strip_prefix(MEMORY_TARGET) {
                Some(k) => self.remembered_targets(ex.source, k),
                None => ex.targets.get(key).cloned().unwrap_or_default(),
            },
        }
    }

    /// Fill in `$param` and `$field` references and the effect's defaults.
    pub(crate) fn resolve_params(
        &self,
        effect: &str,
        params: &Map<String, Value>,
        ex: &Exec,
    ) -> Map<String, Value> {
        let mut out = Map::new();
        for (k, v) in params {
            let resolved = match v.as_object() {
                Some(o) if o.contains_key("$param") => o
                    .get("$param")
                    .and_then(|p| p.as_str())
                    .and_then(|p| ex.params.get(p))
                    .cloned(),
                Some(o) if o.contains_key("$field") => {
                    let field = o.get("$field").and_then(|f| f.as_str()).unwrap_or_default();
                    let of = o.get("of").and_then(|f| f.as_str()).unwrap_or(REF_THIS);
                    self.resolve_ref(of, ex)
                        .iter()
                        .find_map(|t| match t {
                            TargetValue::Card { instance } => self.s.instances.get(instance),
                            TargetValue::Player { .. } => None,
                        })
                        .and_then(|i| values::number_value(self.def, i, field))
                        .map(Value::from)
                }
                Some(o) if o.contains_key(crate::setup::ability::EXCESS_REF) => {
                    Some(Value::from(self.last_excess))
                }
                Some(o) if o.contains_key(crate::setup::ability::DAMAGE_REF) => {
                    Some(Value::from(ex.trigger_amount.unwrap_or(0)))
                }
                Some(o) if o.contains_key(RESULT_REF) => {
                    let key = o
                        .get(RESULT_REF)
                        .and_then(|k| k.as_str())
                        .unwrap_or_default();
                    Some(Value::from(self.results.get(key).copied().unwrap_or(0)))
                }
                Some(o) if o.contains_key(MEMORY_REF) => {
                    let key = o
                        .get(MEMORY_REF)
                        .and_then(|k| k.as_str())
                        .unwrap_or_default();
                    match self.memory_of(ex.source, key) {
                        Some(Remembered::Number { value }) => Some(Value::from(*value)),
                        Some(Remembered::Element { id } | Remembered::CardType { id }) => {
                            Some(Value::from(id.clone()))
                        }
                        _ => None,
                    }
                }
                Some(o) if o.contains_key(STATE_REF) => {
                    let id = o.get(STATE_REF).and_then(|k| k.as_str());
                    let n = id.and_then(|id| super::states::number(self.def, &self.s, id));
                    Some(Value::from(n.unwrap_or(0)))
                }
                Some(o) if o.contains_key(X_REF) => {
                    let of = o.get(X_REF).and_then(|f| f.as_str()).unwrap_or(REF_THIS);
                    let paid = ex.decisions.get(X_DECISION).map(|n| *n as i64);
                    let card_x = |name: &str| {
                        self.resolve_ref(name, ex).iter().find_map(|t| match t {
                            TargetValue::Card { instance } => {
                                self.s.instances.get(instance).map(|i| i.x.unwrap_or(0))
                            }
                            TargetValue::Player { .. } => None,
                        })
                    };
                    let v = if of == X_ABILITY {
                        paid.or_else(|| card_x(REF_THIS))
                    } else {
                        card_x(of)
                    };
                    Some(Value::from(v.unwrap_or(0)))
                }
                Some(o) if o.contains_key(COUNT_REF) => {
                    let filter = count_filter(v).unwrap_or_default();
                    let eval = super::conditions::Eval {
                        def: self.def,
                        s: &self.s,
                        ctx: super::conditions::Ctx {
                            controller: ex.controller,
                            this: ex.source,
                            ..Default::default()
                        },
                        lua: None,
                    };
                    let n = self
                        .s
                        .instances
                        .values()
                        .filter(|i| eval.matches(i, &filter))
                        .count();
                    Some(Value::from(n as i64))
                }
                Some(o) if o.contains_key(crate::setup::ability::COUNTERS_REF) => {
                    let name = o
                        .get(crate::setup::ability::COUNTERS_REF)
                        .and_then(|f| f.as_str())
                        .unwrap_or_default();
                    let of = o.get("of").and_then(|f| f.as_str()).unwrap_or(REF_THIS);
                    self.resolve_ref(of, ex)
                        .iter()
                        .find_map(|t| match t {
                            TargetValue::Card { instance } => self.s.instances.get(instance),
                            TargetValue::Player { .. } => None,
                        })
                        .map(|i| Value::from(i.counters.get(name).copied().unwrap_or(0)))
                }
                Some(o) if o.contains_key(crate::setup::ability::ELEMENT_CHOICE_REF) => {
                    crate::setup::ability::element_choice(v).and_then(|list| {
                        let pick = ex
                            .decisions
                            .get(&crate::setup::ability::element_choice_key(&list))
                            .copied()
                            .unwrap_or(0);
                        list.get(pick).or(list.first()).cloned().map(Value::from)
                    })
                }
                Some(o) if o.contains_key(ELEMENT_REF) => {
                    let of = o
                        .get(ELEMENT_REF)
                        .and_then(|f| f.as_str())
                        .unwrap_or(REF_THIS);
                    let pick = ex
                        .decisions
                        .get(&element_decision_key(of))
                        .copied()
                        .unwrap_or(0);
                    self.resolve_ref(of, ex)
                        .iter()
                        .find_map(|t| match t {
                            TargetValue::Card { instance } => self.s.instances.get(instance),
                            TargetValue::Player { .. } => None,
                        })
                        .map(|i| values::elements(self.def, i))
                        .and_then(|els| match els.get(pick).or(els.first()) {
                            Some(e) => Some(e.clone()),
                            // A card with no element fills the colorless pool.
                            None if effect == "cardforge.modify-pool" => {
                                Some(ANY_ELEMENT.to_string())
                            }
                            None => None,
                        })
                        .map(Value::from)
                }
                _ => Some(v.clone()),
            };
            if let Some(r) = resolved {
                out.insert(k.clone(), r);
            }
        }
        if let Some(info) = catalog::builtin(effect) {
            for p in &info.params {
                if !out.contains_key(p.key) {
                    if let Some(d) = &p.default {
                        out.insert(p.key.to_string(), d.clone());
                    }
                }
            }
        }
        out
    }

    fn cards(t: &[TargetValue]) -> Vec<InstanceId> {
        t.iter()
            .filter_map(|t| {
                if let TargetValue::Card { instance } = t {
                    Some(*instance)
                } else {
                    None
                }
            })
            .collect()
    }

    fn players(t: &[TargetValue]) -> Vec<usize> {
        t.iter()
            .filter_map(|t| {
                if let TargetValue::Player { player } = t {
                    Some(*player)
                } else {
                    None
                }
            })
            .collect()
    }

    fn add_modifier(&mut self, id: InstanceId, kind: ModKind, p: &Map<String, Value>, ex: &Exec) {
        let (until, origin, mid) = self.lasting(p, ex);
        if let Some(i) = self.s.instances.get_mut(&id) {
            i.modifiers.push(Modifier {
                id: mid,
                kind,
                until,
                origin,
            });
        }
    }

    /// How long a lasting change made now lasts, where it comes from, and
    /// its id (0 for ongoing changes, which are rebuilt every time).
    fn lasting(&mut self, p: &Map<String, Value>, ex: &Exec) -> (Until, ModOrigin, u64) {
        match &ex.ongoing {
            Some(ability) => (
                Until::Permanent,
                ModOrigin::Ongoing {
                    source: ex.source.unwrap_or(0),
                    ability: ability.clone(),
                },
                0,
            ),
            None => {
                let d: Duration = p
                    .get("duration")
                    .and_then(|d| serde_json::from_value(d.clone()).ok())
                    .unwrap_or_default();
                (
                    self.until(d, ex.source),
                    ModOrigin::Effect { source: ex.source },
                    self.next_modifier_id(),
                )
            }
        }
    }

    /// Add a modifier that changes a value, with a log entry when it shows.
    fn modify_value(
        &mut self,
        id: InstanceId,
        field: &str,
        kind: ModKind,
        p: &Map<String, Value>,
        ex: &Exec,
    ) {
        let Some(inst) = self.s.instances.get(&id) else {
            return;
        };
        let from = values::value(self.def, inst, field).unwrap_or(Value::Null);
        self.add_modifier(id, kind, p, ex);
        if ex.ongoing.is_none() {
            self.value_changed(id, field, from);
        }
    }

    pub(crate) fn value_changed(&mut self, id: InstanceId, field: &str, from: Value) {
        let Some(inst) = self.s.instances.get(&id) else {
            return;
        };
        let to = values::value(self.def, inst, field).unwrap_or(Value::Null);
        if from != to {
            let card_id = Some(inst.card_id.clone());
            self.emit(Event::ValueChanged {
                instance: Some(id),
                card_id,
                field: field.to_string(),
                from,
                to,
            });
        }
    }

    /// Change a card's base value (damage and healing last until it leaves play).
    fn change_base(&mut self, id: InstanceId, field: &str, delta: i64, cap: bool) {
        let Some(inst) = self.s.instances.get(&id) else {
            return;
        };
        let from = values::value(self.def, inst, field).unwrap_or(Value::Null);
        let base = values::base_value(self.def, inst, field)
            .as_ref()
            .and_then(super::def::number)
            .unwrap_or(0);
        let printed = self
            .def
            .cards
            .get(&inst.card_id)
            .and_then(|c| c.values.get(field))
            .and_then(super::def::number);
        let mut next = base.saturating_add(delta);
        if cap && delta > 0 {
            if let Some(p) = printed {
                next = next.min(p.max(base));
            }
        }
        if let Some(i) = self.s.instances.get_mut(&id) {
            if printed == Some(next) {
                i.overrides.remove(field);
            } else {
                i.overrides.insert(field.to_string(), Value::from(next));
            }
        }
        self.value_changed(id, field, from);
    }

    fn zone_for(&self, zone: Option<&str>, player: usize) -> Option<usize> {
        zone.and_then(|z| self.zone_index(z, Some(player)))
    }

    fn discard_of(&self, id: InstanceId) -> Option<usize> {
        // A market's card that nobody bought has nobody's discard to go to.
        let inst = self.s.instances.get(&id).filter(|i| !i.common)?;
        self.discard_zone(inst.owner).ok()
    }

    /// While an ability resolves: when several "instead" changes fit the
    /// move a step is about to make, the card's controller picks one (the
    /// ability stops and asks, then runs again with the answer). True when
    /// it stopped to ask.
    fn ask_replacement(&mut self, id: InstanceId, to: usize, ex: &Exec) -> bool {
        let Some(from) = self.s.instances.get(&id).map(|i| i.zone) else {
            return false;
        };
        let fits = self.fitting_replacements(id, from, to);
        if fits.len() < 2 {
            return false;
        }
        let key = ex.decision_key(&format!("replace:{id}"));
        match ex.decisions.get(&key) {
            Some(&i) => {
                let k = fits.get(i).map(|f| f.0);
                if let Some(inst) = self.s.instances.get_mut(&id) {
                    inst.replace_pick = k;
                }
                false
            }
            None if self.resolving && ex.ongoing.is_none() => {
                let player = self.s.instances[&id].controller;
                let name = self.public_name(id);
                self.pause = Some(Paused {
                    spaces: vec![],
                    secret: false,
                    key,
                    player,
                    prompt: format!(
                        "Several \"instead\" effects apply to {name}. Choose the one that happens."
                    ),
                    labels: fits.iter().map(|f| self.replacement_label(&f.1)).collect(),
                });
                true
            }
            None => false,
        }
    }

    fn put(&mut self, id: InstanceId, zone: usize, pos: Position) {
        if self
            .s
            .instances
            .get(&id)
            .is_some_and(|i| i.attached_to.is_some())
        {
            self.detach(id);
        }
        self.move_card(id, zone, pos, MoveCause::Effect);
    }

    pub(crate) fn run_effect(
        &mut self,
        effect: &str,
        p: &Map<String, Value>,
        targets: &[TargetValue],
        ex: &Exec,
    ) {
        let cards = Self::cards(targets);
        let players = Self::players(targets);
        let amount = int(p.get("amount"));
        match effect {
            "cardforge.damage" | "cardforge.heal" => {
                let heal = effect == "cardforge.heal";
                let delta = if heal { amount.max(0) } else { -amount.max(0) };
                let cap = heal && p.get("cap").and_then(|c| c.as_bool()).unwrap_or(true);
                // "Dealt by": the card the damage counts as coming from
                // (default: this ability's card), such as the defender
                // striking back in combat.
                let (source, by) = if heal {
                    (ex.source, ex.controller)
                } else {
                    self.damage_source(p, ex)
                };
                let mut trample = !heal
                    && p.get("excessToController")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                // A card with "excess damage goes through" (trample)
                // tramples with every hit, onto its resource.
                // Fighting back does not (the combat system).
                let stops = p.get("noExcess") == Some(&Value::Bool(true));
                let card_trample = if heal || stops {
                    None
                } else {
                    source.and_then(|s| self.s.instances.get(&s)).and_then(|i| {
                        i.modifiers.iter().find_map(|m| match &m.kind {
                            ModKind::Trample { resource } => Some(resource.clone()),
                            _ => None,
                        })
                    })
                };
                if card_trample.is_some() {
                    trample = true;
                }
                if !heal {
                    self.last_excess = 0;
                }
                let mut excess_hits: Vec<(usize, i64)> = vec![];
                match text(p.get("field")) {
                    Some(f) => {
                        for c in &cards {
                            let delta = if heal {
                                delta
                            } else {
                                let dealt = self.element_damage(source, *c, -delta);
                                -self.prevent_damage(*c, dealt, by)
                            };
                            if delta != 0 {
                                let before = self
                                    .s
                                    .instances
                                    .get(c)
                                    .and_then(|i| values::number_value(self.def, i, &f));
                                self.change_base(*c, &f, delta, cap);
                                if !heal {
                                    self.emit_damage(source, Some(*c), None, -delta);
                                    if let Some(before) = before {
                                        let lethal_at = lethal_at(self.def, &f);
                                        // What it took to bring the field to the lethal value;
                                        // the rest is excess.
                                        let needed = (before - lethal_at).max(0);
                                        let excess = (-delta - needed).max(0);
                                        if excess > 0 {
                                            self.last_excess += excess;
                                            if let Some(i) = self.s.instances.get(c) {
                                                excess_hits.push((i.controller, excess));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    None if !cards.is_empty() => {
                        self.note("An effect could not change a card: it names no card field.")
                    }
                    None => {}
                }
                // A trampling card with no resource on the step uses its own.
                let resource = text(p.get("resource"))
                    .or_else(|| card_trample.clone().filter(|_| !excess_hits.is_empty()));
                match resource {
                    Some(r) => {
                        for pl in &players {
                            let have = self.s.players[*pl].resources.get(&r).copied().unwrap_or(0);
                            self.set_resource(*pl, &r, have.saturating_add(delta));
                            if !heal && delta != 0 {
                                self.emit_damage(source, None, Some(*pl), -delta);
                            }
                        }
                        // Trample: damage past lethal hits the card's controller.
                        if trample {
                            for (pl, n) in excess_hits {
                                if self.s.players[pl].outcome.is_some() {
                                    continue;
                                }
                                let have =
                                    self.s.players[pl].resources.get(&r).copied().unwrap_or(0);
                                self.set_resource(pl, &r, have.saturating_sub(n));
                                self.emit_damage(source, None, Some(pl), n);
                            }
                        }
                    }
                    None if !players.is_empty() || trample && !excess_hits.is_empty() => {
                        self.note("An effect could not change a player: it names no resource.")
                    }
                    None => {}
                }
            }
            "cardforge.modify-value" => {
                let Some(f) = text(p.get("field")) else {
                    return;
                };
                for c in cards {
                    self.modify_value(
                        c,
                        &f,
                        ModKind::AddValue {
                            field: f.clone(),
                            amount,
                        },
                        p,
                        ex,
                    );
                }
            }
            "cardforge.set-value" => {
                let Some(f) = text(p.get("field")) else {
                    return;
                };
                let value = int(p.get("value"));
                for c in cards {
                    self.modify_value(
                        c,
                        &f,
                        ModKind::SetValue {
                            field: f.clone(),
                            value,
                        },
                        p,
                        ex,
                    );
                }
            }
            "cardforge.modify-cost" => {
                let signed = if text(p.get("mode")).as_deref() == Some("increase") {
                    amount
                } else {
                    -amount
                };
                let kind = ModKind::Cost {
                    resource: text(p.get("resource")),
                    element: text(p.get("element")),
                    amount: signed,
                };
                for c in cards {
                    self.add_modifier(c, kind.clone(), p, ex);
                }
                if !players.is_empty() {
                    let uses = p.get("uses").map(|u| int(Some(u))).unwrap_or(1);
                    let (until, origin, id) = self.lasting(p, ex);
                    for pl in players {
                        let change = PlayerCostChange {
                            id,
                            resource: text(p.get("resource")),
                            element: text(p.get("element")),
                            amount: signed,
                            card_type: text(p.get("cardType")),
                            uses: (uses > 0 && ex.ongoing.is_none()).then_some(uses.min(99) as u32),
                            until: until.clone(),
                            origin: origin.clone(),
                        };
                        self.s.players[pl].cost_changes.push(change);
                    }
                }
            }
            "cardforge.draw" => {
                let count = int(p.get("count")).clamp(0, 100) as u32;
                for pl in players {
                    self.draw(pl, count, MoveCause::Draw);
                }
            }
            "cardforge.discard" => {
                for c in cards {
                    if let Some(z) = self.discard_of(c) {
                        if self.ask_replacement(c, z, ex) {
                            return;
                        }
                        self.put(c, z, Position::Top);
                    }
                }
                let count = int(p.get("count")).clamp(0, 100) as usize;
                for pl in players {
                    let (Some(hand), Ok(discard)) = (
                        self.zone_index(&self.def.hand_zone, Some(pl)),
                        self.discard_zone(pl),
                    ) else {
                        continue;
                    };
                    for _ in 0..count {
                        let n = self.s.zones[hand].cards.len();
                        if n == 0 {
                            break;
                        }
                        let k = super::rng::below(&mut self.s.rng, n as u64) as usize;
                        let id = self.s.zones[hand].cards[k];
                        self.move_card(id, discard, Position::Top, MoveCause::Discard);
                    }
                }
            }
            "cardforge.move" => {
                let pos = match text(p.get("position")).as_deref() {
                    Some("bottom") => Position::Bottom,
                    Some("random") => Position::Random,
                    _ => Position::Top,
                };
                let side_of = text(p.get("side"));
                let mut cards = cards;
                if text(p.get("order")).as_deref() == Some("chooser") && cards.len() > 1 {
                    // The ability's controller puts them in order: one pick per
                    // place, from the top down.
                    let mut left = cards.clone();
                    let mut ordered = vec![];
                    let first = cards[0];
                    for k in 0..cards.len() - 1 {
                        let key = ex.decision_key(&format!("order:{first}:{k}"));
                        match ex.decisions.get(&key) {
                            Some(&i) if i < left.len() => ordered.push(left.remove(i)),
                            _ if self.resolving && ex.ongoing.is_none() => {
                                let labels = left
                                    .iter()
                                    .map(|c| {
                                        self.s
                                            .instances
                                            .get(c)
                                            .map(|i| self.def.card_name(&i.card_id))
                                            .unwrap_or_default()
                                    })
                                    .collect();
                                self.pause = Some(Paused {
                                    spaces: vec![],
                                    secret: false,
                                    key,
                                    player: ex.controller,
                                    prompt: format!(
                                        "Put the cards in order: choose card {} from the top",
                                        k + 1
                                    ),
                                    labels,
                                });
                                return;
                            }
                            _ => ordered.push(left.remove(0)),
                        }
                    }
                    ordered.extend(left);
                    // Putting each on top reverses them, so the first pick ends on top.
                    if pos == Position::Top {
                        ordered.reverse();
                    }
                    cards = ordered;
                }
                for c in cards {
                    let Some(i) = self.s.instances.get(&c) else {
                        continue;
                    };
                    let side = match side_of.as_deref() {
                        Some("controller") => i.controller,
                        // The ability's controller: takes the card for them,
                        // such as from an opponent's hand into theirs.
                        Some("you") => ex.controller,
                        _ if i.common => ex.controller,
                        _ => i.owner,
                    };
                    if let Some(z) = self.zone_for(text(p.get("to")).as_deref(), side) {
                        if self.ask_replacement(c, z, ex) {
                            return;
                        }
                        self.put(c, z, pos);
                        // A card moved to a player's own zone is theirs to use.
                        if self.s.zones[z].owner == Some(side) {
                            if let Some(i) = self.s.instances.get_mut(&c).filter(|i| i.zone == z) {
                                i.controller = side;
                            }
                        }
                    }
                }
            }
            "cardforge.destroy" => {
                for c in cards {
                    if self.s.instances.get(&c).is_some_and(|i| {
                        values::protected(
                            self.def,
                            i,
                            Protection::Indestructible,
                            Some(ex.controller),
                        )
                    }) {
                        let name = self.public_name(c);
                        self.note(format!("{name} can't be destroyed."));
                        continue;
                    }
                    if let Some(z) = self.discard_of(c) {
                        if self.ask_replacement(c, z, ex) {
                            return;
                        }
                        self.put(c, z, Position::Top);
                    }
                }
            }
            "cardforge.sacrifice" => {
                for c in cards {
                    let Some(i) = self.s.instances.get(&c) else {
                        continue;
                    };
                    if i.controller != ex.controller || i.common {
                        continue;
                    }
                    let owner = i.owner;
                    let z = match text(p.get("to")) {
                        Some(z) => self.zone_index(&z, Some(owner)),
                        None => self.discard_of(c),
                    };
                    if let Some(z) = z {
                        self.put(c, z, Position::Top);
                    }
                }
            }
            "cardforge.attach" => {
                let onto = text(p.get("onto"))
                    .map(|r| Self::cards(&self.resolve_ref(&r, ex)))
                    .unwrap_or_default();
                let Some(&host) = onto.first() else {
                    self.note("An attach effect found no card to attach to.");
                    return;
                };
                // Cards in a hand, a deck or a discard pile can't hold others.
                let role = self
                    .s
                    .instances
                    .get(&host)
                    .and_then(|h| self.def.zone(&self.s.zones[h.zone].zone_id))
                    .map(|z| z.role);
                if matches!(
                    role,
                    Some(ZoneRole::Hand | ZoneRole::Deck | ZoneRole::Discard)
                ) {
                    self.note("Nothing was attached: the card to attach to has left play.");
                    return;
                }
                for c in cards {
                    // Never onto itself or onto a card attached (however
                    // deep) to it: that would be a circle.
                    if self.is_attached_under(host, c) {
                        continue;
                    }
                    self.attach(c, host);
                }
            }
            "cardforge.detach" => {
                for c in cards {
                    if self
                        .s
                        .instances
                        .get(&c)
                        .is_none_or(|i| i.attached_to.is_none())
                    {
                        continue;
                    }
                    self.detach(c);
                    let owner = self.s.instances[&c].owner;
                    let z = match text(p.get("to")) {
                        Some(z) => self.zone_index(&z, Some(owner)),
                        None => self.discard_of(c),
                    };
                    if let Some(z) = z {
                        self.move_card(c, z, Position::Top, MoveCause::Effect);
                    }
                }
            }
            "cardforge.summon" => {
                let check = p
                    .get("checkRequirements")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                for c in cards {
                    self.summon(c, text(p.get("to")).as_deref(), check, ex.controller);
                }
            }
            "cardforge.play-card" => {
                let pay = p.get("payCosts").and_then(|v| v.as_bool()).unwrap_or(false);
                let to = text(p.get("to"));
                for c in cards {
                    let Some(owner) = self.s.instances.get(&c).map(|i| i.owner) else {
                        continue;
                    };
                    let player = match text(p.get("playedBy")).as_deref() {
                        Some("opponent") => self.opponent_of(ex.controller),
                        Some("owner") => owner,
                        _ => ex.controller,
                    };
                    self.play_by_effect(player, c, to.as_deref(), pay);
                }
            }
            "cardforge.create-token" => {
                let Some(card_id) = text(p.get("card")) else {
                    return;
                };
                if !self.def.cards.contains_key(&card_id) {
                    self.note("A token effect names a card that no longer exists.");
                    return;
                }
                let zone = text(p.get("zone"));
                let count = int(p.get("count")).clamp(1, 20);
                for pl in players {
                    self.make_tokens(pl, &card_id, zone.as_deref(), count as u32);
                }
            }
            "cardforge.add-keyword" | "cardforge.remove-keyword" => {
                let Some(keyword) = text(p.get("keyword")) else {
                    return;
                };
                let gained = effect == "cardforge.add-keyword";
                let kind = if gained {
                    ModKind::GrantKeyword {
                        keyword: keyword.clone(),
                        values: p
                            .get("values")
                            .and_then(|v| v.as_object())
                            .cloned()
                            .unwrap_or_default(),
                    }
                } else {
                    ModKind::RemoveKeyword {
                        keyword: keyword.clone(),
                    }
                };
                let group = self
                    .def
                    .keyword(&keyword)
                    .map(|k| k.status_group.trim().to_lowercase())
                    .filter(|g| gained && !g.is_empty());
                for c in cards {
                    if let Some(g) = &group {
                        self.clear_status_group(c, g, &keyword, ex);
                    }
                    let Some(i) = self.s.instances.get(&c) else {
                        continue;
                    };
                    let had = values::has_keyword(self.def, i, &keyword);
                    self.add_modifier(c, kind.clone(), p, ex);
                    if ex.ongoing.is_none() && had != gained {
                        let card_id = Some(self.s.instances[&c].card_id.clone());
                        self.emit(Event::KeywordChanged {
                            instance: Some(c),
                            card_id,
                            keyword: keyword.clone(),
                            gained,
                        });
                    }
                }
            }
            "cardforge.modify-resource" => {
                let Some(r) = text(p.get("resource")) else {
                    return;
                };
                for pl in players {
                    let have = self.s.players[pl].resources.get(&r).copied().unwrap_or(0);
                    let next = match text(p.get("mode")).as_deref() {
                        Some("subtract") => have.saturating_sub(amount),
                        Some("set") => amount,
                        _ => have.saturating_add(amount),
                    };
                    self.set_resource(pl, &r, next);
                }
            }
            "cardforge.modify-pool" => {
                let Some(e) = text(p.get("element")) else {
                    return;
                };
                for pl in players {
                    let have = self.s.players[pl].pools.get(&e).copied().unwrap_or(0);
                    let next = match text(p.get("mode")).as_deref() {
                        Some("subtract") => have.saturating_sub(amount),
                        Some("set") => amount,
                        _ => have.saturating_add(amount),
                    };
                    self.set_pool(pl, &e, next);
                }
            }
            "cardforge.tap" | "cardforge.turn-face" => {
                let (state, value) = if effect == "cardforge.tap" {
                    (
                        CardStateKind::Tapped,
                        text(p.get("mode")).as_deref() != Some("untap"),
                    )
                } else {
                    (
                        CardStateKind::FaceDown,
                        text(p.get("side")).as_deref() != Some("up"),
                    )
                };
                for c in cards {
                    self.set_card_state(c, state, value);
                }
            }
            "cardforge.go-to-phase" => {
                if self.s.next_turn.is_some() {
                    self.note("The turn is already ending, so \"go to phase\" did nothing.");
                    return;
                }
                let phase = match text(p.get("phase")) {
                    None => None,
                    Some(id) => match self.def.phase_ids().iter().position(|x| *x == id) {
                        Some(i) if i > self.s.phase => Some(i),
                        Some(_) => {
                            self.note(format!(
                                "The turn is already past {}, so \"go to phase\" did nothing.",
                                self.def.phase_name(&id)
                            ));
                            return;
                        }
                        None => {
                            self.note(format!("There is no phase \"{id}\" in this game, so \"go to phase\" did nothing."));
                            return;
                        }
                    },
                };
                self.s.goto = Some(GoTo {
                    turn: self.s.turn,
                    phase,
                });
            }
            "cardforge.negate" => self.negate(p, ex),
            "cardforge.shuffle" => {
                let Some(zone) = text(p.get("zone")) else {
                    return;
                };
                for pl in players {
                    if let Some(z) = self.zone_index(&zone, Some(pl)) {
                        self.shuffle(z);
                    }
                }
            }
            "cardforge.flip" => {
                let side = text(p.get("side"));
                for c in cards {
                    let Some(i) = self.s.instances.get(&c) else {
                        continue;
                    };
                    let flipped = crate::setup::back::front_of(&i.card_id).is_some();
                    let to_back = match side.as_deref() {
                        Some("back") => true,
                        Some("front") => false,
                        _ => !flipped,
                    };
                    if to_back == flipped {
                        continue;
                    }
                    let before = i.card_id.clone();
                    self.flip(c, to_back);
                    if self
                        .s
                        .instances
                        .get(&c)
                        .is_some_and(|i| i.card_id == before)
                    {
                        let name = self.public_name(c);
                        self.note(format!("{name} has no other side to flip to."));
                    }
                }
            }
            "cardforge.become-copy" => {
                let model = match text(p.get("of")) {
                    Some(r) => Self::cards(&self.resolve_ref(&r, ex))
                        .first()
                        .and_then(|i| self.s.instances.get(i))
                        .map(|i| i.card_id.clone()),
                    None => text(p.get("card")).filter(|c| self.def.cards.contains_key(c)),
                };
                let Some(model) = model else {
                    self.note("A copy effect found no card to copy.");
                    return;
                };
                for c in cards {
                    let Some(i) = self.s.instances.get_mut(&c) else {
                        continue;
                    };
                    if i.card_id == model {
                        continue;
                    }
                    if i.copied_from.is_none() {
                        i.copied_from = Some(i.card_id.clone());
                    }
                    i.card_id = model.clone();
                    let before = self.public_name(c);
                    let after = self.def.card_name(&model);
                    self.note(format!("{before} became a copy of {after}."));
                }
            }
            "cardforge.copy-ability" => {
                let Some(target) = ex.responds_to else {
                    self.note("There was nothing to copy.");
                    return;
                };
                let Some(e) = self.s.stack.iter().find(|e| e.id == target).cloned() else {
                    self.note("The ability to copy has already resolved.");
                    return;
                };
                if e.after_play.is_some() {
                    self.note("There was no ability to copy.");
                    return;
                }
                let name = self.ability_name(&e);
                let copy = StackEntry {
                    id: self.next_entry_id(),
                    controller: ex.controller,
                    responds_to: None,
                    answered: false,
                    results: BTreeMap::new(),
                    secrets: BTreeMap::new(),
                    ..e
                };
                self.note(format!("{name} was copied."));
                self.s.stack.push(copy);
            }
            "cardforge.replace" => {
                let when = match text(p.get("when")).as_deref() {
                    Some("leavesPlay") => ReplaceWhen::LeavesPlay,
                    Some("discarded") => ReplaceWhen::Discarded,
                    _ => ReplaceWhen::Destroyed,
                };
                let kind = ModKind::Replace {
                    when,
                    instead: text(p.get("instead")),
                    once: ex.ongoing.is_none()
                        && p.get("once").and_then(|v| v.as_bool()).unwrap_or(false),
                };
                for c in cards {
                    self.add_modifier(c, kind.clone(), p, ex);
                }
            }
            "cardforge.replace-player" => {
                let when = match text(p.get("when")).as_deref() {
                    Some("toDiscard") => PlayerReplaceWhen::ToDiscard,
                    _ => PlayerReplaceWhen::Draw,
                };
                let (until, origin, id) = self.lasting(p, ex);
                for pl in players {
                    let r = PlayerReplacement {
                        id,
                        when,
                        instead: text(p.get("instead")),
                        once: ex.ongoing.is_none()
                            && p.get("once").and_then(|v| v.as_bool()).unwrap_or(false),
                        until: until.clone(),
                        origin: origin.clone(),
                    };
                    self.s.players[pl].replacements.push(r);
                }
            }
            "cardforge.playable" => {
                let kind = ModKind::Playable {
                    after_play: text(p.get("afterPlay")),
                };
                for c in cards {
                    self.add_modifier(c, kind.clone(), p, ex);
                }
            }
            "cardforge.extra-turn" => {
                let count = int(p.get("count")).clamp(1, 5) as usize;
                for pl in players {
                    for _ in 0..count {
                        if self.s.extra_turns.len() < 20 {
                            self.s.extra_turns.push(pl);
                        }
                    }
                    self.note(format!(
                        "Player {} will take {} after this one.",
                        pl + 1,
                        if count == 1 {
                            "an extra turn".to_string()
                        } else {
                            format!("{count} extra turns")
                        }
                    ));
                }
            }
            "cardforge.extra-phase" => {
                let count = int(p.get("count")).clamp(1, 5) as usize;
                let Some(id) = text(p.get("phase")) else {
                    return;
                };
                let Some(i) = self.def.phase_ids().iter().position(|x| *x == id) else {
                    self.note(format!(
                        "There is no phase \"{id}\" in this game, so \"extra phase\" did nothing."
                    ));
                    return;
                };
                if self.s.next_turn.is_some() {
                    self.note("The turn is already ending, so \"extra phase\" did nothing.");
                    return;
                }
                for _ in 0..count {
                    if self.s.extra_phases.len() < 10 {
                        self.s.extra_phases.push(i);
                    }
                }
                self.note(format!(
                    "After this phase comes an extra {} phase.",
                    self.def.phase_name(&id)
                ));
            }
            "cardforge.mill" => {
                let count = int(p.get("count")).clamp(0, 100) as usize;
                let from = text(p.get("from")).unwrap_or_else(|| self.def.deck_zone.clone());
                for pl in players {
                    let Some(src) = self.zone_index(&from, Some(pl)) else {
                        continue;
                    };
                    let dest = match text(p.get("to")) {
                        Some(z) => self.zone_index(&z, Some(pl)),
                        None => self.discard_zone(pl).ok(),
                    };
                    let Some(dest) = dest.filter(|d| *d != src) else {
                        continue;
                    };
                    for _ in 0..count {
                        let Some(&id) = self.s.zones[src].cards.first() else {
                            break;
                        };
                        self.put(id, dest, Position::Top);
                    }
                }
            }
            "cardforge.reveal" => {
                let card_ids: Vec<String> = cards
                    .iter()
                    .filter_map(|c| self.s.instances.get(c).map(|i| i.card_id.clone()))
                    .collect();
                if card_ids.is_empty() {
                    return;
                }
                self.emit(Event::CardsRevealed {
                    player: ex.controller,
                    cards: cards.clone(),
                    card_ids,
                });
            }
            "cardforge.protect" => {
                let protection = match text(p.get("protection")).as_deref() {
                    Some("indestructible") => Protection::Indestructible,
                    Some("preventDamage") => Protection::PreventDamage,
                    _ => Protection::Untargetable,
                };
                let kind = ModKind::Protect {
                    protection,
                    from_opponents: text(p.get("from")).as_deref() != Some("anyone"),
                    amount: amount.max(0),
                    // An ongoing shield would be rebuilt after every action,
                    // so ongoing protection always works on every hit.
                    shield: ex.ongoing.is_none()
                        && protection == Protection::PreventDamage
                        && amount > 0
                        && p.get("shield").and_then(|v| v.as_bool()).unwrap_or(false),
                    stat_lethal: protection == Protection::Indestructible
                        && p.get("statLethal")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                };
                for c in cards {
                    self.add_modifier(c, kind.clone(), p, ex);
                }
            }
            "cardforge.gain-control" => {
                let player = match text(p.get("to")).as_deref() {
                    Some("opponent") => self.opponent_of(ex.controller),
                    _ => ex.controller,
                };
                for c in cards {
                    self.add_modifier(c, ModKind::Control { player }, p, ex);
                }
            }
            "cardforge.restrict" => {
                let kind = match text(p.get("what")).as_deref() {
                    Some("block") => ModKind::Restrict {
                        what: Restriction::Block,
                    },
                    Some("beBlocked") => ModKind::Evasion {
                        unless_keyword: text(p.get("unlessKeyword")),
                    },
                    _ => ModKind::Restrict {
                        what: Restriction::Attack,
                    },
                };
                for c in cards {
                    self.add_modifier(c, kind.clone(), p, ex);
                }
            }
            "cardforge.combat-trait" => {
                let Some(what) = text(p.get("trait"))
                    .as_deref()
                    .and_then(crate::setup::combat::CombatTrait::parse)
                else {
                    return;
                };
                for c in cards {
                    self.add_modifier(c, ModKind::Combat { what }, p, ex);
                }
            }
            "cardforge.trample" => {
                let Some(resource) = text(p.get("resource")) else {
                    return;
                };
                for c in cards {
                    self.add_modifier(
                        c,
                        ModKind::Trample {
                            resource: resource.clone(),
                        },
                        p,
                        ex,
                    );
                }
            }
            "cardforge.counter" => {
                let Some(name) = text(p.get("name")) else {
                    return;
                };
                for c in cards {
                    let Some(i) = self.s.instances.get_mut(&c) else {
                        continue;
                    };
                    let from = i.counters.get(&name).copied().unwrap_or(0);
                    let to = from.saturating_add(amount).max(0);
                    if to == 0 {
                        i.counters.remove(&name);
                    } else {
                        i.counters.insert(name.clone(), to);
                    }
                    if from != to {
                        let card_id = Some(i.card_id.clone());
                        self.emit(Event::CounterChanged {
                            instance: Some(c),
                            card_id,
                            name: name.clone(),
                            from,
                            to,
                        });
                    }
                }
            }
            other => {
                if ex.ongoing.is_none() {
                    self.run_custom(other, p, targets, ex);
                }
            }
        }
    }

    /// Remove the other statuses of a group that effects gave a card,
    /// before it gets `keeping`.
    fn clear_status_group(&mut self, id: InstanceId, group: &str, keeping: &str, ex: &Exec) {
        if ex.ongoing.is_some() {
            return;
        }
        let Some(inst) = self.s.instances.get(&id) else {
            return;
        };
        let in_group = |k: &str| {
            k != keeping
                && self
                    .def
                    .keyword(k)
                    .is_some_and(|d| d.status_group.trim().to_lowercase() == group)
        };
        let gone: Vec<String> = inst
            .modifiers
            .iter()
            .filter_map(|m| match (&m.kind, &m.origin) {
                (ModKind::GrantKeyword { keyword, .. }, ModOrigin::Effect { .. })
                    if in_group(keyword) =>
                {
                    Some(keyword.clone())
                }
                _ => None,
            })
            .collect();
        if gone.is_empty() {
            return;
        }
        let i = self.s.instances.get_mut(&id).expect("instance exists");
        i.modifiers.retain(|m| {
            !matches!((&m.kind, &m.origin), (ModKind::GrantKeyword { keyword, .. }, ModOrigin::Effect { .. }) if gone.contains(keyword))
        });
        let card_id = i.card_id.clone();
        let still: Vec<bool> = gone
            .iter()
            .map(|k| values::has_keyword(self.def, &self.s.instances[&id], k))
            .collect();
        for (k, has) in gone.into_iter().zip(still) {
            if !has {
                self.emit(Event::KeywordChanged {
                    instance: Some(id),
                    card_id: Some(card_id.clone()),
                    keyword: k,
                    gained: false,
                });
            }
        }
    }

    /// Damage after the game's element interaction rules: each label
    /// between the source card's elements and the damaged card's elements
    /// applies once (multiplying first, then adding and subtracting).
    pub(crate) fn element_damage(
        &mut self,
        source: Option<InstanceId>,
        target: InstanceId,
        amount: i64,
    ) -> i64 {
        let rules = &self.def.rules.element_damage;
        if rules.is_empty() || amount <= 0 {
            return amount;
        }
        let (Some(a), Some(b)) = (
            source.and_then(|s| self.s.instances.get(&s)),
            self.s.instances.get(&target),
        ) else {
            return amount;
        };
        let (from, to) = (values::elements(self.def, a), values::elements(self.def, b));
        let mut labels: Vec<String> = vec![];
        for x in &from {
            let Some(d) = self.def.element_data.get(x) else {
                continue;
            };
            for y in &to {
                if let Some(l) = d.relations.get(y) {
                    let l = l.to_lowercase();
                    if !labels.contains(&l) {
                        labels.push(l);
                    }
                }
            }
        }
        let fits: Vec<&ElementDamage> = rules
            .iter()
            .filter(|r| labels.contains(&r.label.to_lowercase()))
            .collect();
        if fits.is_empty() {
            return amount;
        }
        let mut n = amount;
        for r in fits.iter().filter(|r| r.change == DamageChange::Multiply) {
            n = n.saturating_mul(r.amount) / 100;
        }
        for r in &fits {
            match r.change {
                DamageChange::Add => n = n.saturating_add(r.amount),
                DamageChange::Subtract => n = n.saturating_sub(r.amount),
                _ => {}
            }
        }
        if fits.iter().any(|r| r.change == DamageChange::Prevent) {
            n = 0;
        }
        let n = n.max(0);
        if n != amount {
            let (sa, sb) = (self.public_name(a.id), self.public_name(target));
            let words: Vec<String> = fits.iter().map(|r| format!("\"{}\"", r.label)).collect();
            self.note(format!(
                "{sa} is {} against {sb}: {amount} damage became {n}.",
                words.join(" and ")
            ));
        }
        n
    }

    /// The card a "Deal damage" step counts as dealt by, and the player who
    /// deals it: `dealtBy` names a target (default: this ability's card).
    fn damage_source(&self, p: &Map<String, Value>, ex: &Exec) -> (Option<InstanceId>, usize) {
        let Some(name) = text(p.get("dealtBy")) else {
            return (ex.source, ex.controller);
        };
        let card = self
            .resolve_ref(&name, ex)
            .into_iter()
            .find_map(|t| match t {
                TargetValue::Card { instance } => Some(instance),
                TargetValue::Player { .. } => None,
            });
        match card {
            Some(c) => {
                let by = self
                    .s
                    .instances
                    .get(&c)
                    .map(|i| i.controller)
                    .unwrap_or(ex.controller);
                (Some(c), by)
            }
            None => (ex.source, ex.controller),
        }
    }

    /// How much of `amount` damage dealt by `by`'s effect gets through to
    /// a card, after its damage protection. Shields are used up.
    pub(crate) fn prevent_damage(&mut self, id: InstanceId, amount: i64, by: usize) -> i64 {
        let Some(inst) = self.s.instances.get_mut(&id) else {
            return amount;
        };
        let controller = inst.controller;
        let mut left = amount.max(0);
        let mut used_up = vec![];
        for (k, m) in inst.modifiers.iter_mut().enumerate() {
            if left == 0 {
                break;
            }
            let ModKind::Protect {
                protection: Protection::PreventDamage,
                from_opponents,
                amount: n,
                shield,
                ..
            } = &mut m.kind
            else {
                continue;
            };
            if *from_opponents && self.def.allied(by, controller) {
                continue;
            }
            if *n == 0 {
                left = 0;
            } else if *shield {
                let stop = (*n).min(left);
                left -= stop;
                *n -= stop;
                if *n == 0 {
                    used_up.push(k);
                }
            } else {
                left = left.saturating_sub(*n);
            }
        }
        for k in used_up.into_iter().rev() {
            inst.modifiers.remove(k);
        }
        let stopped = amount.max(0) - left;
        if stopped > 0 {
            let name = self.public_name(id);
            self.note(format!("{stopped} damage to {name} was prevented."));
        }
        left
    }

    /// A card's name for a log line every player reads: face-down cards
    /// and cards in zones that are not public are not named.
    pub(crate) fn public_name(&self, id: InstanceId) -> String {
        let Some(i) = self.s.instances.get(&id) else {
            return "a card".into();
        };
        let public = self
            .def
            .zone(&self.s.zones[i.zone].zone_id)
            .is_some_and(|z| z.visibility == Visibility::Public);
        if i.face_down {
            "a face-down card".into()
        } else if !public {
            "a card".into()
        } else {
            self.def.card_name(&i.card_id)
        }
    }

    /// Make cards that were in no deck, straight into a player's zone (the
    /// first one the card can be played to, when none is named).
    pub(crate) fn make_tokens(
        &mut self,
        player: usize,
        card_id: &str,
        zone: Option<&str>,
        count: u32,
    ) {
        let Some(card) = self.def.cards.get(card_id) else {
            return;
        };
        let first = self.def.play_zones(card).first().cloned();
        let Some(z) = self.zone_for(zone.or(first.as_deref()), player) else {
            return;
        };
        for _ in 0..count {
            let id = self.s.next_instance;
            self.s.next_instance += 1;
            self.s.instances.insert(
                id,
                CardInstance {
                    token: true,
                    ..CardInstance::new(id, card_id.to_string(), player, z)
                },
            );
            self.s.zones[z].cards.push(id);
            let to = self.zone_ref(z);
            self.emit(Event::TokenCreated {
                instance: Some(id),
                card_id: Some(card_id.to_string()),
                player,
                to,
            });
        }
    }

    /// Put a card into play without playing it.
    fn summon(&mut self, id: InstanceId, zone: Option<&str>, check: bool, controller: usize) {
        let Some(inst) = self.s.instances.get(&id).cloned() else {
            return;
        };
        let Some(card) = self.def.cards.get(&inst.card_id) else {
            return;
        };
        let Some(zone_id) = zone
            .map(String::from)
            .or_else(|| self.def.play_zones(card).first().cloned())
        else {
            return;
        };
        let Some(z) = self.zone_index(&zone_id, Some(controller)) else {
            return;
        };
        if z == inst.zone {
            return;
        }
        let mut pay = BTreeMap::new();
        if check {
            let eval = Eval {
                def: self.def,
                s: &self.s,
                ctx: Ctx {
                    controller,
                    this: Some(id),
                    ..Default::default()
                },
                lua: Some(&self.lua),
            };
            let (mut fails, mut notes) = (vec![], vec![]);
            for rid in self.def.requirement_ids(card) {
                if let Some((name, req)) = self.def.requirements.get(&rid) {
                    let mut f = vec![];
                    if !eval.eval(&req.condition, &mut pay, &mut f, &mut notes) {
                        fails.push(format!("{name}: {}", f.join("; ")));
                    }
                }
            }
            if !fails.is_empty() {
                let name = self.def.card_name(&inst.card_id);
                self.note(format!(
                    "{name} could not be summoned: {}.",
                    fails.join("; ")
                ));
                return;
            }
        }
        for (r, n) in pay {
            let have = self.s.players[controller]
                .resources
                .get(&r)
                .copied()
                .unwrap_or(0);
            self.set_resource(controller, &r, have - n);
        }
        if inst.attached_to.is_some() {
            self.detach(id);
        }
        self.move_card(id, z, Position::Bottom, MoveCause::Effect);
        // Not when it could not go there (a leader that never leaves its
        // zone).
        if let Some(i) = self.s.instances.get_mut(&id).filter(|i| i.zone == z) {
            i.controller = controller;
        }
    }

    /// Whether `card` is `above`, or attached to it directly or through
    /// other cards.
    fn is_attached_under(&self, card: InstanceId, above: InstanceId) -> bool {
        let mut at = Some(card);
        let mut left = self.s.instances.len();
        while let Some(c) = at {
            if c == above {
                return true;
            }
            if left == 0 {
                return false;
            }
            left -= 1;
            at = self.s.instances.get(&c).and_then(|i| i.attached_to);
        }
        false
    }

    /// Attach a card to another; it moves to the host's zone and with it.
    pub(crate) fn attach(&mut self, id: InstanceId, host: InstanceId) {
        let Some(hz) = self.s.instances.get(&host).map(|h| h.zone) else {
            return;
        };
        if self.s.instances.get(&id).is_some_and(|i| i.zone != hz) {
            self.move_card(id, hz, Position::Bottom, MoveCause::Attached);
        }
        // Something else can happen to the move (an "instead" effect, a
        // leader that never leaves its zone): then it is not attached.
        let host_zone = self.s.instances.get(&host).map(|h| h.zone);
        let Some(i) = self.s.instances.get_mut(&id) else {
            return;
        };
        if Some(i.zone) != host_zone {
            self.detach(id);
            return;
        }
        i.attached_to = Some(host);
        let card_id = Some(i.card_id.clone());
        self.emit(Event::CardAttached {
            instance: Some(id),
            card_id,
            to: host,
        });
    }

    pub(crate) fn detach(&mut self, id: InstanceId) {
        let Some(i) = self.s.instances.get_mut(&id) else {
            return;
        };
        if i.attached_to.take().is_some() {
            let card_id = Some(i.card_id.clone());
            self.emit(Event::CardDetached {
                instance: Some(id),
                card_id,
            });
        }
    }
}

impl Runner<'_> {
    /// `cardforge.negate`: cancel the stack entry this ability responds to.
    fn negate(&mut self, p: &Map<String, Value>, ex: &Exec) {
        let Some(target) = ex.responds_to else {
            self.note("There was nothing to negate.");
            return;
        };
        let Some(pos) = self.s.stack.iter().position(|e| e.id == target) else {
            self.note(
                "The ability it responded to has already resolved, so there was nothing to negate.",
            );
            return;
        };
        let e = self.s.stack[pos].clone();
        let name = self.ability_name(&e);
        if text(p.get("whose")).as_deref() != Some("any")
            && self.def.allied(e.controller, ex.controller)
        {
            self.note(format!(
                "{name} is not an opponent's, so it was not negated."
            ));
            return;
        }
        let card = e.source.and_then(|s| self.s.instances.get(&s)).cloned();
        if let Some(t) = text(p.get("cardType")) {
            let matches = card
                .as_ref()
                .and_then(|i| self.def.cards.get(&i.card_id))
                .is_some_and(|c| c.card_type_id == t);
            if !matches {
                self.note(format!(
                    "{name} is not from a {} card, so it was not negated.",
                    self.def.type_name(&t)
                ));
                return;
            }
        }
        self.s.stack.remove(pos);
        self.emit(Event::AbilityFizzled {
            source: e.source,
            card_id: card.as_ref().map(|i| i.card_id.clone()),
            ability: name,
            reason: "it was negated".into(),
        });
        if let (Some(zone), Some(i)) = (text(p.get("moveTo")), card) {
            let shared = self.def.zone(&zone).is_some_and(|z| z.shared);
            let owner = if shared { None } else { Some(i.owner) };
            if let Some(to) = self.zone_index(&zone, owner) {
                if i.zone != to {
                    self.detach(i.id);
                    self.move_card(i.id, to, Position::Top, MoveCause::Effect);
                }
            }
        }
    }
}
