//! "Explain this number": how a changed value on a card was reached, in
//! parts a table can show ("2 printed, +1 from Rally, -3 damage"). Reads
//! the match only; names of cards the viewer may not see are left out.

use super::def::{number, GameDef};
use super::types::*;
use super::view::{visible, Viewer};
use serde::Serialize;
use serde_json::Value;

/// The name `CardView.explain` uses for a card's whole cost (not a field).
pub const COST_KEY: &str = "$cost";

/// How one value on a card was reached.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueExplain {
    /// Field key, or `$cost` for the card's whole cost.
    pub field: String,
    /// The field's name as the creator wrote it.
    pub label: String,
    /// What the card says; null for a value the card does not print.
    pub printed: Value,
    pub now: Value,
    pub parts: Vec<ExplainPart>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainPart {
    pub kind: PartKind,
    /// How much it added (or took away), when it is a number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    /// What the value was set to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// Which cards did it, by name. Empty: not known to the viewer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<String>,
    /// The card itself did it (its own ability or keyword).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    /// How long it lasts, when it ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lasts: Option<Lasts>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PartKind {
    /// Damage it has taken.
    Damage,
    /// A lasting change to the printed value.
    Change,
    /// An effect set the value.
    Set,
    /// An effect adds to (or takes from) the value.
    Add,
    /// The X it was played with.
    X,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Lasts {
    Phase,
    Turn,
    Turns,
    /// While the card that did it stays where it is.
    WhileThere,
}

fn lasts(until: &Until, origin: &ModOrigin) -> Option<Lasts> {
    if matches!(origin, ModOrigin::Ongoing { .. }) {
        return Some(Lasts::WhileThere);
    }
    match until {
        Until::Permanent => None,
        Until::EndOfTurn { .. } => Some(Lasts::Turn),
        Until::EndOfPhase { .. } => Some(Lasts::Phase),
        Until::TurnEnds { .. } => Some(Lasts::Turns),
        Until::WhileSourceIn { .. } => Some(Lasts::WhileThere),
    }
}

struct Explainer<'a> {
    def: &'a GameDef,
    s: &'a MatchState,
    viewer: Viewer,
}

impl Explainer<'_> {
    fn name(&self, id: InstanceId) -> Option<String> {
        let i = self.s.instances.get(&id)?;
        visible(self.def, self.s, id, self.viewer).then(|| self.def.card_name(&i.card_id))
    }

    fn part(
        &self,
        inst: &CardInstance,
        kind: PartKind,
        amount: Option<i64>,
        value: Option<Value>,
        until: &Until,
        origin: &ModOrigin,
    ) -> ExplainPart {
        let source = match origin {
            ModOrigin::Effect { source } => *source,
            ModOrigin::Ongoing { source, .. } => Some(*source),
        };
        let own = source == Some(inst.id);
        ExplainPart {
            kind,
            amount,
            value,
            from: source
                .filter(|_| !own)
                .and_then(|id| self.name(id))
                .into_iter()
                .collect(),
            own,
            lasts: lasts(until, origin),
        }
    }

    /// Cards that damaged this one since it came to its zone (the log is
    /// read back to the card's last move), each named once.
    fn damaged_by(&self, inst: &CardInstance) -> Option<Vec<String>> {
        let mut hit = false;
        let mut names: Vec<String> = vec![];
        for e in self.s.log.iter().rev() {
            match &e.event {
                Event::CardMoved { instance, .. } if *instance == Some(inst.id) => break,
                Event::Damaged {
                    instance, source, ..
                } if *instance == Some(inst.id) => {
                    hit = true;
                    if let Some(n) = source.and_then(|id| self.name(id)) {
                        if !names.contains(&n) {
                            names.push(n);
                        }
                    }
                }
                _ => {}
            }
        }
        names.reverse();
        hit.then_some(names)
    }

    fn field(&self, inst: &CardInstance, field: &str) -> Option<ValueExplain> {
        let card = self.def.cards.get(&inst.card_id)?;
        let label = self
            .def
            .card_types
            .get(&card.card_type_id)
            .and_then(|(_, t)| t.fields.iter().find(|f| f.id == field))
            .map(|f| f.label.clone())
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| field.to_string());
        let printed = card.values.get(field).cloned().unwrap_or(Value::Null);
        let now = super::values::value(self.def, inst, field)?;
        let base = super::values::base_value(self.def, inst, field).unwrap_or(Value::Null);
        let mut parts = vec![];
        // The last "set" wins over the base value, so only it counts.
        let set = inst.modifiers.iter().rev().find_map(|m| match &m.kind {
            ModKind::SetValue { field: f, value } if f == field => Some((m, *value)),
            _ => None,
        });
        if let Some((m, v)) = set {
            parts.push(self.part(
                inst,
                PartKind::Set,
                None,
                Some(Value::from(v)),
                &m.until,
                &m.origin,
            ));
        } else if base != printed {
            let overridden = inst.overrides.contains_key(field);
            let change = match (number(&base), number(&printed)) {
                (Some(b), Some(p)) if overridden => Some(b.saturating_sub(p)),
                _ => None,
            };
            // Damage lowers the fields the game's state checks watch.
            let damaged = change.is_some_and(|c| c < 0)
                && self.def.rules.state_checks.iter().any(|c| c.field == field);
            let by = damaged.then(|| self.damaged_by(inst)).flatten();
            parts.push(ExplainPart {
                kind: match (&by, overridden) {
                    (Some(_), _) => PartKind::Damage,
                    (None, true) => PartKind::Change,
                    (None, false) => PartKind::X,
                },
                amount: change,
                value: change.is_none().then(|| base.clone()),
                from: by.unwrap_or_default(),
                own: false,
                lasts: None,
            });
        }
        for m in &inst.modifiers {
            if let ModKind::AddValue { field: f, amount } = &m.kind {
                if f == field && *amount != 0 {
                    parts.push(self.part(
                        inst,
                        PartKind::Add,
                        Some(*amount),
                        None,
                        &m.until,
                        &m.origin,
                    ));
                }
            }
        }
        Some(ValueExplain {
            field: field.to_string(),
            label,
            printed,
            now,
            parts,
        })
    }

    /// The card's whole cost, when effects changed it.
    fn cost(&self, inst: &CardInstance) -> Option<ValueExplain> {
        let changes = super::values::player_changes(self.def, self.s, inst);
        let on_card = inst
            .modifiers
            .iter()
            .any(|m| matches!(m.kind, ModKind::Cost { .. }));
        if changes.is_empty() && !on_card {
            return None;
        }
        let mut plain = inst.clone();
        plain.modifiers.clear();
        let printed = super::values::total_cost(self.def, &plain, &[]);
        let now = super::values::total_cost(self.def, inst, &changes);
        if printed == now {
            return None;
        }
        let mut parts: Vec<ExplainPart> = inst
            .modifiers
            .iter()
            .filter_map(|m| match &m.kind {
                ModKind::Cost { amount, .. } => Some(self.part(
                    inst,
                    PartKind::Add,
                    Some(*amount),
                    None,
                    &m.until,
                    &m.origin,
                )),
                _ => None,
            })
            .collect();
        let ty = self
            .def
            .cards
            .get(&inst.card_id)
            .map(|c| c.card_type_id.as_str());
        parts.extend(
            self.s.players[inst.controller]
                .cost_changes
                .iter()
                .filter(|c| c.card_type.as_deref().is_none_or(|t| Some(t) == ty))
                .map(|c| {
                    self.part(
                        inst,
                        PartKind::Add,
                        Some(c.amount),
                        None,
                        &c.until,
                        &c.origin,
                    )
                }),
        );
        Some(ValueExplain {
            field: COST_KEY.into(),
            label: "Cost".into(),
            printed: Value::from(printed),
            now: Value::from(now),
            parts,
        })
    }
}

/// Every changed number on a card the viewer may see, explained. `changed`
/// lists the fields that differ from the printed card.
pub(crate) fn explain(
    def: &GameDef,
    s: &MatchState,
    inst: &CardInstance,
    changed: &[String],
    viewer: Viewer,
) -> Vec<ValueExplain> {
    let x = Explainer { def, s, viewer };
    changed
        .iter()
        .filter_map(|f| x.field(inst, f))
        .chain(x.cost(inst))
        .collect()
}
