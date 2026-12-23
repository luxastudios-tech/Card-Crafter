//! Abilities that set themselves or each other off without an end.
//!
//! Only what surely happens counts: a "you may", a coin, a choice, a limit
//! ("once per turn") or a condition that may change can end a chain. So can
//! anything that runs out: a resource at its largest or smallest value, a
//! card that is destroyed, a match somebody wins.

use super::conditions::Verdict;
use super::*;
use std::collections::VecDeque;

/// Something an ability makes happen that others may wait for.
struct Outcome {
    what: What,
    /// The sides of cards it can happen to.
    faces: Vec<usize>,
    /// It happens to the ability's own card.
    this: bool,
}

enum What {
    Counter { name: String },
    Value { field: String },
    DamagedCard,
    DamagedPlayer,
    Resource { id: String },
    Token { zone: Option<String> },
    State { id: String },
    Moved,
}

/// The number a step writes down; one worked out in a match counts as 1.
fn amount(params: &Map<String, Value>, key: &str) -> i64 {
    literal(params.get(key)).unwrap_or(1)
}

impl World<'_> {
    pub(super) fn loops(&self) -> Vec<Finding> {
        let mut out = vec![];
        let mut starts: Vec<(usize, Vec<Outcome>)> = vec![];
        for (i, u) in self.units.iter().enumerate() {
            if !self.may_repeat(u) {
                continue;
            }
            if let Some(message) = self.endless_turn(u) {
                out.push(u.finding(FindingKind::Loop, message));
            }
            let mut outcomes = vec![];
            self.outcomes(u, &u.ability.steps, &mut outcomes);
            if !outcomes.is_empty() {
                starts.push((i, outcomes));
            }
        }
        // Who sets off whom, among the abilities that can be part of a loop.
        let next: Vec<Vec<usize>> = starts
            .iter()
            .map(|(a, outcomes)| {
                let hits = |b: usize| outcomes.iter().any(|o| self.sets_off(*a, o, b));
                (0..starts.len()).filter(|n| hits(starts[*n].0)).collect()
            })
            .collect();
        for (n, (i, _)) in starts.iter().enumerate() {
            let Some(others) = way_back(&next, n) else {
                continue;
            };
            let u = &self.units[*i];
            let stop = format!(
                "A match stops it after {} abilities.",
                super::super::MAX_RESOLUTIONS
            );
            let message = if others.is_empty() {
                format!("This can go on forever: what it does can set it off again. {stop}")
            } else {
                let names: Vec<String> = others
                    .iter()
                    .map(|o| {
                        let x = &self.units[starts[*o].0];
                        match x.ability.name.as_str() {
                            "" => format!("an ability of {}", x.place.name),
                            name => format!("“{name}” of {}", x.place.name),
                        }
                    })
                    .collect();
                let names = names.join(", then ");
                format!("This can go on forever: it can set off {names}, which can set this off again. {stop}")
            };
            out.push(u.finding(FindingKind::Loop, message));
        }
        out
    }

    /// Triggers by itself, any number of times, with nothing that could stop it.
    fn may_repeat(&self, u: &Unit) -> bool {
        let a = &u.ability;
        a.limit.is_none()
            && !matches!(
                a.trigger,
                Trigger::Activated { .. } | Trigger::Ongoing { .. }
            )
            && a.condition.as_ref().is_none_or(|c| self.lasting(c, u))
    }

    /// The condition stays true while abilities resolve one after another.
    fn lasting(&self, c: &Condition, u: &Unit) -> bool {
        match c {
            Condition::All { conditions } => conditions.iter().all(|c| self.lasting(c, u)),
            Condition::TurnOf { .. }
            | Condition::PhaseIs { .. }
            | Condition::HasElement { .. }
            | Condition::HasTag { .. } => true,
            c => matches!(self.condition(c, u, None), Verdict::Always),
        }
    }

    /// The steps that surely run.
    fn sure_steps<'s>(&self, u: &Unit, steps: &'s [Step], f: &mut impl FnMut(&'s Step)) {
        for s in steps {
            match s {
                Step::ForEach { steps, .. } => self.sure_steps(u, steps, f),
                Step::Repeat {
                    steps,
                    times,
                    until: None,
                    ask: false,
                    ..
                } if times
                    .as_ref()
                    .is_none_or(|t| literal(Some(t)).is_none_or(|n| n > 0)) =>
                {
                    self.sure_steps(u, steps, f)
                }
                Step::If {
                    condition, then, ..
                } if self.lasting(condition, u) => self.sure_steps(u, then, f),
                s => f(s),
            }
        }
    }

    /// An extra turn on every turn, or a phase that starts itself again.
    fn endless_turn(&self, u: &Unit) -> Option<String> {
        let a = &u.ability;
        let (phase, whose) = match &a.trigger {
            Trigger::TurnStarts { whose } | Trigger::TurnEnds { whose } => (None, whose),
            Trigger::PhaseStarts { phase, whose } => (Some(phase), whose),
            _ => return None,
        };
        if !matches!(whose, Owner::Mine | Owner::Any | Owner::Team) {
            return None;
        }
        let mut found = None;
        self.sure_steps(u, &a.steps, &mut |s| {
            let Step::Effect {
                effect,
                params,
                target,
            } = s
            else {
                return;
            };
            match effect.as_str() {
                "cardforge.extra-turn"
                    if target.as_deref().is_none_or(|t| t == REF_CONTROLLER) =>
                {
                    found = Some("This can go on forever: it gives an extra turn on every one of those turns, so the other players never get another.".to_string());
                }
                "cardforge.extra-phase"
                    if phase.is_some_and(|p| text_param(params, "phase") == Some(p)) =>
                {
                    found = Some("This can go on forever: it adds the same phase again each time that phase starts, so the turn never ends.".to_string());
                }
                _ => {}
            }
        });
        found
    }

    /// The faces a step's target can be; none when it may stay empty.
    fn reached(&self, u: &Unit, target: Option<&str>) -> Option<(Vec<usize>, bool)> {
        let all = || (0..self.faces.len()).collect::<Vec<_>>();
        match target.unwrap_or(REF_THIS) {
            REF_THIS if u.global() => None,
            REF_THIS if u.place.kind == PlaceKind::Keyword => {
                let any = self.custom || self.granted.contains(&u.place.id);
                Some((if any { all() } else { u.hosts.clone() }, true))
            }
            REF_THIS => Some((u.hosts.clone(), true)),
            REF_TRIGGER => {
                let s = u.ability.trigger.source()?;
                if s.who == SourceWho::This {
                    return None;
                }
                let want = Want::of_source(s);
                let fits = all().into_iter();
                let fits = fits.filter(|f| self.lacks(&self.faces[*f], &want).is_none());
                Some((fits.collect(), false))
            }
            key => {
                let t = u.ability.targets.iter().find(|t| t.key == key)?;
                // The player may pick nobody.
                if t.kind != TargetKind::Card || (t.count.min == 0 && t.chooser != Chooser::All) {
                    return None;
                }
                let want = Want::of_filter(&t.filter);
                let fits = all().into_iter();
                let fits = fits.filter(|f| self.lacks(&self.faces[*f], &want).is_none());
                Some((fits.collect(), false))
            }
        }
    }

    fn is_player_target(&self, u: &Unit, target: Option<&str>) -> bool {
        match target {
            Some(REF_CONTROLLER | REF_OPPONENT | REF_TRIGGER_PLAYER | REF_ALLIES | REF_TEAM) => {
                true
            }
            Some(key) => u.ability.targets.iter().any(|t| {
                t.key == key
                    && t.kind == TargetKind::Player
                    && (t.count.min > 0 || t.chooser == Chooser::All)
            }),
            None => false,
        }
    }

    /// Damage or a loss on this field destroys the card in the end.
    fn runs_out(&self, field: Option<&str>) -> bool {
        let checks = &self.def.rules.state_checks;
        checks.iter().any(|c| field.is_none_or(|f| c.field == f))
    }

    /// Somebody wins or loses over this resource in the end.
    fn decides(&self, resource: &str, up: bool) -> bool {
        self.def.rules.win_conditions.iter().any(|w| match w {
            WinCondition::ResourceAtOrBelow { resource_id, .. } => !up && resource_id == resource,
            WinCondition::ResourceAtOrAbove { resource_id, .. } => up && resource_id == resource,
            WinCondition::Condition { .. } => true,
            _ => false,
        })
    }

    fn outcomes(&self, u: &Unit, steps: &[Step], out: &mut Vec<Outcome>) {
        let mut each: Vec<(&Step, Option<&str>)> = vec![];
        // "Each" inside a "for each" is one of that step's targets.
        fn walk<'s>(
            steps: &'s [Step],
            of: Option<&'s str>,
            out: &mut Vec<(&'s Step, Option<&'s str>)>,
        ) {
            for s in steps {
                if let Step::ForEach { target, steps } = s {
                    walk(steps, Some(target), out);
                } else {
                    out.push((s, of));
                }
            }
        }
        walk(steps, None, &mut each);
        for (s, of) in each {
            let mut sure = vec![];
            self.sure_steps(u, std::slice::from_ref(s), &mut |s| sure.push(s));
            for s in sure {
                self.outcome(u, s, of, out);
            }
        }
    }

    fn outcome(&self, u: &Unit, s: &Step, each: Option<&str>, out: &mut Vec<Outcome>) {
        let named = |t: Option<&'_ String>| -> Option<String> {
            match t.map(String::as_str) {
                Some(REF_EACH) => each.map(String::from),
                t => t.map(String::from),
            }
        };
        let nobody = |what| Outcome {
            what,
            faces: vec![],
            this: false,
        };
        match s {
            Step::SetState { state, change } => {
                let Some(d) = super::super::states::find(&self.def, state) else {
                    return;
                };
                let goes_on = match change {
                    StateChange::Next => d.values.len() > 1,
                    StateChange::Add { amount } => match literal(Some(amount)).unwrap_or(1) {
                        0 => false,
                        n if n > 0 => d.max.is_none(),
                        _ => d.min.is_none(),
                    },
                    _ => false,
                };
                if goes_on {
                    out.push(nobody(What::State { id: state.clone() }));
                }
            }
            Step::MoveOnBoard {
                target,
                optional: false,
                ..
            } => {
                let target = named(Some(target));
                if let Some((faces, this)) = self.reached(u, target.as_deref()) {
                    out.push(Outcome {
                        what: What::Moved,
                        faces,
                        this,
                    });
                }
            }
            Step::Effect {
                effect,
                params,
                target,
            } => {
                let target = named(target.as_ref());
                let target = target.as_deref();
                let mut cards = |what| {
                    if let Some((faces, this)) = self.reached(u, target) {
                        out.push(Outcome { what, faces, this });
                    }
                };
                match effect.as_str() {
                    "cardforge.counter" if amount(params, "amount") > 0 => {
                        if let Some(n) = text_param(params, "name") {
                            cards(What::Counter {
                                name: n.to_lowercase(),
                            });
                        }
                    }
                    "cardforge.modify-value" => {
                        let Some(field) = text_param(params, "field") else {
                            return;
                        };
                        let n = amount(params, "amount");
                        if n > 0 || (n < 0 && !self.runs_out(Some(field))) {
                            cards(What::Value {
                                field: field.into(),
                            });
                        }
                    }
                    "cardforge.damage" if amount(params, "amount") > 0 => {
                        if self.is_player_target(u, target) {
                            let ends = text_param(params, "resource")
                                .is_none_or(|r| self.decides(r, false));
                            if !ends {
                                let hosts = self.reached(u, None).unwrap_or_default().0;
                                out.push(Outcome {
                                    what: What::DamagedPlayer,
                                    faces: hosts,
                                    this: true,
                                });
                            }
                        } else if !self.runs_out(text_param(params, "field")) {
                            cards(What::DamagedCard);
                        }
                    }
                    "cardforge.heal" if amount(params, "amount") > 0 => {
                        if self.is_player_target(u, target) {
                            let r = text_param(params, "resource");
                            out.extend(r.and_then(|r| self.gain(r)).map(nobody));
                        }
                    }
                    "cardforge.modify-resource" => {
                        let adds = !matches!(text_param(params, "mode"), Some("subtract" | "set"));
                        if adds && amount(params, "amount") > 0 {
                            let r = text_param(params, "resource");
                            out.extend(r.and_then(|r| self.gain(r)).map(nobody));
                        }
                    }
                    "cardforge.create-token" => {
                        let Some(card) = text_param(params, "card") else {
                            return;
                        };
                        let zone = text_param(params, "zone").map(String::from).or_else(|| {
                            let zones = self.def.rules.zones.iter();
                            let mut play = zones.filter(|z| z.role == ZoneRole::Play);
                            play.next().map(|z| z.id.clone())
                        });
                        let full = zone.as_ref().and_then(|z| self.def.zone(z)?.max_cards);
                        if full.is_none() {
                            let faces = (0..self.faces.len())
                                .filter(|f| self.faces[*f].id == card)
                                .collect();
                            out.push(Outcome {
                                what: What::Token { zone },
                                faces,
                                this: false,
                            });
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// A resource going up, unless it has a largest value or wins the match.
    fn gain(&self, id: &str) -> Option<What> {
        let r = self.def.resource(id)?;
        let ends = r.data.max_value.is_some() || self.decides(id, true);
        (!ends).then(|| What::Resource { id: id.into() })
    }

    /// Whether what one ability does can set another off.
    fn sets_off(&self, a: usize, o: &Outcome, b: usize) -> bool {
        let u = &self.units[b];
        let t = &u.ability.trigger;
        let fits = match (&o.what, t) {
            (What::Counter { name }, Trigger::CounterChanged { name: n, added, .. }) => {
                *added != Some(false) && (n.is_empty() || n.trim().to_lowercase() == *name)
            }
            (What::Value { field }, Trigger::ValueChanged { field: f, .. }) => f == field,
            (What::DamagedCard, Trigger::Damaged { .. }) => true,
            (What::DamagedPlayer, Trigger::DealsDamage { to, .. }) => *to != DamageTo::Cards,
            (What::Resource { id }, Trigger::ResourceChanged { resource_id, .. }) => {
                return id == resource_id;
            }
            (What::Token { zone }, Trigger::EntersZone { zone: z, .. }) => z.is_none() || z == zone,
            (What::Token { .. }, Trigger::Played { source }) => source.who == SourceWho::This,
            (
                What::State { id },
                Trigger::StateChanged {
                    state,
                    value: None,
                    reaches: None,
                },
            ) => return id == state,
            (What::Moved, Trigger::MovedOnBoard { .. }) => true,
            _ => false,
        };
        let Some(s) = t.source().filter(|_| fits) else {
            return false;
        };
        // A card that only touches itself sets off its own abilities and the
        // ones watching it from elsewhere.
        if s.who == SourceWho::This && !u.global() && o.this && a != b {
            return u.hosts.iter().any(|h| self.units[a].hosts.contains(h));
        }
        let want = Want::of_source(s);
        o.faces.iter().any(|f| {
            self.lacks(&self.faces[*f], &want).is_none()
                && (s.who != SourceWho::This
                    || u.global()
                    || u.hosts.contains(f)
                    || (u.place.kind == PlaceKind::Keyword
                        && self.has_keyword(&self.faces[*f], &u.place.id)))
        })
    }
}

/// The shortest way from `n` back to itself: the ones in between.
fn way_back(next: &[Vec<usize>], n: usize) -> Option<Vec<usize>> {
    let mut from: Vec<Option<usize>> = vec![None; next.len()];
    let mut queue = VecDeque::from([n]);
    while let Some(x) = queue.pop_front() {
        for &y in &next[x] {
            if y == n {
                let mut way = vec![];
                let mut at = x;
                while at != n {
                    way.push(at);
                    at = from[at]?;
                }
                way.reverse();
                return Some(way);
            }
            if from[y].is_none() {
                from[y] = Some(x);
                queue.push_back(y);
            }
        }
    }
    None
}
