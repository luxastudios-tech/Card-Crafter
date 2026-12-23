//! Where a project uses custom (Lua) effects, and what is wrong with those
//! uses against the effects installed now: missing, broken or incompatible
//! effects, the wrong kind of effect, parameters that no longer fit the
//! effect's manifest, and effects whose version changed since the project
//! recorded them.

use crate::effects::catalog;
use crate::extensions::manifest::{check_value, EffectKind};
use crate::extensions::{EffectStatus, Registry};
use crate::project::manifest::ExtensionDependency;
use crate::setup::model::*;
use crate::setup::refs::State;
use serde::Serialize;
use serde_json::{Map, Value};

/// One place that uses a custom effect.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomUse {
    pub effect_id: String,
    /// Where, in words: `card "Zap"`, `keyword "Cheaper"`, ...
    pub place: String,
    /// The kind of effect this place needs.
    pub kind: EffectKind,
    pub params: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectWarning {
    pub effect_id: String,
    pub place: String,
    pub message: String,
}

fn is_custom(id: &str) -> bool {
    catalog::builtin(id).is_none()
}

fn condition_uses(c: &Condition, place: &str, out: &mut Vec<CustomUse>) {
    match c {
        Condition::All { conditions } | Condition::Any { conditions } => conditions
            .iter()
            .for_each(|c| condition_uses(c, place, out)),
        Condition::Not { condition } => condition_uses(condition, place, out),
        Condition::Custom {
            effect_id: Some(id),
            params,
            ..
        } => out.push(CustomUse {
            effect_id: id.clone(),
            place: place.into(),
            kind: EffectKind::Condition,
            params: params.clone(),
        }),
        _ => {}
    }
}

fn step_uses(steps: &[Step], place: &str, out: &mut Vec<CustomUse>) {
    for s in steps {
        match s {
            Step::Effect { effect, params, .. } if is_custom(effect) => out.push(CustomUse {
                effect_id: effect.clone(),
                place: place.into(),
                kind: EffectKind::Action,
                params: params.clone(),
            }),
            _ => {
                if let Step::If { condition, .. }
                | Step::Repeat {
                    until: Some(condition),
                    ..
                } = s
                {
                    condition_uses(condition, place, out);
                }
                for l in s.inner() {
                    step_uses(l, place, out);
                }
            }
        }
    }
}

fn ability_uses(list: &[Ability], place: &str, out: &mut Vec<CustomUse>) {
    for a in list {
        if let Some(c) = &a.condition {
            condition_uses(c, place, out);
        }
        step_uses(&a.steps, place, out);
    }
}

fn payment_uses(p: &ElementPayment, place: &str, out: &mut Vec<CustomUse>) {
    if let ElementPayment::Custom {
        effect_id: Some(id),
        params,
        ..
    } = p
    {
        out.push(CustomUse {
            effect_id: id.clone(),
            place: place.into(),
            kind: EffectKind::Payment,
            params: params.clone(),
        });
    }
}

/// Every use of a custom effect in a project, in a stable order.
pub fn custom_uses(state: &State) -> Vec<CustomUse> {
    let mut out = vec![];
    payment_uses(&state.rules.element_payment, "the game rules", &mut out);
    for a in &state.rules.shared_abilities {
        ability_uses(
            std::slice::from_ref(a),
            &format!("shared ability \"{}\"", a.name),
            &mut out,
        );
    }
    for d in &state.rules.states {
        for (place, list) in d.ability_lists() {
            ability_uses(list, &place, &mut out);
        }
    }
    for (item, d) in &state.ai_opponents {
        for (place, list) in d.boss.iter().flat_map(|b| b.ability_lists()) {
            let place = format!("computer opponent \"{}\", {place}", item.name);
            ability_uses(list, &place, &mut out);
        }
    }
    for (item, t) in &state.card_types {
        if let Some(p) = &t.element_payment {
            payment_uses(p, &format!("card type \"{}\"", item.name), &mut out);
        }
        ability_uses(
            &t.abilities,
            &format!("card type \"{}\"", item.name),
            &mut out,
        );
    }
    for (item, r) in &state.requirements {
        condition_uses(
            &r.condition,
            &format!("summoning requirement \"{}\"", item.name),
            &mut out,
        );
    }
    for (item, k) in &state.keywords {
        if let Some(b) = &k.behavior {
            ability_uses(b, &format!("keyword \"{}\"", item.name), &mut out);
        }
    }
    for card in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
        let Some((_, t)) = state
            .card_types
            .iter()
            .find(|(i, _)| i.id == card.card_type_id)
        else {
            continue;
        };
        for f in t.fields.iter().filter(|f| f.kind == FieldKind::Abilities) {
            if let Some(list) = card
                .values
                .get(&f.id)
                .and_then(|v| serde_json::from_value::<Vec<Ability>>(v.clone()).ok())
            {
                ability_uses(&list, &format!("card \"{}\"", card.name), &mut out);
            }
        }
    }
    out
}

/// Ids of the custom effects a project uses, sorted, without repeats.
pub fn used_ids(state: &State) -> Vec<String> {
    let mut ids: Vec<String> = custom_uses(state)
        .into_iter()
        .map(|u| u.effect_id)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

fn is_reference(v: &Value) -> bool {
    v.as_object()
        .is_some_and(|o| o.contains_key("$param") || o.contains_key("$field"))
}

fn major(v: &str) -> Option<u64> {
    semver::Version::parse(v).ok().map(|v| {
        if v.major == 0 {
            1_000_000 + v.minor
        } else {
            v.major
        }
    })
}

/// Check every use against the installed effects. `recorded` is what the
/// project noted when each effect was first used (its version).
pub fn check(
    state: &State,
    registry: &Registry,
    recorded: &[ExtensionDependency],
) -> Vec<EffectWarning> {
    let mut out = vec![];
    let mut warn = |u: &CustomUse, message: String| {
        let w = EffectWarning {
            effect_id: u.effect_id.clone(),
            place: u.place.clone(),
            message,
        };
        if !out.contains(&w) {
            out.push(w);
        }
    };
    for u in custom_uses(state) {
        let Some(e) = registry.resolve(&u.effect_id) else {
            let found: Vec<_> = registry
                .effects
                .iter()
                .filter(|e| e.id.as_deref() == Some(u.effect_id.as_str()))
                .collect();
            let msg = if let Some(x) = found
                .iter()
                .find(|e| e.status == EffectStatus::Incompatible)
            {
                format!("\"{}\" is installed but needs a different scripting API ({}); it is skipped in matches", u.effect_id, x.errors.join("; "))
            } else if let Some(x) = found.first() {
                format!(
                    "\"{}\" is installed but broken ({}); it is skipped in matches",
                    u.effect_id,
                    x.errors.join("; ")
                )
            } else {
                format!("\"{}\" is not installed; it is skipped in matches. Install it in the custom effects folder or copy it into the project", u.effect_id)
            };
            warn(&u, msg);
            continue;
        };
        let Some(m) = &e.manifest else { continue };
        if m.kind != u.kind {
            warn(
                &u,
                format!(
                    "\"{}\" is a {} effect, but this place needs a {} effect",
                    m.name,
                    m.kind.word(),
                    u.kind.word()
                ),
            );
        }
        for (k, v) in &u.params {
            match m.parameters.iter().find(|p| p.key == *k) {
                None => warn(
                    &u,
                    format!(
                        "\"{}\" has no parameter \"{k}\" any more; the value is ignored",
                        m.name
                    ),
                ),
                Some(p) if !is_reference(v) => {
                    if let Err(e) = check_value(p, v) {
                        warn(&u, format!("\"{}\": parameter \"{k}\" {e}", m.name));
                    }
                }
                Some(_) => {}
            }
        }
        for p in m
            .parameters
            .iter()
            .filter(|p| p.required && p.default.is_none())
        {
            if !u.params.contains_key(&p.key) {
                warn(
                    &u,
                    format!("\"{}\": parameter \"{}\" is required", m.name, p.key),
                );
            }
        }
        if let Some(r) = recorded.iter().find(|r| r.id == u.effect_id) {
            if r.version != m.version && major(&r.version) != major(&m.version) {
                warn(&u, format!("\"{}\" changed from version {} to {}; check its settings, then accept the new version", m.name, r.version, m.version));
            }
        }
    }
    out
}
