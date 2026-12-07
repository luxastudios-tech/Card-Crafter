//! Structural validation of setup documents, rules and field values.
//! Reference checks (does that element exist?) live in `refs`.

use super::model::*;
use crate::error::{CoreError, CoreResult};
use serde_json::Value;
use std::collections::HashSet;

const MAX_NAME: usize = 60;
const MAX_TEXT: usize = 200;
const MAX_LONG_TEXT: usize = 5000;
const MAX_FIELDS: usize = 100;
const MAX_CONDITION_DEPTH: usize = 8;
const MAX_CONDITION_NODES: usize = 64;

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

pub fn item_name(name: &str, what: &str) -> CoreResult<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(bad(format!("the {what} needs a name")));
    }
    if n.chars().count() > MAX_NAME {
        return Err(bad(format!("names can be at most {MAX_NAME} characters")));
    }
    if n.chars().any(|c| c.is_control()) {
        return Err(bad("names cannot contain control characters"));
    }
    Ok(n.to_string())
}

pub fn uuid(id: &str) -> CoreResult<()> {
    uuid::Uuid::parse_str(id).map(|_| ()).map_err(|_| bad(format!("\"{id}\" is not a valid id")))
}

/// Stable keys for fields, zones and phases: `a-z`, then `a-z 0-9 _`, up to 40.
pub fn is_slug(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some('a'..='z'))
        && s.len() <= 40
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn color(c: &str, what: &str) -> CoreResult<()> {
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit());
    if ok {
        Ok(())
    } else {
        Err(bad(format!("{what}: \"{c}\" is not a color like #a1b2c3")))
    }
}

fn text(s: &str, max: usize, what: &str) -> CoreResult<()> {
    if s.chars().count() > max {
        Err(bad(format!("{what} can be at most {max} characters")))
    } else {
        Ok(())
    }
}

fn typed<T: serde::de::DeserializeOwned>(v: &Value, what: &str) -> CoreResult<T> {
    serde_json::from_value(v.clone()).map_err(|e| bad(format!("{what} settings are not valid: {e}")))
}

/// Validate a kind's data document and return its normalized form
/// (defaults filled in, unknown keys rejected).
pub fn item_data(kind: SetupKind, v: &Value) -> CoreResult<Value> {
    let out = match kind {
        SetupKind::CardType => {
            let d: CardTypeData = typed(v, "card type")?;
            card_type(&d)?;
            serde_json::to_value(d)
        }
        SetupKind::Element => {
            let d: ElementData = typed(v, "element")?;
            color(&d.color, "element color")?;
            text(&d.description, MAX_LONG_TEXT, "the description")?;
            for (k, label) in &d.relations {
                uuid(k)?;
                let l = label.trim();
                if l.is_empty() || l.chars().count() > 24 {
                    return Err(bad("each element interaction needs a label of 1 to 24 characters"));
                }
            }
            let mut d = d;
            d.relations = d.relations.into_iter().map(|(k, l)| (k, l.trim().to_string())).collect();
            serde_json::to_value(d)
        }
        SetupKind::Resource => {
            let d: ResourceData = typed(v, "resource")?;
            color(&d.color, "resource color")?;
            text(&d.description, MAX_LONG_TEXT, "the description")?;
            if d.starting_value < d.min_value {
                return Err(bad("the starting value is below the minimum"));
            }
            if let Some(max) = d.max_value {
                if max < d.min_value {
                    return Err(bad("the maximum is below the minimum"));
                }
                if d.starting_value > max {
                    return Err(bad("the starting value is above the maximum"));
                }
            }
            serde_json::to_value(d)
        }
        SetupKind::Keyword => {
            let d: KeywordData = typed(v, "keyword")?;
            text(&d.description, MAX_LONG_TEXT, "the description")?;
            text(&d.reminder_text, MAX_TEXT, "reminder text")?;
            if d.behavior.as_ref().is_some_and(|b| !b.is_null()) {
                return Err(bad("keyword behaviors are added with the mechanics engine; leave behavior empty for now"));
            }
            serde_json::to_value(d)
        }
        SetupKind::Requirement => {
            let d: RequirementData = typed(v, "summoning requirement")?;
            text(&d.description, MAX_LONG_TEXT, "the description")?;
            let mut nodes = 0;
            condition(&d.condition, 1, &mut nodes)?;
            serde_json::to_value(d)
        }
        SetupKind::Rarity => {
            let d: RarityData = typed(v, "rarity")?;
            color(&d.color, "rarity color")?;
            serde_json::to_value(d)
        }
        SetupKind::Template => {
            let d: TemplateData = typed(v, "template")?;
            template(&d)?;
            serde_json::to_value(d)
        }
    };
    out.map_err(|e| CoreError::Other(e.to_string()))
}

const MAX_COMPONENTS: usize = 300;
const MAX_CANVAS: u32 = 4000;
const MIN_CANVAS: u32 = 100;

fn paint(p: &Paint, what: &str) -> CoreResult<()> {
    match p {
        Paint::Fixed { color: c } => color(c, what),
        Paint::Element { fallback, field } | Paint::Elements { fallback, field } => {
            if let Some(f) = field {
                if !is_slug(f) {
                    return Err(bad(format!("{what}: \"{f}\" is not a field key")));
                }
            }
            color(fallback, what)
        }
        Paint::Rarity { fallback } | Paint::CardType { fallback } => color(fallback, what),
    }
}

fn number(n: f64, min: f64, max: f64, what: &str) -> CoreResult<()> {
    if n.is_finite() && n >= min && n <= max {
        Ok(())
    } else {
        Err(bad(format!("{what} must be between {min} and {max}")))
    }
}

fn crop(c: &Crop, what: &str) -> CoreResult<()> {
    number(c.x, 0.0, 1.0, &format!("{what}: crop position"))?;
    number(c.y, 0.0, 1.0, &format!("{what}: crop position"))?;
    number(c.zoom, 1.0, 10.0, &format!("{what}: zoom"))
}

/// Component keys: letters, digits, `_` and `-`, up to 40.
fn component_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn template(d: &TemplateData) -> CoreResult<()> {
    text(&d.description, MAX_LONG_TEXT, "the description")?;
    if !(MIN_CANVAS..=MAX_CANVAS).contains(&d.width) || !(MIN_CANVAS..=MAX_CANVAS).contains(&d.height) {
        return Err(bad(format!("card width and height must be between {MIN_CANVAS} and {MAX_CANVAS}")));
    }
    number(d.corner_radius, 0.0, (d.width.min(d.height) / 2) as f64, "the corner radius")?;
    if let Some(p) = &d.background {
        paint(p, "background")?;
    }
    if d.components.len() > MAX_COMPONENTS {
        return Err(bad(format!("a template can have at most {MAX_COMPONENTS} components")));
    }
    let mut ids = HashSet::new();
    let limit = (MAX_CANVAS * 2) as f64;
    for c in &d.components {
        if !component_id(&c.id) {
            return Err(bad(format!("component key \"{}\" may only use letters, digits, _ and - (up to 40)", c.id)));
        }
        if !ids.insert(c.id.as_str()) {
            return Err(bad(format!("two components use the key \"{}\"", c.id)));
        }
        if let Some(g) = &c.group {
            if !component_id(g) {
                return Err(bad(format!("group key \"{g}\" may only use letters, digits, _ and - (up to 40)")));
            }
        }
        let what = if c.name.is_empty() { c.id.clone() } else { c.name.clone() };
        if c.name.chars().count() > MAX_NAME {
            return Err(bad(format!("component names can be at most {MAX_NAME} characters")));
        }
        number(c.x, -limit, limit, &format!("{what}: position"))?;
        number(c.y, -limit, limit, &format!("{what}: position"))?;
        number(c.w, 1.0, limit, &format!("{what}: width"))?;
        number(c.h, 1.0, limit, &format!("{what}: height"))?;
        number(c.rotation, -360.0, 360.0, &format!("{what}: rotation"))?;
        number(c.opacity, 0.0, 1.0, &format!("{what}: opacity"))?;
        number(c.stroke_width, 0.0, 200.0, &format!("{what}: border width"))?;
        number(c.radius, 0.0, limit, &format!("{what}: corner radius"))?;
        number(c.padding, 0.0, 500.0, &format!("{what}: padding"))?;
        for p in [&c.fill, &c.stroke, &c.font.color, &c.font.outline].into_iter().flatten() {
            paint(p, &what)?;
        }
        if let Some(g) = &c.gradient {
            if g.stops.len() + 1 > MAX_PAINT_COLORS {
                return Err(bad(format!("{what}: a gradient can have at most {MAX_PAINT_COLORS} colors")));
            }
            for p in g.stops.iter().chain(&g.to) {
                paint(p, &what)?;
            }
            number(g.angle, -360.0, 360.0, &format!("{what}: gradient angle"))?;
        }
        for sh in [&c.shadow, &c.font.shadow].into_iter().flatten() {
            shadow(sh, &what)?;
        }
        number(c.font.outline_width, 0.0, 50.0, &format!("{what}: text outline width"))?;
        number(c.font.letter_spacing, -50.0, 200.0, &format!("{what}: letter spacing"))?;
        text(&c.text, MAX_LONG_TEXT, &format!("{what}: text"))?;
        let f = &c.font;
        if !matches!(f.family.as_str(), "sans" | "serif" | "mono") {
            return Err(bad(format!("{what}: built-in font must be sans, serif or mono")));
        }
        number(f.size, 1.0, 1000.0, &format!("{what}: text size"))?;
        number(f.min_size, 1.0, f.size.max(1.0), &format!("{what}: smallest text size"))?;
        number(f.line_height, 0.5, 4.0, &format!("{what}: line height"))?;
        if !(100..=900).contains(&f.weight) {
            return Err(bad(format!("{what}: font weight must be between 100 and 900")));
        }
        for a in [&f.asset_id, &c.image_asset_id, &c.shape_asset_id].into_iter().flatten() {
            uuid(a)?;
        }
        for k in [&c.image_field, &c.field].into_iter().flatten() {
            if !is_slug(k) {
                return Err(bad(format!("{what}: \"{k}\" is not a field key")));
            }
        }
        crop(&c.crop, &what)?;
        if c.show_when.len() > 10 {
            return Err(bad(format!("{what}: at most 10 show rules")));
        }
        for r in &c.show_when {
            if r.field != "name" && !is_slug(&r.field) {
                return Err(bad(format!("{what}: show rule field \"{}\" is not a field key", r.field)));
            }
        }
    }
    Ok(())
}

fn shadow(s: &Shadow, what: &str) -> CoreResult<()> {
    paint(&s.color, what)?;
    number(s.blur, 0.0, 200.0, &format!("{what}: shadow blur"))?;
    number(s.x, -500.0, 500.0, &format!("{what}: shadow offset"))?;
    number(s.y, -500.0, 500.0, &format!("{what}: shadow offset"))?;
    number(s.opacity, 0.0, 1.0, &format!("{what}: shadow strength"))
}

pub fn layout_override(o: &LayoutOverride) -> CoreResult<()> {
    if let Some(s) = o.font_size {
        number(s, 1.0, 1000.0, "text size")?;
    }
    if let Some(c) = &o.crop {
        crop(c, "artwork")?;
    }
    if let Some(t) = &o.text {
        text(t, MAX_LONG_TEXT, "replacement text")?;
    }
    Ok(())
}

fn card_type(d: &CardTypeData) -> CoreResult<()> {
    if let Some(c) = &d.color {
        color(c, "card type color")?;
    }
    if let Some(t) = &d.template_id {
        uuid(t)?;
    }
    text(&d.description, MAX_LONG_TEXT, "the description")?;
    if d.fields.len() > MAX_FIELDS {
        return Err(bad(format!("a card type can have at most {MAX_FIELDS} fields")));
    }
    let mut ids = HashSet::new();
    for f in &d.fields {
        if !is_slug(&f.id) {
            return Err(bad(format!(
                "field key \"{}\" must start with a lowercase letter and use only a-z, 0-9 and _ (max 40)",
                f.id
            )));
        }
        if matches!(f.id.as_str(), "name" | "id" | "type") {
            return Err(bad(format!("\"{}\" is reserved and cannot be a field key", f.id)));
        }
        if !ids.insert(f.id.as_str()) {
            return Err(bad(format!("two fields use the key \"{}\"", f.id)));
        }
        if f.label.trim().is_empty() || f.label.chars().count() > MAX_NAME {
            return Err(bad(format!("field \"{}\" needs a label of 1 to {MAX_NAME} characters", f.id)));
        }
        if f.kind == FieldKind::Choice {
            if f.options.is_empty() {
                return Err(bad(format!("choice field \"{}\" needs at least one option", f.label)));
            }
            let mut seen = HashSet::new();
            for o in &f.options {
                if o.trim().is_empty() || !seen.insert(o.trim()) {
                    return Err(bad(format!("choice field \"{}\" has an empty or repeated option", f.label)));
                }
            }
        } else if !f.options.is_empty() {
            return Err(bad(format!("only choice fields have options (field \"{}\")", f.label)));
        }
        if f.multiple && !matches!(f.kind, FieldKind::Choice | FieldKind::Element) {
            return Err(bad(format!("only choice and element fields can hold several values (field \"{}\")", f.label)));
        }
        if f.max_length.is_some() || f.recommended_length.is_some() {
            let cap = match f.kind {
                FieldKind::Text => MAX_TEXT,
                FieldKind::LongText => MAX_LONG_TEXT,
                _ => return Err(bad(format!("only text fields have a length limit (field \"{}\")", f.label))),
            } as u32;
            for n in [f.max_length, f.recommended_length].into_iter().flatten() {
                if n == 0 || n > cap {
                    return Err(bad(format!("field \"{}\": lengths must be between 1 and {cap}", f.label)));
                }
            }
            if let (Some(m), Some(r)) = (f.max_length, f.recommended_length) {
                if r > m {
                    return Err(bad(format!("field \"{}\": the recommended length is above the maximum", f.label)));
                }
            }
        }
        if (f.min.is_some() || f.max.is_some()) && f.kind != FieldKind::Number {
            return Err(bad(format!("only number fields have a minimum and maximum (field \"{}\")", f.label)));
        }
        if let (Some(a), Some(b)) = (f.min, f.max) {
            if a > b {
                return Err(bad(format!("field \"{}\": the minimum is above the maximum", f.label)));
            }
        }
        if let Some(def) = &f.default {
            check_field_value(f, def).map_err(|e| bad(format!("default of field \"{}\": {e}", f.label)))?;
        }
    }
    let mut zones = HashSet::new();
    for z in &d.restrictions.play_zones {
        if !zones.insert(z) {
            return Err(bad("a play zone is listed twice"));
        }
    }
    let mut reqs = HashSet::new();
    for r in &d.requirement_ids {
        uuid(r)?;
        if !reqs.insert(r) {
            return Err(bad("a summoning requirement is listed twice"));
        }
    }
    Ok(())
}

fn condition(c: &Condition, depth: usize, nodes: &mut usize) -> CoreResult<()> {
    *nodes += 1;
    if depth > MAX_CONDITION_DEPTH {
        return Err(bad(format!("conditions can be nested at most {MAX_CONDITION_DEPTH} levels deep")));
    }
    if *nodes > MAX_CONDITION_NODES {
        return Err(bad(format!("a requirement can have at most {MAX_CONDITION_NODES} conditions")));
    }
    match c {
        Condition::All { conditions } | Condition::Any { conditions } => {
            if conditions.is_empty() {
                return Err(bad("an \"all of\" or \"any of\" group needs at least one condition"));
            }
            for x in conditions {
                condition(x, depth + 1, nodes)?;
            }
        }
        Condition::Not { condition: x } => condition(x, depth + 1, nodes)?,
        Condition::ResourceCost { resource_id, amount } => {
            uuid(resource_id)?;
            if amount.is_some_and(|a| a < 0) {
                return Err(bad("a cost cannot be negative"));
            }
        }
        Condition::ResourceAtLeast { resource_id, .. } => uuid(resource_id)?,
        Condition::CardCount { zone, card_type_id, element_id, .. } => {
            if zone.is_empty() {
                return Err(bad("a card count condition needs a zone"));
            }
            for id in [card_type_id, element_id].into_iter().flatten() {
                uuid(id)?;
            }
        }
        Condition::Custom { description, effect_id } => {
            if description.trim().is_empty() {
                return Err(bad("a custom condition needs a description"));
            }
            text(description, MAX_TEXT, "a custom condition's description")?;
            if let Some(e) = effect_id {
                if !crate::extensions::manifest::valid_effect_id(e) {
                    return Err(bad(format!("custom condition effect id \"{e}\" is not a valid effect id")));
                }
            }
        }
    }
    Ok(())
}

/// Check one field value against its definition (structure only).
pub fn check_field_value(f: &FieldDef, v: &Value) -> Result<(), String> {
    let is_id = |x: &Value| x.as_str().is_some_and(|s| uuid::Uuid::parse_str(s).is_ok());
    let one_or_many = |pred: &dyn Fn(&Value) -> bool| -> Result<(), String> {
        match v {
            Value::Array(a) if f.multiple => {
                let distinct: HashSet<String> = a.iter().map(|x| x.to_string()).collect();
                if distinct.len() != a.len() {
                    Err("lists the same value twice".into())
                } else if a.iter().all(pred) {
                    Ok(())
                } else {
                    Err("contains an invalid entry".into())
                }
            }
            Value::Array(_) => Err("expects a single value".into()),
            x if pred(x) => Ok(()),
            _ => Err("has an invalid value".into()),
        }
    };
    match f.kind {
        FieldKind::Text | FieldKind::LongText => {
            let cap = f.max_length.map(|m| m as usize).unwrap_or(if f.kind == FieldKind::Text { MAX_TEXT } else { MAX_LONG_TEXT });
            match v.as_str() {
                Some(s) if s.chars().count() <= cap => Ok(()),
                Some(_) => Err(format!("can be at most {cap} characters")),
                None => Err("expects text".into()),
            }
        }
        FieldKind::Number => {
            let n = v.as_f64().ok_or("expects a number")?;
            if f.min.is_some_and(|m| n < m) || f.max.is_some_and(|m| n > m) {
                return Err(format!(
                    "must be between {} and {}",
                    f.min.map(|x| x.to_string()).unwrap_or("any".into()),
                    f.max.map(|x| x.to_string()).unwrap_or("any".into())
                ));
            }
            Ok(())
        }
        FieldKind::Boolean => v.as_bool().map(|_| ()).ok_or_else(|| "expects yes or no".into()),
        FieldKind::Choice => one_or_many(&|x| x.as_str().is_some_and(|s| f.options.iter().any(|o| o == s)))
            .map_err(|_| format!("must be one of: {}", f.options.join(", "))),
        FieldKind::Tags => match v.as_array() {
            Some(a) if a.len() <= 50 && a.iter().all(|t| t.as_str().is_some_and(|s| !s.trim().is_empty() && s.len() <= 40)) => Ok(()),
            _ => Err("expects a list of up to 50 short tags".into()),
        },
        FieldKind::Image | FieldKind::Rarity => {
            if is_id(v) {
                Ok(())
            } else {
                Err("expects an id".into())
            }
        }
        FieldKind::Element => one_or_many(&is_id),
        FieldKind::Keywords | FieldKind::Requirements => match v.as_array() {
            Some(a) if a.iter().all(is_id) => {
                let set: HashSet<_> = a.iter().filter_map(|x| x.as_str()).collect();
                if set.len() == a.len() {
                    Ok(())
                } else {
                    Err("lists the same item twice".into())
                }
            }
            _ => Err("expects a list of ids".into()),
        },
        FieldKind::Cost => match v.as_object() {
            Some(o) if o.iter().all(|(k, n)| uuid::Uuid::parse_str(k).is_ok() && n.as_i64().is_some_and(|n| n >= 0)) => Ok(()),
            _ => Err("expects whole, non-negative amounts per resource".into()),
        },
        FieldKind::ElementCost => match v.as_object() {
            Some(o)
                if o.iter().all(|(k, n)| (k == ANY_ELEMENT || uuid::Uuid::parse_str(k).is_ok()) && n.as_i64().is_some_and(|n| (0..=99).contains(&n))) =>
            {
                Ok(())
            }
            _ => Err("expects whole amounts from 0 to 99 per element".into()),
        },
    }
}

pub fn rules(r: &GameRules) -> CoreResult<()> {
    if !(1..=8).contains(&r.players) {
        return Err(bad("a game can have 1 to 8 players"));
    }
    let mut ids = HashSet::new();
    let (mut decks, mut hands) = (0, 0);
    for z in &r.zones {
        if !is_slug(&z.id) {
            return Err(bad(format!("zone key \"{}\" must start with a lowercase letter and use only a-z, 0-9 and _", z.id)));
        }
        if !ids.insert(z.id.as_str()) {
            return Err(bad(format!("two zones use the key \"{}\"", z.id)));
        }
        if z.name.trim().is_empty() || z.name.chars().count() > MAX_NAME {
            return Err(bad(format!("zone \"{}\" needs a name of 1 to {MAX_NAME} characters", z.id)));
        }
        match z.role {
            ZoneRole::Deck => decks += 1,
            ZoneRole::Hand => hands += 1,
            _ => {}
        }
    }
    if decks > 1 || hands > 1 {
        return Err(bad("only one zone can be the deck and only one can be the hand"));
    }
    let mut pids = HashSet::new();
    for p in &r.phases {
        if !is_slug(&p.id) {
            return Err(bad(format!("phase key \"{}\" must start with a lowercase letter and use only a-z, 0-9 and _", p.id)));
        }
        if !pids.insert(p.id.as_str()) {
            return Err(bad(format!("two phases use the key \"{}\"", p.id)));
        }
        if p.name.trim().is_empty() || p.name.chars().count() > MAX_NAME {
            return Err(bad(format!("phase \"{}\" needs a name of 1 to {MAX_NAME} characters", p.id)));
        }
        text(&p.description, MAX_TEXT, "a phase description")?;
    }
    if r.setup.starting_hand > 100 || r.turn.draw_per_turn > 100 {
        return Err(bad("starting hand and cards drawn per turn can be at most 100"));
    }
    if let Some(max) = r.deck.max_size {
        if max < r.deck.min_size {
            return Err(bad("the maximum deck size is below the minimum"));
        }
    }
    for w in &r.win_conditions {
        match w {
            WinCondition::ResourceAtOrBelow { resource_id, .. } | WinCondition::ResourceAtOrAbove { resource_id, .. } => uuid(resource_id)?,
            WinCondition::EmptyZoneDraw { zone } if zone.is_empty() => return Err(bad("an empty-zone win condition needs a zone")),
            WinCondition::Custom { description } if description.trim().is_empty() => {
                return Err(bad("a custom win condition needs a description"))
            }
            _ => {}
        }
    }
    for k in r.deck.max_copies_by_rarity.keys() {
        uuid(k)?;
    }
    if r.state_checks.len() > 20 {
        return Err(bad("a game can have at most 20 state checks"));
    }
    for c in &r.state_checks {
        if !is_slug(&c.field) {
            return Err(bad(format!("state check field \"{}\" must be a field key (a-z, 0-9 and _)", c.field)));
        }
        if c.move_to.is_empty() {
            return Err(bad("a state check needs a zone to move cards to"));
        }
        text(&c.description, MAX_TEXT, "a state check description")?;
    }
    Ok(())
}
