//! Validation of abilities and conditions, and the setup items they refer to.
//!
//! Validation checks structure only (types, keys, limits, that every effect
//! exists and gets the parameters it needs). Whether the ids point at items
//! that exist is checked by `setup::refs`, using [`ability_refs`].

use super::catalog::{builtin, ParamKind, Targets};
use crate::extensions::manifest::valid_effect_id;
use crate::setup::model::*;
use crate::setup::refs::Target;
use crate::setup::validate::is_slug;
use serde_json::Value;
use std::collections::HashSet;

const MAX_ABILITIES: usize = 20;
const MAX_STEPS: usize = 50;
const MAX_STEP_DEPTH: usize = 6;
const MAX_TARGET_SPECS: usize = 6;
const MAX_TARGET_COUNT: u32 = 20;
const MAX_CONDITION_DEPTH: usize = 8;
const MAX_CONDITION_NODES: usize = 64;
const MAX_TEXT: usize = 200;
const MAX_LONG_TEXT: usize = 5000;

/// Where an ability lives: on a card, or as a keyword's behavior (which can
/// use the keyword's parameters).
#[derive(Debug, Clone, Copy)]
pub enum AbilityHome<'a> {
    Card,
    Keyword(&'a [KeywordParam]),
}

fn is_uuid(s: &str) -> bool {
    uuid::Uuid::parse_str(s).is_ok()
}

fn need_uuid(s: &str, what: &str) -> Result<(), String> {
    if is_uuid(s) {
        Ok(())
    } else {
        Err(format!("{what} \"{s}\" is not a valid id"))
    }
}

fn need_zone(z: &str) -> Result<(), String> {
    if is_slug(z) {
        Ok(())
    } else {
        Err(format!("\"{z}\" is not a zone key"))
    }
}

/// Validate a list of abilities (a card's Abilities field or a keyword's behavior).
pub fn validate_abilities(list: &[Ability], home: AbilityHome<'_>) -> Result<(), String> {
    if list.len() > MAX_ABILITIES {
        return Err(format!("at most {MAX_ABILITIES} abilities"));
    }
    let mut ids = HashSet::new();
    for a in list {
        if !ids.insert(a.id.as_str()) {
            return Err(format!("two abilities use the id \"{}\"", a.id));
        }
        validate_ability(a, home).map_err(|e| {
            if a.name.is_empty() {
                e
            } else {
                format!("ability \"{}\": {e}", a.name)
            }
        })?;
    }
    Ok(())
}

pub fn validate_ability(a: &Ability, home: AbilityHome<'_>) -> Result<(), String> {
    if a.ability_version != ABILITY_VERSION {
        return Err(format!("ability format version {} is not supported (this CardForge reads version {ABILITY_VERSION})", a.ability_version));
    }
    if a.id.trim().is_empty() || a.id.len() > 64 {
        return Err("an ability needs an id of 1 to 64 characters".into());
    }
    if a.name.chars().count() > 60 {
        return Err("an ability name can be at most 60 characters".into());
    }
    if a.text.chars().count() > MAX_LONG_TEXT {
        return Err(format!(
            "ability text can be at most {MAX_LONG_TEXT} characters"
        ));
    }
    let ongoing = matches!(a.trigger, Trigger::Ongoing { .. });
    trigger(&a.trigger)?;
    if let Some(z) = &a.works_in {
        if matches!(
            a.trigger,
            Trigger::Activated { .. } | Trigger::Ongoing { .. }
        ) {
            return Err(
                "activated and ongoing abilities name their zone in the trigger, not in \"works in\""
                    .into(),
            );
        }
        need_zone(z)?;
    }
    if !a.cost.is_empty() && !matches!(a.trigger, Trigger::Activated { .. }) {
        return Err("only activated abilities have a cost".into());
    }
    cost(&a.cost)?;
    if let Some(l) = &a.limit {
        if ongoing {
            return Err("ongoing abilities always apply, so they can't have a use limit".into());
        }
        if l.count == 0 || l.count > 99 {
            return Err("a use limit needs 1 to 99 uses".into());
        }
    }

    if a.targets.len() > MAX_TARGET_SPECS {
        return Err(format!(
            "an ability can have at most {MAX_TARGET_SPECS} target groups"
        ));
    }
    let mut keys: HashSet<&str> = HashSet::new();
    for t in &a.targets {
        if !is_slug(&t.key) || RESERVED_REFS.contains(&t.key.as_str()) {
            return Err(format!(
                "target name \"{}\" must use a-z, 0-9 and _ and not be one of: {}",
                t.key,
                RESERVED_REFS.join(", ")
            ));
        }
        // Earlier groups, which a filter's condition may compare against.
        let earlier = keys.clone();
        if !keys.insert(t.key.as_str()) {
            return Err(format!("two target groups are called \"{}\"", t.key));
        }
        if t.count.min > t.count.max || t.count.max == 0 || t.count.max > MAX_TARGET_COUNT {
            return Err(format!("target group \"{}\": choose between 0 and {MAX_TARGET_COUNT}, with the minimum not above the maximum", t.key));
        }
        if ongoing && t.chooser != Chooser::All {
            return Err(
                "ongoing abilities cannot ask for choices; use \"all matching\" targets".into(),
            );
        }
        if t.prompt.chars().count() > MAX_TEXT {
            return Err("a target prompt can be at most 200 characters".into());
        }
        filter(&t.filter)?;
        for x in &t.filter.exclude {
            if !earlier.contains(x.as_str()) {
                return Err(format!(
                    "target group \"{}\" leaves out \"{x}\", which is not an earlier target group",
                    t.key
                ));
            }
        }
        if t.filter.top == Some(0) || t.filter.top.is_some_and(|n| n > 100) {
            return Err(format!(
                "target group \"{}\": \"only the top cards\" needs 1 to 100",
                t.key
            ));
        }
        if t.see && t.chooser != Chooser::Controller && t.chooser != Chooser::Opponent {
            return Err(format!(
                "target group \"{}\": only a player who chooses can see the cards",
                t.key
            ));
        }
        if let Some(c) = &t.filter.condition {
            let scope = Scope {
                keys: &earlier,
                home,
                ongoing,
            };
            let mut nodes = 0;
            validate_condition(c, &Ctx::Filter(&scope), 1, &mut nodes)
                .map_err(|e| format!("target group \"{}\", \"only if\": {e}", t.key))?;
        }
    }

    let scope = Scope {
        keys: &keys,
        home,
        ongoing,
    };
    if let Some(c) = &a.condition {
        let mut nodes = 0;
        validate_condition(c, &Ctx::Ability(&scope, false), 1, &mut nodes)?;
    }
    if a.steps.is_empty() {
        return Err("an ability needs at least one step".into());
    }
    let mut count = 0;
    let mut decisions = HashSet::new();
    steps(
        &a.steps,
        &scope,
        Place {
            in_each: false,
            decide: true,
        },
        1,
        &mut count,
        &mut decisions,
    )
}

/// Where a list of steps is.
#[derive(Clone, Copy)]
struct Place {
    /// Inside "for each": "each" names the current target.
    in_each: bool,
    /// Decisions ("you may", "choose one") here are answered before the
    /// ability goes on the stack (at the top level and inside other such
    /// decisions); elsewhere they are asked while it resolves.
    decide: bool,
}

const MAX_OPTIONS: usize = 6;
const MAX_LABEL: usize = 60;

fn decision(
    key: &str,
    prompt: &str,
    scope: &Scope<'_>,
    seen: &mut HashSet<String>,
) -> Result<(), String> {
    if scope.ongoing {
        return Err("ongoing abilities cannot ask \"you may\" or \"choose one\"".into());
    }
    if !is_slug(key) || RESERVED_REFS.contains(&key) {
        return Err(format!(
            "decision name \"{key}\" must use a-z, 0-9 and _ and not be one of: {}",
            RESERVED_REFS.join(", ")
        ));
    }
    if scope.keys.contains(key) || !seen.insert(key.to_string()) {
        return Err(format!("two targets or decisions are called \"{key}\""));
    }
    if prompt.chars().count() > MAX_TEXT {
        return Err("a prompt can be at most 200 characters".into());
    }
    Ok(())
}

fn cost(c: &AbilityCost) -> Result<(), String> {
    for (r, n) in &c.resources {
        need_uuid(r, "cost resource")?;
        if *n < 0 {
            return Err("a cost cannot be negative".into());
        }
    }
    for (e, n) in &c.elements {
        if e != ANY_ELEMENT {
            need_uuid(e, "cost element")?;
        }
        if *n < 0 {
            return Err("a cost cannot be negative".into());
        }
    }
    Ok(())
}

fn trigger(t: &Trigger) -> Result<(), String> {
    match t {
        Trigger::EntersZone { zone, .. }
        | Trigger::LeavesZone { zone, .. }
        | Trigger::Activated { zone, .. }
        | Trigger::Ongoing { zone } => {
            if let Some(z) = zone {
                need_zone(z)?;
            }
        }
        Trigger::PhaseStarts { phase, .. } => {
            if !is_slug(phase) {
                return Err(format!("\"{phase}\" is not a phase key"));
            }
        }
        Trigger::ValueChanged { field, .. } => {
            if !is_slug(field) {
                return Err(format!("\"{field}\" is not a field key"));
            }
        }
        Trigger::ResourceChanged { resource_id, .. } => need_uuid(resource_id, "resource")?,
        Trigger::CounterChanged { name, .. } if name.chars().count() > 40 => {
            return Err("a counter name can be at most 40 characters".into());
        }
        _ => {}
    }
    if let Some(s) = t.source() {
        for (id, what) in [
            (&s.card_type_id, "card type"),
            (&s.element_id, "element"),
            (&s.keyword_id, "keyword"),
        ] {
            if let Some(id) = id {
                need_uuid(id, what)?;
            }
        }
        if let Some(t) = &s.tag {
            if t.trim().is_empty() || t.chars().count() > 40 {
                return Err("a trigger's tag needs 1 to 40 characters".into());
            }
        }
    }
    Ok(())
}

fn filter(f: &CardFilter) -> Result<(), String> {
    if let Some(z) = &f.zone {
        need_zone(z)?;
    }
    for (id, what) in [
        (&f.card_type_id, "card type"),
        (&f.element_id, "element"),
        (&f.keyword_id, "keyword"),
        (&f.card_id, "card"),
    ] {
        if let Some(id) = id {
            need_uuid(id, what)?;
        }
    }
    if let Some(t) = &f.tag {
        if t.trim().is_empty() || t.len() > 40 {
            return Err("a tag filter needs 1 to 40 characters".into());
        }
    }
    if let Some(ft) = &f.field {
        if !is_slug(&ft.field) {
            return Err(format!("\"{}\" is not a field key", ft.field));
        }
    }
    Ok(())
}

struct Scope<'a> {
    keys: &'a HashSet<&'a str>,
    home: AbilityHome<'a>,
    ongoing: bool,
}

impl Scope<'_> {
    fn subject_ok(&self, s: &str, in_each: bool) -> bool {
        matches!(s, REF_THIS | REF_TRIGGER) || (s == REF_EACH && in_each) || self.keys.contains(s)
    }
}

/// Where a condition is used.
enum Ctx<'a> {
    /// A summoning requirement: "this" is the card being played.
    Requirement,
    /// An ability; the flag says whether "each" is available.
    Ability(&'a Scope<'a>, bool),
    /// A game rule checked for each player (a win condition): there is no
    /// card, and nothing is paid.
    Match,
    /// A target filter's "only if" condition: "candidate" is the card being
    /// looked at; the scope holds the target groups chosen before it.
    Filter(&'a Scope<'a>),
}

/// Validate a condition checked for each player by the game rules.
pub(crate) fn validate_match_condition(c: &Condition) -> Result<(), String> {
    let mut nodes = 0;
    validate_condition(c, &Ctx::Match, 1, &mut nodes)
}

/// Validate a summoning requirement's condition tree.
pub(crate) fn validate_requirement_condition(c: &Condition) -> Result<(), String> {
    let mut nodes = 0;
    validate_condition(c, &Ctx::Requirement, 1, &mut nodes)
}

fn validate_condition(
    c: &Condition,
    ctx: &Ctx<'_>,
    depth: usize,
    nodes: &mut usize,
) -> Result<(), String> {
    *nodes += 1;
    if depth > MAX_CONDITION_DEPTH {
        return Err(format!(
            "conditions can be nested at most {MAX_CONDITION_DEPTH} levels deep"
        ));
    }
    if *nodes > MAX_CONDITION_NODES {
        return Err(format!("at most {MAX_CONDITION_NODES} conditions"));
    }
    let subject = |s: &str| -> Result<(), String> {
        let ok = match ctx {
            Ctx::Requirement => s == REF_THIS,
            Ctx::Ability(scope, each) => scope.subject_ok(s, *each),
            Ctx::Filter(scope) => s == REF_CANDIDATE || scope.subject_ok(s, false),
            Ctx::Match => false,
        };
        if ok {
            Ok(())
        } else {
            Err(format!("\"{s}\" does not name a card here"))
        }
    };
    match c {
        Condition::All { conditions } | Condition::Any { conditions } => {
            if conditions.is_empty() {
                return Err(
                    "an \"all of\" or \"any of\" group needs at least one condition".into(),
                );
            }
            for x in conditions {
                validate_condition(x, ctx, depth + 1, nodes)?;
            }
        }
        Condition::Not { condition } => validate_condition(condition, ctx, depth + 1, nodes)?,
        Condition::ResourceCost {
            resource_id,
            amount,
        } => {
            need_uuid(resource_id, "resource")?;
            if amount.is_some_and(|a| a < 0) {
                return Err("a cost cannot be negative".into());
            }
            if matches!(ctx, Ctx::Ability(..) | Ctx::Filter(..)) {
                return Err("\"pay a resource\" is a summoning condition; give activated abilities a cost instead".into());
            }
            if matches!(ctx, Ctx::Match) {
                return Err(
                    "\"pay a resource\" is a summoning condition; use \"have at least\" here"
                        .into(),
                );
            }
        }
        Condition::ResourceAtLeast { resource_id, .. } => need_uuid(resource_id, "resource")?,
        Condition::CardCount {
            zone,
            card_type_id,
            element_id,
            keyword_id,
            ..
        } => {
            if zone.is_empty() {
                return Err("a card count condition needs a zone".into());
            }
            for id in [card_type_id, element_id, keyword_id].into_iter().flatten() {
                need_uuid(id, "filter")?;
            }
        }
        Condition::ValueCompare {
            subject: s, field, ..
        } => {
            subject(s)?;
            if !is_slug(field) {
                return Err(format!("\"{field}\" is not a field key"));
            }
        }
        Condition::HasKeyword {
            subject: s,
            keyword_id,
        } => {
            subject(s)?;
            need_uuid(keyword_id, "keyword")?;
        }
        Condition::HasElement {
            subject: s,
            element_id,
        } => {
            subject(s)?;
            need_uuid(element_id, "element")?;
        }
        Condition::HasTag { subject: s, tag } => {
            subject(s)?;
            if tag.trim().is_empty() || tag.chars().count() > 40 {
                return Err("a tag condition needs 1 to 40 characters".into());
            }
        }
        Condition::InZone { subject: s, zone } => {
            subject(s)?;
            need_zone(zone)?;
        }
        Condition::TurnOf { .. } => {}
        Condition::CardState { subject: s, .. } => subject(s)?,
        Condition::Counters {
            subject: s, name, ..
        } => {
            subject(s)?;
            if name.trim().is_empty() || name.chars().count() > 40 {
                return Err("a counter name needs 1 to 40 characters".into());
            }
        }
        Condition::PhaseIs { phase } => {
            if !is_slug(phase) {
                return Err(format!("\"{phase}\" is not a phase key"));
            }
        }
        Condition::PoolAtLeast { element_id, .. } => {
            if element_id != ANY_ELEMENT {
                need_uuid(element_id, "element")?
            }
        }
        Condition::ElementRelation {
            from, to, label, ..
        } => {
            subject(from)?;
            subject(to)?;
            if label.trim().is_empty() || label.chars().count() > 24 {
                return Err(
                    "an element interaction condition needs a label of 1 to 24 characters".into(),
                );
            }
        }
        Condition::PlaceOn { filter: f } => {
            if !matches!(ctx, Ctx::Requirement) {
                return Err("\"place on a card\" is only a summoning requirement".into());
            }
            filter(f)?;
            if f.condition.is_some() {
                return Err("the card to place on cannot have an \"only if\" condition".into());
            }
        }
        Condition::Materials {
            filter: f,
            count,
            to,
        } => {
            if !matches!(ctx, Ctx::Requirement) {
                return Err("\"use materials\" is only a summoning requirement".into());
            }
            filter(f)?;
            if !(1..=20).contains(count) {
                return Err("materials need a count from 1 to 20".into());
            }
            if to.chars().count() > 64 {
                return Err("the zone for materials is not a zone key".into());
            }
        }
        Condition::Custom {
            description,
            effect_id,
            ..
        } => {
            if description.trim().is_empty() {
                return Err("a custom condition needs a description".into());
            }
            if description.chars().count() > MAX_TEXT {
                return Err(
                    "a custom condition's description can be at most 200 characters".into(),
                );
            }
            if let Some(e) = effect_id {
                if !valid_effect_id(e) {
                    return Err(format!(
                        "custom condition effect id \"{e}\" is not a valid effect id"
                    ));
                }
            }
        }
    }
    Ok(())
}

fn steps(
    list: &[Step],
    scope: &Scope<'_>,
    place: Place,
    depth: usize,
    count: &mut usize,
    seen: &mut HashSet<String>,
) -> Result<(), String> {
    let in_each = place.in_each;
    let nested = Place {
        in_each,
        decide: false,
    };
    if depth > MAX_STEP_DEPTH {
        return Err(format!(
            "steps can be nested at most {MAX_STEP_DEPTH} levels deep"
        ));
    }
    for s in list {
        *count += 1;
        if *count > MAX_STEPS {
            return Err(format!("an ability can have at most {MAX_STEPS} steps"));
        }
        match s {
            Step::Effect {
                effect,
                params,
                target,
            } => effect_step(effect, params, target.as_deref(), scope, in_each)?,
            Step::If {
                condition,
                then,
                otherwise,
            } => {
                let mut nodes = 0;
                validate_condition(condition, &Ctx::Ability(scope, in_each), 1, &mut nodes)?;
                steps(then, scope, nested, depth + 1, count, seen)?;
                steps(otherwise, scope, nested, depth + 1, count, seen)?;
            }
            Step::ForEach {
                target,
                steps: inner,
            } => {
                if !scope.keys.contains(target.as_str())
                    && !matches!(
                        target.as_str(),
                        REF_THIS | REF_TRIGGER | REF_CONTROLLER | REF_OPPONENT
                    )
                {
                    return Err(format!(
                        "\"for each\" names \"{target}\", which is not a target group"
                    ));
                }
                steps(
                    inner,
                    scope,
                    Place {
                        in_each: true,
                        decide: false,
                    },
                    depth + 1,
                    count,
                    seen,
                )?;
            }
            Step::CoinFlip { heads, tails } => {
                if scope.ongoing {
                    return Err("ongoing abilities cannot flip coins".into());
                }
                if heads.is_empty() && tails.is_empty() {
                    return Err("a coin flip needs at least one step for heads or tails".into());
                }
                steps(heads, scope, nested, depth + 1, count, seen)?;
                steps(tails, scope, nested, depth + 1, count, seen)?;
            }
            Step::May {
                key,
                prompt,
                cost: c,
                steps: yes,
                otherwise,
            } => {
                decision(key, prompt, scope, seen)?;
                cost(c)?;
                if !place.decide && !c.is_empty() {
                    return Err("a \"you may\" inside \"if\", \"for each\" or a coin flip is asked while the ability resolves, so it cannot have a cost; put the cost on a \"you may\" outside them".into());
                }
                if yes.is_empty() && otherwise.is_empty() {
                    return Err("\"you may\" needs at least one step".into());
                }
                steps(yes, scope, place, depth + 1, count, seen)?;
                steps(otherwise, scope, place, depth + 1, count, seen)?;
            }
            Step::ChooseOne {
                key,
                prompt,
                chooser,
                options,
            } => {
                decision(key, prompt, scope, seen)?;
                if *chooser == Chooser::All {
                    return Err(
                        "\"choose one\" is chosen by a player or at random, not \"all\"".into(),
                    );
                }
                if options.len() < 2 || options.len() > MAX_OPTIONS {
                    return Err(format!("\"choose one\" needs 2 to {MAX_OPTIONS} options"));
                }
                let mut labels = HashSet::new();
                for o in options {
                    let label = o.label.trim();
                    if label.is_empty() || label.chars().count() > MAX_LABEL {
                        return Err(format!("each option of \"choose one\" needs a label of 1 to {MAX_LABEL} characters"));
                    }
                    if !labels.insert(label.to_lowercase()) {
                        return Err(format!(
                            "two options of \"choose one\" are called \"{label}\""
                        ));
                    }
                    steps(&o.steps, scope, place, depth + 1, count, seen)?;
                }
            }
        }
    }
    Ok(())
}

fn effect_step(
    id: &str,
    params: &serde_json::Map<String, Value>,
    target: Option<&str>,
    scope: &Scope<'_>,
    in_each: bool,
) -> Result<(), String> {
    let Some(info) = builtin(id) else {
        if id.starts_with("cardforge.") {
            return Err(format!("there is no built-in effect \"{id}\""));
        }
        if !valid_effect_id(id) {
            return Err(format!("\"{id}\" is not a valid effect id"));
        }
        if scope.ongoing {
            return Err("ongoing abilities can only use built-in modifier effects".into());
        }
        // A custom effect: its parameters are checked against its manifest
        // when it is installed (Lua effects arrive in a later milestone).
        return Ok(());
    };
    if scope.ongoing && !info.modifier {
        return Err(format!("ongoing abilities can only use effects that change cards over time; \"{}\" cannot be ongoing", info.name));
    }
    if let (Some(_), Targets::None) = (target, info.targets) {
        return Err(format!("{} does not act on cards or players", info.name));
    }
    if let Some(t) = target {
        let known = scope.keys.contains(t)
            || matches!(
                t,
                REF_THIS | REF_TRIGGER | REF_CONTROLLER | REF_OPPONENT | REF_TRIGGER_PLAYER
            )
            || (t == REF_EACH && in_each);
        if !known {
            return Err(format!("{}: \"{t}\" is not a target group", info.name));
        }
        let player_ref = matches!(t, REF_CONTROLLER | REF_OPPONENT | REF_TRIGGER_PLAYER);
        let card_ref = matches!(t, REF_THIS | REF_TRIGGER);
        if (player_ref && info.targets == Targets::Cards)
            || (card_ref && info.targets == Targets::Players)
        {
            return Err(format!("{} cannot act on \"{t}\"", info.name));
        }
    }
    for key in params.keys() {
        if info.param(key).is_none() {
            return Err(format!("{} has no setting \"{key}\"", info.name));
        }
    }
    for p in &info.params {
        let Some(v) = params.get(p.key) else {
            if p.required {
                return Err(format!("{} needs \"{}\"", info.name, p.label));
            }
            continue;
        };
        param_value(p.kind, v, &p.options, p.min, scope, in_each)
            .map_err(|e| format!("{}, {}: {e}", info.name, p.label))?;
    }
    if matches!(id, "cardforge.damage" | "cardforge.heal")
        && !params.contains_key("field")
        && !params.contains_key("resource")
    {
        return Err(format!(
            "{} needs a card field or a player resource",
            info.name
        ));
    }
    Ok(())
}

fn param_value(
    kind: ParamKind,
    v: &Value,
    options: &[&str],
    min: Option<i64>,
    scope: &Scope<'_>,
    in_each: bool,
) -> Result<(), String> {
    // References to keyword parameters and card values.
    if let Some(o) = v.as_object() {
        if let Some(key) = o.get("$param") {
            let key = key.as_str().unwrap_or_default();
            return match scope.home {
                AbilityHome::Keyword(params) if params.iter().any(|p| p.key == key) => Ok(()),
                AbilityHome::Keyword(_) => Err(format!("the keyword has no parameter \"{key}\"")),
                AbilityHome::Card => {
                    Err("only keyword behaviors can use keyword parameters".into())
                }
            };
        }
        if let Some(of) = o.get(crate::setup::ability::ELEMENT_REF) {
            if kind != ParamKind::Element {
                return Err("only an element can be \"one of a card's elements\"".into());
            }
            let of = of.as_str().unwrap_or_default();
            return if scope.subject_ok(of, in_each) {
                Ok(())
            } else {
                Err(format!("\"{of}\" does not name a card here"))
            };
        }
        if let Some(list) = o.get(crate::setup::ability::ELEMENT_CHOICE_REF) {
            if kind != ParamKind::Element {
                return Err("only an element can be \"an element the player picks\"".into());
            }
            let ids: Vec<&str> = list
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                .unwrap_or_default();
            let all_ids = list.as_array().is_some_and(|a| a.len() == ids.len());
            return if !all_ids || ids.is_empty() || ids.len() > 50 {
                Err("pick at least one element to choose from".into())
            } else if ids.iter().any(|s| *s != ANY_ELEMENT && !is_uuid(s)) {
                Err("the elements to choose from must be elements of the game".into())
            } else {
                Ok(())
            };
        }
        if let Some(name) = o.get(crate::setup::ability::COUNTERS_REF) {
            if kind != ParamKind::Integer {
                return Err("only numbers can be a number of counters".into());
            }
            if !name
                .as_str()
                .is_some_and(|n| !n.trim().is_empty() && n.chars().count() <= 40)
            {
                return Err("\"$counters\" needs a counter name".into());
            }
            let of = o.get("of").and_then(|x| x.as_str()).unwrap_or(REF_THIS);
            return if scope.subject_ok(of, in_each) {
                Ok(())
            } else {
                Err(format!("\"{of}\" does not name a card here"))
            };
        }
        if let Some(v) = o.get(crate::setup::ability::DAMAGE_REF) {
            if kind != ParamKind::Integer {
                return Err("only numbers can be the damage dealt".into());
            }
            return if v.as_bool() == Some(true) && o.len() == 1 {
                Ok(())
            } else {
                Err("\"$damage\" must be true".into())
            };
        }
        if let Some(v) = o.get(crate::setup::ability::EXCESS_REF) {
            if kind != ParamKind::Integer {
                return Err("only numbers can be the excess damage".into());
            }
            return if v.as_bool() == Some(true) && o.len() == 1 {
                Ok(())
            } else {
                Err("\"$excess\" must be true".into())
            };
        }
        if let Some(of) = o.get(crate::setup::ability::X_REF) {
            if !matches!(kind, ParamKind::Integer | ParamKind::Text) {
                return Err("only numbers can be X".into());
            }
            let of = of.as_str().unwrap_or_default();
            return if of == crate::setup::ability::X_ABILITY || scope.subject_ok(of, in_each) {
                Ok(())
            } else {
                Err(format!("\"{of}\" does not name a card here"))
            };
        }
        if let Some(f) = o.get(crate::setup::ability::COUNT_REF) {
            if !matches!(kind, ParamKind::Integer | ParamKind::Text) {
                return Err("only numbers can count cards".into());
            }
            let f: CardFilter = serde_json::from_value(f.clone())
                .map_err(|e| format!("has an invalid card count: {e}"))?;
            if f.condition.is_some() {
                return Err("a card count cannot have an \"only if\" condition".into());
            }
            return Ok(());
        }
        if let Some(field) = o.get("$field") {
            if !matches!(kind, ParamKind::Integer | ParamKind::Text) {
                return Err("only numbers and text can come from a card's value".into());
            }
            if !field.as_str().is_some_and(is_slug) {
                return Err("\"$field\" needs a field key".into());
            }
            let of = o.get("of").and_then(|x| x.as_str()).unwrap_or(REF_THIS);
            return if scope.subject_ok(of, in_each) {
                Ok(())
            } else {
                Err(format!("\"{of}\" does not name a card here"))
            };
        }
    }
    let ok = match kind {
        ParamKind::Integer => v
            .as_i64()
            .is_some_and(|n| min.is_none_or(|m| n >= m) && n.abs() <= 1_000_000),
        ParamKind::Boolean => v.is_boolean(),
        ParamKind::Text => v
            .as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= MAX_TEXT),
        ParamKind::Choice => v.as_str().is_some_and(|s| options.contains(&s)),
        ParamKind::Field | ParamKind::Zone | ParamKind::Phase => v.as_str().is_some_and(is_slug),
        ParamKind::Resource | ParamKind::Keyword | ParamKind::Card | ParamKind::CardType => {
            v.as_str().is_some_and(is_uuid)
        }
        ParamKind::Element => v
            .as_str()
            .is_some_and(|s| s == ANY_ELEMENT || is_uuid(s) || options.contains(&s)),
        ParamKind::Duration => serde_json::from_value::<Duration>(v.clone()).is_ok(),
        ParamKind::KeywordValues => v
            .as_object()
            .is_some_and(|o| o.len() <= 10 && o.keys().all(|k| is_slug(k))),
        ParamKind::TargetRef => v.as_str().is_some_and(|s| scope.subject_ok(s, in_each)),
    };
    if ok {
        Ok(())
    } else if !options.is_empty() {
        Err(format!("must be one of: {}", options.join(", ")))
    } else {
        Err("has an invalid value".into())
    }
}

// --------------------------------------------------------------------- refs

/// One setup item an ability or condition points at, with where it is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityRef {
    pub detail: String,
    pub target: Target,
}

fn push(out: &mut Vec<AbilityRef>, detail: &str, target: Target) {
    out.push(AbilityRef {
        detail: detail.to_string(),
        target,
    });
}

pub(crate) fn filter_refs(f: &CardFilter, what: &str, out: &mut Vec<AbilityRef>) {
    if let Some(z) = &f.zone {
        push(out, &format!("{what} zone"), Target::Zone(z.clone()));
    }
    if let Some(t) = &f.card_type_id {
        push(
            out,
            &format!("{what} card type"),
            Target::Item(SetupKind::CardType, t.clone()),
        );
    }
    if let Some(e) = &f.element_id {
        push(
            out,
            &format!("{what} element"),
            Target::Item(SetupKind::Element, e.clone()),
        );
    }
    if let Some(k) = &f.keyword_id {
        push(
            out,
            &format!("{what} keyword"),
            Target::Item(SetupKind::Keyword, k.clone()),
        );
    }
    if let Some(c) = &f.condition {
        condition_refs(c, out);
    }
}

/// Setup items, zones and phases a condition refers to.
pub fn condition_refs(c: &Condition, out: &mut Vec<AbilityRef>) {
    match c {
        Condition::All { conditions } | Condition::Any { conditions } => {
            conditions.iter().for_each(|c| condition_refs(c, out))
        }
        Condition::Not { condition } => condition_refs(condition, out),
        Condition::ResourceCost { resource_id, .. }
        | Condition::ResourceAtLeast { resource_id, .. } => push(
            out,
            "resource condition",
            Target::Item(SetupKind::Resource, resource_id.clone()),
        ),
        Condition::CardCount {
            zone,
            card_type_id,
            element_id,
            keyword_id,
            ..
        } => {
            push(out, "card count zone", Target::Zone(zone.clone()));
            if let Some(k) = keyword_id {
                push(
                    out,
                    "card count keyword filter",
                    Target::Item(SetupKind::Keyword, k.clone()),
                );
            }
            if let Some(t) = card_type_id {
                push(
                    out,
                    "card count type filter",
                    Target::Item(SetupKind::CardType, t.clone()),
                );
            }
            if let Some(e) = element_id {
                push(
                    out,
                    "card count element filter",
                    Target::Item(SetupKind::Element, e.clone()),
                );
            }
        }
        Condition::HasKeyword { keyword_id, .. } => push(
            out,
            "keyword condition",
            Target::Item(SetupKind::Keyword, keyword_id.clone()),
        ),
        Condition::PoolAtLeast { element_id, .. } if element_id == ANY_ELEMENT => {}
        Condition::HasElement { element_id, .. } | Condition::PoolAtLeast { element_id, .. } => {
            push(
                out,
                "element condition",
                Target::Item(SetupKind::Element, element_id.clone()),
            )
        }
        Condition::InZone { zone, .. } => push(out, "zone condition", Target::Zone(zone.clone())),
        Condition::PhaseIs { phase } => push(out, "phase condition", Target::Phase(phase.clone())),
        Condition::PlaceOn { filter } => filter_refs(filter, "place-on filter", out),
        Condition::Materials { filter, to, .. } => {
            filter_refs(filter, "materials filter", out);
            if !to.is_empty() {
                push(out, "materials zone", Target::Zone(to.clone()));
            }
        }
        Condition::ValueCompare { .. }
        | Condition::HasTag { .. }
        | Condition::Counters { .. }
        | Condition::CardState { .. }
        | Condition::TurnOf { .. }
        | Condition::ElementRelation { .. }
        | Condition::Custom { .. } => {}
    }
}

/// Setup items, zones and phases an ability refers to.
pub fn ability_refs(a: &Ability) -> Vec<AbilityRef> {
    let mut out = vec![];
    match &a.trigger {
        Trigger::EntersZone { zone: Some(z), .. }
        | Trigger::LeavesZone { zone: Some(z), .. }
        | Trigger::Activated { zone: Some(z), .. }
        | Trigger::Ongoing { zone: Some(z) } => {
            push(&mut out, "trigger zone", Target::Zone(z.clone()))
        }
        Trigger::PhaseStarts { phase, .. } => {
            push(&mut out, "trigger phase", Target::Phase(phase.clone()))
        }
        Trigger::ResourceChanged { resource_id, .. } => push(
            &mut out,
            "trigger resource",
            Target::Item(SetupKind::Resource, resource_id.clone()),
        ),
        _ => {}
    }
    if let Some(z) = &a.works_in {
        push(
            &mut out,
            "zone the ability works in",
            Target::Zone(z.clone()),
        );
    }
    if let Some(s) = a.trigger.source() {
        if let Some(t) = &s.card_type_id {
            push(
                &mut out,
                "trigger card type",
                Target::Item(SetupKind::CardType, t.clone()),
            );
        }
        if let Some(e) = &s.element_id {
            push(
                &mut out,
                "trigger element",
                Target::Item(SetupKind::Element, e.clone()),
            );
        }
        if let Some(k) = &s.keyword_id {
            push(
                &mut out,
                "trigger keyword",
                Target::Item(SetupKind::Keyword, k.clone()),
            );
        }
    }
    if let Some(c) = &a.condition {
        condition_refs(c, &mut out);
    }
    for r in a.cost.resources.keys() {
        push(
            &mut out,
            "cost",
            Target::Item(SetupKind::Resource, r.clone()),
        );
    }
    for e in a.cost.elements.keys().filter(|e| *e != ANY_ELEMENT) {
        push(
            &mut out,
            "cost",
            Target::Item(SetupKind::Element, e.clone()),
        );
    }
    if let Some(x) = &a.cost.x {
        if let Some(r) = &x.resource_id {
            push(
                &mut out,
                "X cost",
                Target::Item(SetupKind::Resource, r.clone()),
            );
        }
        if let Some(e) = x.element_id.as_ref().filter(|e| *e != ANY_ELEMENT) {
            push(
                &mut out,
                "X cost",
                Target::Item(SetupKind::Element, e.clone()),
            );
        }
    }
    for t in &a.targets {
        filter_refs(&t.filter, "target", &mut out);
    }
    step_refs(&a.steps, &mut out);
    out
}

fn step_refs(list: &[Step], out: &mut Vec<AbilityRef>) {
    for s in list {
        match s {
            Step::Effect { effect, params, .. } => {
                // Counted amounts name zones, types, elements and keywords.
                for v in params.values() {
                    if let Some(f) = crate::setup::ability::count_filter(v) {
                        filter_refs(&f, "counted amount", out);
                    }
                }
                let Some(info) = builtin(effect) else {
                    continue;
                };
                for p in &info.params {
                    let detail = format!("{}: {}", info.name, p.label);
                    if let Some(list) = params
                        .get(p.key)
                        .and_then(crate::setup::ability::element_choice)
                    {
                        for id in list.into_iter().filter(|id| id != ANY_ELEMENT) {
                            push(out, &detail, Target::Item(SetupKind::Element, id));
                        }
                        continue;
                    }
                    let Some(id) = params.get(p.key).and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let target = match p.kind {
                        ParamKind::Zone => Target::Zone(id.to_string()),
                        ParamKind::Phase => Target::Phase(id.to_string()),
                        ParamKind::Resource => Target::Item(SetupKind::Resource, id.to_string()),
                        ParamKind::Element if id != ANY_ELEMENT && id != ALL_ELEMENTS => {
                            Target::Item(SetupKind::Element, id.to_string())
                        }
                        ParamKind::Keyword => Target::Item(SetupKind::Keyword, id.to_string()),
                        ParamKind::CardType => Target::Item(SetupKind::CardType, id.to_string()),
                        _ => continue,
                    };
                    push(out, &detail, target);
                }
            }
            Step::If {
                condition,
                then,
                otherwise,
            } => {
                condition_refs(condition, out);
                step_refs(then, out);
                step_refs(otherwise, out);
            }
            Step::ForEach { steps, .. } => step_refs(steps, out),
            Step::May {
                cost,
                steps,
                otherwise,
                ..
            } => {
                for r in cost.resources.keys() {
                    push(
                        out,
                        "\"you may\" cost",
                        Target::Item(SetupKind::Resource, r.clone()),
                    );
                }
                for e in cost.elements.keys().filter(|e| *e != ANY_ELEMENT) {
                    push(
                        out,
                        "\"you may\" cost",
                        Target::Item(SetupKind::Element, e.clone()),
                    );
                }
                step_refs(steps, out);
                step_refs(otherwise, out);
            }
            Step::ChooseOne { options, .. } => {
                options.iter().for_each(|o| step_refs(&o.steps, out))
            }
            Step::CoinFlip { heads, tails } => {
                step_refs(heads, out);
                step_refs(tails, out);
            }
        }
    }
}
