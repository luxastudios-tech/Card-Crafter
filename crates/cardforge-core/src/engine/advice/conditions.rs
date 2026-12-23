//! What can be known about a condition before a match.

use super::*;

/// The answer to a condition, as far as the game's cards and rules decide it.
pub(super) enum Verdict {
    Always,
    /// With the reason, to follow "because".
    Never(String),
    Open,
}

fn when(never: Option<String>) -> Verdict {
    never.map_or(Verdict::Open, Verdict::Never)
}

/// Two conditions that can't both be true.
fn clash(a: &Condition, b: &Condition) -> bool {
    use Condition::*;
    match (a, b) {
        (PhaseIs { phase: a }, PhaseIs { phase: b }) => a != b,
        (TurnOf { owner: a }, TurnOf { owner: b }) => {
            matches!(
                (a, b),
                (Owner::Mine, Owner::Opponent) | (Owner::Opponent, Owner::Mine)
            )
        }
        (
            InZone {
                subject: a,
                zone: x,
            },
            InZone {
                subject: b,
                zone: y,
            },
        ) => a == b && x != y,
        (
            MatchState {
                state: a,
                value: Some(x),
                ..
            },
            MatchState {
                state: b,
                value: Some(y),
                ..
            },
        ) => a == b && x != y,
        (a, Not { condition }) => **condition == *a,
        (Not { condition }, b) => **condition == *b,
        _ => false,
    }
}

impl World<'_> {
    /// `candidate` is the card a filter is looking at.
    pub(super) fn condition(&self, c: &Condition, u: &Unit, candidate: Option<&Face>) -> Verdict {
        match c {
            Condition::All { conditions } => {
                let mut always = true;
                for c in conditions {
                    match self.condition(c, u, candidate) {
                        Verdict::Never(why) => return Verdict::Never(why),
                        Verdict::Open => always = false,
                        Verdict::Always => {}
                    }
                }
                for (i, a) in conditions.iter().enumerate() {
                    if conditions[i + 1..].iter().any(|b| clash(a, b)) {
                        return Verdict::Never("two parts of it can't both be true".into());
                    }
                }
                if always {
                    Verdict::Always
                } else {
                    Verdict::Open
                }
            }
            Condition::Any { conditions } => {
                let mut why = None;
                let mut open = conditions.is_empty();
                for c in conditions {
                    match self.condition(c, u, candidate) {
                        Verdict::Always => return Verdict::Always,
                        Verdict::Open => open = true,
                        Verdict::Never(w) => why = why.or(Some(w)),
                    }
                }
                when(why.filter(|_| !open))
            }
            Condition::Not { condition } => match self.condition(condition, u, candidate) {
                Verdict::Always => Verdict::Never("what it rules out is always the case".into()),
                Verdict::Never(_) => Verdict::Always,
                Verdict::Open => Verdict::Open,
            },
            Condition::ResourceCost {
                resource_id,
                amount: Some(n),
            }
            | Condition::ResourceAtLeast {
                resource_id,
                amount: n,
            } => {
                let Some(r) = self.def.resource(resource_id) else {
                    return Verdict::Open;
                };
                let max = r.data.max_value.filter(|m| n > m);
                when(max.map(|m| format!("a player never has more than {m} {}", r.name)))
            }
            Condition::CardCount {
                owner,
                card_type_id,
                element_id,
                keyword_id,
                comparison,
                count,
                ..
            } => {
                let want = Want {
                    card_type: card_type_id.as_ref(),
                    element: element_id.as_ref(),
                    keyword: keyword_id.as_ref(),
                    ..Want::default()
                };
                let none = self.nobody(*owner).or_else(|| self.no_card(&want));
                none_of_them(none, *comparison, *count)
            }
            Condition::Matching {
                filter,
                comparison,
                count,
            } => none_of_them(self.no_match(u, filter), *comparison, *count),
            Condition::HasKeyword {
                subject,
                keyword_id,
            } => self.is(u, subject, candidate, |f| {
                let want = Want {
                    keyword: Some(keyword_id),
                    ..Want::default()
                };
                self.lacks(f, &want)
            }),
            Condition::HasElement {
                subject,
                element_id,
            } => self.is(u, subject, candidate, |f| {
                let want = Want {
                    element: Some(element_id),
                    ..Want::default()
                };
                self.lacks(f, &want)
            }),
            Condition::HasTag { subject, tag } => self.is(u, subject, candidate, |f| {
                let want = Want {
                    tag: Some(tag),
                    ..Want::default()
                };
                self.lacks(f, &want)
            }),
            Condition::Counters {
                name,
                comparison: Comparison::AtLeast | Comparison::Exactly,
                count,
                ..
            } if *count > 0
                && !self.custom
                && !self.any_counter
                && !self.counters.contains(&name.trim().to_lowercase()) =>
            {
                Verdict::Never(format!(
                    "no ability in this game puts “{name}” counters on a card"
                ))
            }
            Condition::PhaseIs { phase } => match &u.ability.trigger {
                Trigger::PhaseStarts { phase: p, .. } if p == phase => Verdict::Always,
                Trigger::PhaseStarts { phase: p, .. } => Verdict::Never(format!(
                    "it triggers when {} starts",
                    self.def.phase_name(p)
                )),
                _ => Verdict::Open,
            },
            Condition::TurnOf { owner } if !u.global() => match &u.ability.trigger {
                Trigger::TurnStarts { whose }
                | Trigger::TurnEnds { whose }
                | Trigger::PhaseStarts { whose, .. } => match (whose, owner) {
                    (Owner::Mine, Owner::Mine) | (Owner::Opponent, Owner::Opponent) => {
                        Verdict::Always
                    }
                    (Owner::Mine, Owner::Opponent) => {
                        Verdict::Never("it triggers on your own turn".into())
                    }
                    (Owner::Opponent, Owner::Mine) => {
                        Verdict::Never("it triggers on an opponent's turn".into())
                    }
                    _ => Verdict::Open,
                },
                _ => when(self.nobody(*owner)),
            },
            Condition::MatchState {
                state,
                value: Some(v),
                ..
            } => {
                let Some(d) = super::super::states::find(&self.def, state) else {
                    return Verdict::Open;
                };
                let starts = d.position(v) == Some(d.start);
                when((!starts && !self.state_reaches(d, v)).then(|| self.never_becomes(d, v)))
            }
            _ => Verdict::Open,
        }
    }

    /// A question about one card, answered by what that card always lacks.
    /// What it has may be taken away, so the answer is never "always".
    fn is(
        &self,
        u: &Unit,
        subject: &str,
        candidate: Option<&Face>,
        lacks: impl Fn(&Face) -> Option<String>,
    ) -> Verdict {
        when(match (subject, candidate) {
            (REF_CANDIDATE, Some(f)) => lacks(f).map(|w| format!("no card that fits {w}")),
            (REF_THIS, _) => self.every_host(u, |f| lacks(f).map(|w| format!("this card {w}"))),
            _ => None,
        })
    }
}

/// How many cards there are, when there can't be any.
fn none_of_them(none: Option<String>, comparison: Comparison, count: u32) -> Verdict {
    let Some(why) = none else {
        return Verdict::Open;
    };
    match (comparison, count) {
        (Comparison::AtLeast | Comparison::Exactly, 1..) => Verdict::Never(why),
        _ => Verdict::Always,
    }
}
