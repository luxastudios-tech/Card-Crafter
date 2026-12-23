//! Steps that are more than one effect: dice, random tables, "repeat",
//! steps done later, and what a card remembers. The plain ones ("if", "for
//! each", "you may"...) are in [`super::effects`].

use super::conditions::{Ctx, Eval};
use super::effects::{Exec, Paused};
use super::types::*;
use super::{rng, Runner};
use crate::setup::model::*;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Most dice in one roll, and most sides of a die.
pub const MAX_DICE: i64 = 50;
pub const MAX_SIDES: i64 = 1_000;

/// How much all "repeat" steps of one ability may do each time it resolves
/// (times started plus effects run), so repeats inside repeats end.
pub(crate) const REPEAT_BUDGET: u32 = 2_000;

/// Most groups of steps waiting for a later moment.
const MAX_SCHEDULED: usize = 100;

/// Most dice, table rows and coins named when a player is asked something.
const LUCK_SHOWN: usize = 8;

impl Runner<'_> {
    /// Conditions and filters as a step sees them.
    pub(crate) fn eval_for<'a>(&'a self, ex: &'a Exec) -> Eval<'a> {
        Eval {
            def: self.def,
            s: &self.s,
            ctx: Ctx {
                controller: ex.controller,
                this: ex.source,
                trigger: ex.trigger_card,
                each: ex.each,
                targets: Some(&ex.targets),
                results: Some(&self.results),
                ..Default::default()
            },
            lua: Some(&self.lua),
        }
    }

    /// Whether a condition holds for a step.
    pub(crate) fn holds(&self, condition: &Condition, ex: &Exec) -> bool {
        let (mut p, mut f, mut n) = (BTreeMap::new(), vec![], vec![]);
        self.eval_for(ex).eval(condition, &mut p, &mut f, &mut n)
    }

    /// A number setting of a step: a number, or a reference to one.
    pub(crate) fn number_of(&self, v: &Value, ex: &Exec) -> i64 {
        let mut one = Map::new();
        one.insert("n".into(), v.clone());
        self.resolve_params("", &one, ex)
            .get("n")
            .and_then(super::def::number)
            .unwrap_or(0)
    }

    pub(crate) fn luck_so_far(&self) -> Option<String> {
        if self.luck.is_empty() {
            return None;
        }
        let from = self.luck.len().saturating_sub(LUCK_SHOWN);
        Some(self.luck[from..].join(", "))
    }

    // ------------------------------------------------------------ luck

    pub(crate) fn roll_dice(
        &mut self,
        key: &str,
        [count, sides]: [&Value; 2],
        plus: Option<&Value>,
        keep: DiceKeep,
        ex: &Exec,
    ) {
        let count = self.number_of(count, ex).clamp(0, MAX_DICE);
        let sides = self.number_of(sides, ex).clamp(1, MAX_SIDES);
        let plus = plus.map(|p| self.number_of(p, ex)).unwrap_or(0);
        let rolls: Vec<i64> = (0..count)
            .map(|_| rng::below(&mut self.s.rng, sides as u64) as i64 + 1)
            .collect();
        let kept = match keep {
            DiceKeep::All => rolls.iter().sum(),
            DiceKeep::Highest => rolls.iter().copied().max().unwrap_or(0),
            DiceKeep::Lowest => rolls.iter().copied().min().unwrap_or(0),
        };
        let total = kept.saturating_add(plus);
        self.results.insert(key.to_string(), total);
        self.luck.push(format!("rolled {total}"));
        self.emit(Event::DiceRolled {
            player: ex.controller,
            sides,
            rolls,
            plus,
            total,
        });
    }

    pub(crate) fn random_table(&mut self, key: &str, rows: &[TableRow], ex: &Exec) {
        let all: u64 = rows.iter().map(|r| r.weight as u64).sum();
        if all == 0 {
            return;
        }
        let mut at = rng::below(&mut self.s.rng, all);
        for (i, row) in rows.iter().enumerate() {
            let weight = row.weight as u64;
            if at >= weight {
                at -= weight;
                continue;
            }
            if !key.is_empty() {
                self.results.insert(key.to_string(), i as i64 + 1);
            }
            self.luck.push(format!("\"{}\"", row.label));
            self.emit(Event::TableDrawn {
                player: ex.controller,
                label: row.label.clone(),
            });
            self.exec_steps(&row.steps, ex);
            return;
        }
    }

    // ------------------------------------------------------------ repeat

    /// Take one from what "repeat" steps may still do. False when nothing
    /// is left, which stops them.
    pub(crate) fn spend_repeat(&mut self) -> bool {
        if self.repeat_budget == 0 {
            return false;
        }
        self.repeat_budget -= 1;
        if self.repeat_budget == 0 {
            self.note("A repeating ability was stopped: it did too much at once.");
        }
        self.repeat_budget > 0
    }

    pub(crate) fn repeat(&mut self, step: &Step, ex: &Exec) {
        let Step::Repeat {
            key,
            times,
            until,
            check_first,
            ask,
            max,
            steps,
        } = step
        else {
            return;
        };
        let most = (*max).clamp(1, MAX_REPEATS) as i64;
        let wanted = times
            .as_ref()
            .map(|t| self.number_of(t, ex).clamp(0, MAX_REPEATS as i64));
        // A number of times needs no limit of its own.
        let last = wanted.unwrap_or(most);
        if last == 0 || (*check_first && until.as_ref().is_some_and(|c| self.holds(c, ex))) {
            return;
        }
        for time in 1..=last {
            if !self.spend_repeat() {
                return;
            }
            if !key.is_empty() {
                self.results.insert(key.clone(), time);
            }
            let inner = Exec {
                path: format!("{}#{time}", ex.path),
                ..ex.clone()
            };
            self.exec_steps(steps, &inner);
            if self.s.status != Status::Playing || self.pause.is_some() {
                return;
            }
            if until.as_ref().is_some_and(|c| self.holds(c, ex)) {
                return;
            }
            if *ask && time < last {
                let k = inner.decision_key("again");
                match ex.decisions.get(&k) {
                    Some(0) => {}
                    None if self.resolving && ex.ongoing.is_none() => {
                        self.pause = Some(Paused {
                            spaces: vec![],
                            secret: false,
                            key: k,
                            player: ex.controller,
                            prompt: self.each_prompt("Do it again?".into(), ex),
                            labels: vec!["Yes".into(), "No".into()],
                        });
                        return;
                    }
                    _ => return,
                }
            }
        }
        if wanted.is_none() && until.is_some() {
            self.note(format!("A repeating ability stopped after {last} times."));
        }
    }

    // ------------------------------------------------------------ later

    /// Keep steps for a later moment, with what the ability knows now.
    pub(crate) fn do_later(&mut self, when: &LaterMoment, steps: &[Step], ex: &Exec) {
        let Some(from) = self.scheduling.clone() else {
            return;
        };
        if self.s.scheduled.len() >= MAX_SCHEDULED {
            self.note("Too many things are waiting to happen later, so this one was left out.");
            return;
        }
        let trigger = match when.event {
            LaterEvent::TurnStarts => Trigger::TurnStarts { whose: when.whose },
            LaterEvent::TurnEnds => Trigger::TurnEnds { whose: when.whose },
            LaterEvent::PhaseStarts => Trigger::PhaseStarts {
                phase: when.phase.clone().unwrap_or_default(),
                whose: when.whose,
            },
        };
        let mut targets = ex.targets.clone();
        if let Some(each) = ex.each {
            targets.insert(REF_EACH.into(), vec![each]);
        }
        let name = self.ability_name(&from);
        let entry = StackEntry {
            ability: Ability {
                name: name.clone(),
                trigger,
                condition: None,
                cost: AbilityCost::default(),
                targets: vec![],
                steps: steps.to_vec(),
                tap_after: false,
                combat: None,
                limit: None,
                works_in: None,
                link: None,
                ..from.ability
            },
            targets,
            // What was picked for the whole ability (X, an element) stays
            // picked; the later steps ask their own questions.
            decisions: ex
                .decisions
                .iter()
                .filter(|(k, _)| k.starts_with('$'))
                .map(|(k, v)| (k.clone(), *v))
                .collect(),
            results: self.results.clone(),
            secrets: BTreeMap::new(),
            responds_to: None,
            answered: false,
            after_play: None,
            ..from
        };
        let id = self.next_entry_id();
        let words = later_words(self.def, when, ex.controller);
        self.s.scheduled.push(Scheduled {
            id,
            when: when.clone(),
            entry,
        });
        self.note(format!("{name} will do more {words}."));
    }

    /// Queue the steps whose moment this event is.
    pub(crate) fn due_later(&mut self, event: &Event, found: &mut Vec<StackEntry>) {
        if self.s.scheduled.is_empty() {
            return;
        }
        let (now, who, now_phase) = match event {
            Event::TurnStarted { player, .. } => (LaterEvent::TurnStarts, *player, None),
            Event::TurnEnded { player, .. } => (LaterEvent::TurnEnds, *player, None),
            Event::PhaseStarted { player, phase } => {
                (LaterEvent::PhaseStarts, *player, Some(phase))
            }
            _ => return,
        };
        let mut due = vec![];
        let out: Vec<bool> = self.s.players.iter().map(|p| p.outcome.is_some()).collect();
        self.s.scheduled.retain_mut(|w| {
            let mine = w.entry.controller;
            if out.get(mine).copied().unwrap_or(true) {
                return false;
            }
            let fits = w.when.event == now
                && (now != LaterEvent::PhaseStarts || w.when.phase.as_ref() == now_phase)
                && self.def.is_who(
                    w.when.whose,
                    mine,
                    super::teams::turn_seen_by(self.def, who, mine),
                );
            if !fits {
                return true;
            }
            if w.when.skip > 0 {
                w.when.skip -= 1;
                return true;
            }
            due.push(w.entry.clone());
            w.when.times = w.when.times.saturating_sub(1);
            w.when.times > 0
        });
        for mut e in due {
            e.id = self.next_entry_id();
            // Cards that are no longer in the match (tokens) are forgotten.
            let here = |id: &InstanceId| self.s.instances.contains_key(id);
            e.source = e.source.filter(|i| here(i));
            e.trigger_card = e.trigger_card.filter(|i| here(i));
            for list in e.targets.values_mut() {
                list.retain(|t| match t {
                    TargetValue::Card { instance } => here(instance),
                    TargetValue::Player { .. } => true,
                });
            }
            found.push(e);
        }
    }

    // ------------------------------------------------------------ memory

    pub(crate) fn memory_of(&self, card: Option<InstanceId>, key: &str) -> Option<&Remembered> {
        self.s.instances.get(&card?)?.memory.get(key)
    }

    /// Remembered cards and players that are still in the match.
    pub(crate) fn remembered_targets(
        &self,
        card: Option<InstanceId>,
        key: &str,
    ) -> Vec<TargetValue> {
        match self.memory_of(card, key) {
            Some(Remembered::Targets { list, .. }) => list
                .iter()
                .copied()
                .filter(|t| match t {
                    TargetValue::Card { instance } => self.s.instances.contains_key(instance),
                    TargetValue::Player { player } => self
                        .s
                        .players
                        .get(*player)
                        .is_some_and(|p| p.outcome.is_none()),
                })
                .collect(),
            _ => vec![],
        }
    }

    /// Let a player pick one of the options while the ability resolves.
    /// `None` when the ability stopped to ask, or there is nothing to pick.
    pub(crate) fn pick_option(
        &mut self,
        key: String,
        chooser: Chooser,
        prompt: &str,
        labels: Vec<String>,
        ex: &Exec,
    ) -> Option<usize> {
        if labels.is_empty() {
            return None;
        }
        if chooser == Chooser::Random || labels.len() == 1 {
            return Some(rng::below(&mut self.s.rng, labels.len() as u64) as usize);
        }
        let key = ex.decision_key(&key);
        match ex.decisions.get(&key) {
            Some(i) => Some((*i).min(labels.len() - 1)),
            None => {
                let player = if chooser == Chooser::Opponent {
                    self.opponent_of(ex.controller)
                } else {
                    ex.controller
                };
                self.pause = Some(Paused {
                    spaces: vec![],
                    key,
                    player,
                    prompt: self.each_prompt(prompt.to_string(), ex),
                    labels,
                    secret: false,
                });
                None
            }
        }
    }

    pub(crate) fn remember(&mut self, key: &str, what: &RememberWhat, ex: &Exec) {
        let Some(source) = ex.source.filter(|s| self.s.instances.contains_key(s)) else {
            return;
        };
        let ask = format!("remember:{key}");
        let (value, words) = match what {
            RememberWhat::Nothing => (None, String::new()),
            RememberWhat::Targets { of } => {
                let list = self.resolve_ref(of, ex);
                let mut cards = vec![];
                let mut words = vec![];
                for t in &list {
                    match t {
                        TargetValue::Card { instance } => {
                            if let Some(i) = self.s.instances.get(instance) {
                                let id = crate::setup::back::front_of(&i.card_id)
                                    .unwrap_or(&i.card_id)
                                    .to_string();
                                if !cards.contains(&id) {
                                    cards.push(id);
                                }
                            }
                            words.push(self.public_name(*instance));
                        }
                        TargetValue::Player { player } => {
                            words.push(format!("Player {}", player + 1))
                        }
                    }
                }
                let value = (!list.is_empty()).then_some(Remembered::Targets { list, cards });
                (value, words.join(", "))
            }
            RememberWhat::Element { options, chooser } => {
                let ids: Vec<String> = if options.is_empty() {
                    self.def.elements.iter().map(|e| e.0.clone()).collect()
                } else {
                    options.clone()
                };
                let labels: Vec<String> = ids.iter().map(|e| self.def.element_name(e)).collect();
                let Some(i) = self.pick_option(ask, *chooser, "Choose an element", labels, ex)
                else {
                    return;
                };
                let id = ids[i].clone();
                let name = self.def.element_name(&id);
                (Some(Remembered::Element { id }), name)
            }
            RememberWhat::CardType { options, chooser } => {
                let mut ids: Vec<String> = if options.is_empty() {
                    self.def.card_types.keys().cloned().collect()
                } else {
                    options.clone()
                };
                if options.is_empty() {
                    ids.sort_by_key(|t| (self.def.type_name(t), t.clone()));
                }
                let labels: Vec<String> = ids.iter().map(|t| self.def.type_name(t)).collect();
                let Some(i) = self.pick_option(ask, *chooser, "Choose a card type", labels, ex)
                else {
                    return;
                };
                let id = ids[i].clone();
                let name = self.def.type_name(&id);
                (Some(Remembered::CardType { id }), name)
            }
            RememberWhat::Number { min, max, chooser } => {
                let numbers: Vec<i64> = (*min..=(*max).min(min + MAX_NUMBER_OPTIONS - 1)).collect();
                let labels = numbers.iter().map(|n| n.to_string()).collect();
                let Some(i) = self.pick_option(ask, *chooser, "Choose a number", labels, ex) else {
                    return;
                };
                let value = numbers[i];
                (Some(Remembered::Number { value }), value.to_string())
            }
            RememberWhat::Value { value } => {
                let value = self.number_of(value, ex);
                (Some(Remembered::Number { value }), value.to_string())
            }
        };
        let name = self.public_name(source);
        let Some(card) = self.s.instances.get_mut(&source) else {
            return;
        };
        match value {
            Some(v) => {
                card.memory.insert(key.to_string(), v);
                self.note(format!("{name} remembers: {words}."));
            }
            None => {
                if card.memory.remove(key).is_some() {
                    self.note(format!("{name} forgets its {}.", key.replace('_', " ")));
                }
            }
        }
    }
}

/// Most numbers a player picks from.
pub const MAX_NUMBER_OPTIONS: i64 = 51;

/// "at the start of Player 1's next turn".
pub(crate) fn later_words(def: &super::GameDef, when: &LaterMoment, controller: usize) -> String {
    let whose = match when.whose {
        Owner::Mine => format!("Player {}'s ", controller + 1),
        Owner::Opponent => "another player's ".to_string(),
        Owner::Ally => format!("a teammate of Player {}'s ", controller + 1),
        Owner::Team => format!("the team of Player {}'s ", controller + 1),
        Owner::Any => String::new(),
    };
    let nth = match when.skip {
        0 => "next".to_string(),
        1 => "second".to_string(),
        2 => "third".to_string(),
        n => format!("{}th", n + 1),
    };
    let next = if whose.is_empty() {
        format!("the {nth} ")
    } else {
        format!("{nth} ")
    };
    let times = if when.times > 1 {
        format!(", {} times", when.times)
    } else {
        String::new()
    };
    match when.event {
        LaterEvent::TurnStarts => format!("at the start of {whose}{next}turn{times}"),
        LaterEvent::TurnEnds => {
            let whose = if whose.is_empty() { "a " } else { &whose };
            match when.skip {
                0 => format!("the next time {whose}turn ends{times}"),
                _ => format!("the {nth} time {whose}turn ends{times}"),
            }
        }
        LaterEvent::PhaseStarts => format!(
            "in {whose}{next}{} phase{times}",
            def.phase_name(when.phase.as_deref().unwrap_or_default())
        ),
    }
}

/// What a card remembers, in words, for a view. `name` gives the name of a
/// card the viewer may see.
pub(crate) fn memory_words(
    def: &super::GameDef,
    m: &Remembered,
    name: impl Fn(InstanceId) -> Option<String>,
) -> String {
    match m {
        Remembered::Element { id } => def.element_name(id),
        Remembered::CardType { id } => def.type_name(id),
        Remembered::Number { value } => value.to_string(),
        Remembered::Targets { list, .. } => list
            .iter()
            .map(|t| match t {
                TargetValue::Card { instance } => {
                    name(*instance).unwrap_or_else(|| "a card".into())
                }
                TargetValue::Player { player } => format!("Player {}", player + 1),
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}
