//! Structural validation of setup documents, rules and field values.
//! Reference checks (does that element exist?) live in `refs`.

use super::model::*;
use crate::error::{CoreError, CoreResult};
use serde_json::Value;
use std::collections::HashSet;

/// Most formats beside the game's main one.
const MAX_FORMATS: usize = 20;
const MAX_NAME: usize = 60;
const MAX_TEXT: usize = 200;
pub(crate) const MAX_LONG_TEXT: usize = 5000;
const MAX_FIELDS: usize = 100;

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
    uuid::Uuid::parse_str(id)
        .map(|_| ())
        .map_err(|_| bad(format!("\"{id}\" is not a valid id")))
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

/// A color, or one of the game's style: `#rrggbb@id`.
fn style_color(c: &str, what: &str) -> CoreResult<()> {
    match c.split_once('@') {
        Some((own, id)) if is_slug(id) => color(own, what),
        Some(_) => Err(bad(format!(
            "{what}: \"{c}\" is not a color of the game's style"
        ))),
        None => color(c, what),
    }
}

fn style(s: &StylePalette) -> CoreResult<()> {
    if s.colors.len() > MAX_STYLE_COLORS || s.fonts.len() > MAX_STYLE_FONTS {
        return Err(bad(format!(
            "the style can have at most {MAX_STYLE_COLORS} colors and {MAX_STYLE_FONTS} fonts"
        )));
    }
    let mut seen = HashSet::new();
    let mut entry = |id: &str, name: &str, kind: &str| {
        if !is_slug(id) || !seen.insert(format!("{kind} {id}")) {
            return Err(bad(format!(
                "the style's {kind} \"{name}\" has no key of its own"
            )));
        }
        if name.trim().is_empty() {
            return Err(bad(format!("a {kind} of the style needs a name")));
        }
        text(name, MAX_NAME, &format!("a {kind} name"))
    };
    for c in &s.colors {
        entry(&c.id, &c.name, "color")?;
        color(&c.color, &format!("the color \"{}\"", c.name))?;
    }
    for f in &s.fonts {
        entry(&f.id, &f.name, "font")?;
        if let Some(a) = &f.asset_id {
            uuid(a)?;
        }
        if !matches!(f.family.as_str(), "sans" | "serif" | "mono") {
            return Err(bad(format!(
                "the font \"{}\": the built-in font must be sans, serif or mono",
                f.name
            )));
        }
    }
    Ok(())
}

fn rulebook(b: &Rulebook) -> CoreResult<()> {
    text(&b.title, MAX_NAME, "the rulebook's title")?;
    text(&b.intro, MAX_RULEBOOK_TEXT, "the rulebook's introduction")?;
    if b.sections.len() > MAX_RULEBOOK_SECTIONS {
        return Err(bad(format!(
            "a rulebook can have at most {MAX_RULEBOOK_SECTIONS} sections"
        )));
    }
    let mut seen = HashSet::new();
    for s in &b.sections {
        if !is_slug(&s.id) || !seen.insert(&s.id) {
            return Err(bad("a rulebook section has no key of its own"));
        }
        let title = s.title.as_deref().unwrap_or("");
        text(title, MAX_NAME, "a rulebook section's title")?;
        if s.part.is_none() && title.trim().is_empty() {
            return Err(bad("your own rulebook sections need a title"));
        }
        if s.part.as_deref().is_some_and(|p| !is_slug(p)) {
            return Err(bad("a rulebook section names no part of the rules"));
        }
        for t in [&s.text, &s.basis].into_iter().flatten() {
            text(
                t,
                MAX_RULEBOOK_TEXT,
                &format!("the rulebook section \"{title}\""),
            )?;
        }
    }
    let l = &b.look;
    if l.paper
        .as_deref()
        .is_some_and(|p| !matches!(p, "letter" | "a4" | "halfLetter" | "a5"))
    {
        return Err(bad("the rulebook's paper is not a size this app knows"));
    }
    if l.columns.is_some_and(|c| !(1..=2).contains(&c)) {
        return Err(bad("a rulebook has one or two columns"));
    }
    if let Some(c) = &l.accent {
        style_color(c, "the rulebook's color")?;
    }
    if [&l.named_font, &l.named_heading_font]
        .into_iter()
        .flatten()
        .any(|f| !is_slug(f))
    {
        return Err(bad("the rulebook's font is not a font of the game's style"));
    }
    for id in [&l.cover_asset_id, &l.sample_card_id].into_iter().flatten() {
        uuid(id)?;
    }
    Ok(())
}

const MAX_RULEBOOK_SECTIONS: usize = 60;
const MAX_RULEBOOK_TEXT: usize = 20_000;
const MAX_STYLE_COLORS: usize = 60;
const MAX_STYLE_FONTS: usize = 20;

fn text(s: &str, max: usize, what: &str) -> CoreResult<()> {
    if s.chars().count() > max {
        Err(bad(format!("{what} can be at most {max} characters")))
    } else {
        Ok(())
    }
}

fn typed<T: serde::de::DeserializeOwned>(v: &Value, what: &str) -> CoreResult<T> {
    serde_json::from_value(v.clone())
        .map_err(|e| bad(format!("{what} settings are not valid: {e}")))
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
                    return Err(bad(
                        "each element interaction needs a label of 1 to 24 characters",
                    ));
                }
            }
            if d.pool.starting < 0 || d.pool.max.is_some_and(|m| m < d.pool.starting) {
                return Err(bad(
                    "an element pool starts at 0 or more, and its maximum is not below the start",
                ));
            }
            if !d.pool.empty_at_phase.is_empty() && !is_slug(&d.pool.empty_at_phase) {
                return Err(bad("the pool's emptying phase is not a phase key"));
            }
            if let Some(r) = &d.backing_resource_id {
                uuid(r)?;
            }
            let mut d = d;
            d.relations = d
                .relations
                .into_iter()
                .map(|(k, l)| (k, l.trim().to_string()))
                .collect();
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
            text(&d.status_group, 40, "a status group")?;
            keyword_params(&d.parameters)?;
            if let Some(dc) = &d.deck_copies {
                if dc.copies.is_some_and(|c| c > 99) {
                    return Err(bad("a deck can hold at most 99 copies of a card"));
                }
                if let Some(key) = &dc.param {
                    let ok = d.parameters.iter().any(|p| {
                        p.key == *key && p.kind == crate::setup::ability::KeywordParamKind::Number
                    });
                    if !ok {
                        return Err(bad(format!(
                            "copies in a deck: the keyword has no number value \"{key}\""
                        )));
                    }
                }
            }
            if let Some(b) = &d.behavior {
                crate::effects::validate_abilities(
                    b,
                    crate::effects::AbilityHome::Keyword(&d.parameters),
                )
                .map_err(|e| bad(format!("behavior: {e}")))?;
            }
            serde_json::to_value(d)
        }
        SetupKind::Requirement => {
            let d: RequirementData = typed(v, "summoning requirement")?;
            text(&d.description, MAX_LONG_TEXT, "the description")?;
            condition(&d.condition)?;
            serde_json::to_value(d)
        }
        SetupKind::Rarity => {
            let d: RarityData = typed(v, "rarity")?;
            color(&d.color, "rarity color")?;
            if let Some(a) = &d.icon_asset_id {
                uuid(a)?;
            }
            serde_json::to_value(d)
        }
        SetupKind::Template => {
            let d: TemplateData = typed(v, "template")?;
            template(&d)?;
            serde_json::to_value(d)
        }
        SetupKind::VisualEffect => {
            let d: VisualEffectData = typed(v, "visual effect")?;
            validate_effect(&d).map_err(bad)?;
            for l in &d.layers {
                if let Some(a) = &l.image_asset_id {
                    uuid(a)?;
                }
            }
            serde_json::to_value(d)
        }
        SetupKind::CardSet => {
            let d: CardSetData = typed(v, "set")?;
            color(&d.color, "set color")?;
            text(&d.description, MAX_LONG_TEXT, "the description")?;
            if d.code.chars().count() > 8 {
                return Err(bad("a set code can be at most 8 characters"));
            }
            if let Some(a) = &d.icon_asset_id {
                uuid(a)?;
            }
            serde_json::to_value(d)
        }
        SetupKind::AiOpponent => {
            let d: AiOpponentData = typed(v, "computer opponent")?;
            super::opponents::validate(&d).map_err(bad)?;
            if let Some(a) = &d.icon_asset_id {
                uuid(a)?;
            }
            serde_json::to_value(d)
        }
        SetupKind::Scenario => {
            let d: ScenarioData = typed(v, "scenario")?;
            super::scenario::validate(&d).map_err(bad)?;
            for p in &d.players {
                if let Some(id) = &p.deck_id {
                    uuid(id)?;
                }
            }
            serde_json::to_value(d)
        }
    };
    out.map_err(|e| CoreError::Other(e.to_string()))
}

const MAX_COMPONENTS: usize = 300;
/// Longest text allowed between tags on a card face.
const MAX_TAG_SEPARATOR: usize = 12;
const MAX_CANVAS: u32 = 4000;
const MIN_CANVAS: u32 = 100;

fn paint(p: &Paint, what: &str) -> CoreResult<()> {
    match p {
        Paint::Fixed { color: c } => style_color(c, what),
        Paint::Element { fallback, field } | Paint::Elements { fallback, field } => {
            if let Some(f) = field {
                if !is_slug(f) {
                    return Err(bad(format!("{what}: \"{f}\" is not a field key")));
                }
            }
            style_color(fallback, what)
        }
        Paint::Rarity { fallback } | Paint::CardType { fallback } | Paint::Tags { fallback } => {
            style_color(fallback, what)
        }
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
    !s.is_empty()
        && s.len() <= 40
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn template(d: &TemplateData) -> CoreResult<()> {
    text(&d.description, MAX_LONG_TEXT, "the description")?;
    if !(MIN_CANVAS..=MAX_CANVAS).contains(&d.width)
        || !(MIN_CANVAS..=MAX_CANVAS).contains(&d.height)
    {
        return Err(bad(format!(
            "card width and height must be between {MIN_CANVAS} and {MAX_CANVAS}"
        )));
    }
    number(
        d.corner_radius,
        0.0,
        (d.width.min(d.height) / 2) as f64,
        "the corner radius",
    )?;
    if let Some(p) = &d.background {
        paint(p, "background")?;
    }
    if let Some(sep) = &d.tag_separator {
        text(sep, MAX_TAG_SEPARATOR, "the tag separator")?;
    }
    if d.components.len() > MAX_COMPONENTS {
        return Err(bad(format!(
            "a template can have at most {MAX_COMPONENTS} components"
        )));
    }
    let mut ids = HashSet::new();
    let limit = (MAX_CANVAS * 2) as f64;
    for c in &d.components {
        if !component_id(&c.id) {
            return Err(bad(format!(
                "component key \"{}\" may only use letters, digits, _ and - (up to 40)",
                c.id
            )));
        }
        if !ids.insert(c.id.as_str()) {
            return Err(bad(format!("two components use the key \"{}\"", c.id)));
        }
        if let Some(g) = &c.group {
            if !component_id(g) {
                return Err(bad(format!(
                    "group key \"{g}\" may only use letters, digits, _ and - (up to 40)"
                )));
            }
        }
        let what = if c.name.is_empty() {
            c.id.clone()
        } else {
            c.name.clone()
        };
        if c.name.chars().count() > MAX_NAME {
            return Err(bad(format!(
                "component names can be at most {MAX_NAME} characters"
            )));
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
        for p in [&c.fill, &c.stroke, &c.font.color, &c.font.outline]
            .into_iter()
            .flatten()
        {
            paint(p, &what)?;
        }
        if let Some(g) = &c.gradient {
            if g.stops.len() + 1 > MAX_PAINT_COLORS {
                return Err(bad(format!(
                    "{what}: a gradient can have at most {MAX_PAINT_COLORS} colors"
                )));
            }
            for p in g.stops.iter().chain(&g.to) {
                paint(p, &what)?;
            }
            number(g.angle, -360.0, 360.0, &format!("{what}: gradient angle"))?;
        }
        for sh in [&c.shadow, &c.font.shadow].into_iter().flatten() {
            shadow(sh, &what)?;
        }
        number(
            c.font.outline_width,
            0.0,
            50.0,
            &format!("{what}: text outline width"),
        )?;
        number(
            c.font.letter_spacing,
            -50.0,
            200.0,
            &format!("{what}: letter spacing"),
        )?;
        text(&c.text, MAX_LONG_TEXT, &format!("{what}: text"))?;
        let f = &c.font;
        if !matches!(f.family.as_str(), "sans" | "serif" | "mono") {
            return Err(bad(format!(
                "{what}: built-in font must be sans, serif or mono"
            )));
        }
        number(f.size, 1.0, 1000.0, &format!("{what}: text size"))?;
        number(
            f.min_size,
            1.0,
            f.size.max(1.0),
            &format!("{what}: smallest text size"),
        )?;
        number(f.line_height, 0.5, 4.0, &format!("{what}: line height"))?;
        if !(100..=900).contains(&f.weight) {
            return Err(bad(format!(
                "{what}: font weight must be between 100 and 900"
            )));
        }
        for a in [&f.asset_id, &c.image_asset_id, &c.shape_asset_id]
            .into_iter()
            .flatten()
        {
            uuid(a)?;
        }
        if f.named_font.as_deref().is_some_and(|id| !is_slug(id)) {
            return Err(bad(format!("{what}: not a font of the game's style")));
        }
        for k in [&c.image_field, &c.field].into_iter().flatten() {
            if !is_slug(k) {
                return Err(bad(format!("{what}: \"{k}\" is not a field key")));
            }
        }
        crop(&c.crop, &what)?;
        if let Some(s) = &c.symbols {
            if !(1..=MAX_SYMBOLS).contains(&s.max) {
                return Err(bad(format!(
                    "{what}: the most symbols must be between 1 and {MAX_SYMBOLS}"
                )));
            }
            number(s.gap, 0.0, 2.0, &format!("{what}: space between symbols"))?;
            if let Some(p) = &s.empty {
                paint(p, &what)?;
            }
        }
        number(c.font.curve, -180.0, 180.0, &format!("{what}: curve"))?;
        number(c.soft_edge, 0.0, 1000.0, &format!("{what}: soft edge"))?;
        if let Some(g) = &c.grow {
            number(g.min, 0.0, limit, &format!("{what}: lowest height"))?;
            number(
                g.max,
                g.min.max(1.0),
                limit,
                &format!("{what}: highest height"),
            )?;
            if g.others.len() > MAX_COMPONENTS {
                return Err(bad(format!("{what}: too many components make room")));
            }
        }
        if c.show_when.len() > 10 {
            return Err(bad(format!("{what}: at most 10 show rules")));
        }
        for r in &c.show_when {
            if r.field != "name" && !is_slug(&r.field) {
                return Err(bad(format!(
                    "{what}: show rule field \"{}\" is not a field key",
                    r.field
                )));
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
    crate::effects::validate_abilities(&d.abilities, crate::effects::AbilityHome::Card)
        .map_err(|e| bad(format!("innate abilities: {e}")))?;
    if d.keywords.len() > 50 {
        return Err(bad("a card type can have at most 50 innate keywords"));
    }
    let entries = d.keywords.iter().flat_map(keyword_entries).count();
    if entries != d.keywords.len() {
        return Err(bad("an innate keyword is not a keyword id"));
    }
    for (id, _) in d.keywords.iter().flat_map(keyword_entries) {
        uuid(&id)?;
    }
    validate_type_visuals(&d.visuals).map_err(bad)?;
    for (_, slot) in d.visuals.slots() {
        if let Some(e) = &slot.effect {
            uuid(e)?;
        }
    }
    if d.restrictions.max_plays_per_turn.is_some_and(|n| n > 99) {
        return Err(bad("plays per turn can be at most 99"));
    }
    if d.fields.len() > MAX_FIELDS {
        return Err(bad(format!(
            "a card type can have at most {MAX_FIELDS} fields"
        )));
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
            return Err(bad(format!(
                "\"{}\" is reserved and cannot be a field key",
                f.id
            )));
        }
        if !ids.insert(f.id.as_str()) {
            return Err(bad(format!("two fields use the key \"{}\"", f.id)));
        }
        if f.label.trim().is_empty() || f.label.chars().count() > MAX_NAME {
            return Err(bad(format!(
                "field \"{}\" needs a label of 1 to {MAX_NAME} characters",
                f.id
            )));
        }
        if f.kind == FieldKind::Choice {
            if f.options.is_empty() {
                return Err(bad(format!(
                    "choice field \"{}\" needs at least one option",
                    f.label
                )));
            }
            let mut seen = HashSet::new();
            for o in &f.options {
                if o.trim().is_empty() || !seen.insert(o.trim()) {
                    return Err(bad(format!(
                        "choice field \"{}\" has an empty or repeated option",
                        f.label
                    )));
                }
            }
        } else if !f.options.is_empty() {
            return Err(bad(format!(
                "only choice fields have options (field \"{}\")",
                f.label
            )));
        }
        if f.multiple && !matches!(f.kind, FieldKind::Choice | FieldKind::Element) {
            return Err(bad(format!(
                "only choice and element fields can hold several values (field \"{}\")",
                f.label
            )));
        }
        if f.max_length.is_some() || f.recommended_length.is_some() {
            let cap = match f.kind {
                FieldKind::Text => MAX_TEXT,
                FieldKind::LongText => MAX_LONG_TEXT,
                _ => {
                    return Err(bad(format!(
                        "only text fields have a length limit (field \"{}\")",
                        f.label
                    )))
                }
            } as u32;
            for n in [f.max_length, f.recommended_length].into_iter().flatten() {
                if n == 0 || n > cap {
                    return Err(bad(format!(
                        "field \"{}\": lengths must be between 1 and {cap}",
                        f.label
                    )));
                }
            }
            if let (Some(m), Some(r)) = (f.max_length, f.recommended_length) {
                if r > m {
                    return Err(bad(format!(
                        "field \"{}\": the recommended length is above the maximum",
                        f.label
                    )));
                }
            }
        }
        if (f.min.is_some() || f.max.is_some()) && f.kind != FieldKind::Number {
            return Err(bad(format!(
                "only number fields have a minimum and maximum (field \"{}\")",
                f.label
            )));
        }
        if let (Some(a), Some(b)) = (f.min, f.max) {
            if a > b {
                return Err(bad(format!(
                    "field \"{}\": the minimum is above the maximum",
                    f.label
                )));
            }
        }
        if let Some(def) = &f.default {
            check_field_value(f, def)
                .map_err(|e| bad(format!("default of field \"{}\": {e}", f.label)))?;
        }
    }
    let mut zones = HashSet::new();
    for z in &d.restrictions.play_zones {
        if !zones.insert(z) {
            return Err(bad("a play zone is listed twice"));
        }
    }
    if let Some(p) = &d.element_payment {
        element_payment(p, "element payment")?;
    }
    if let Some(z) = &d.after_play {
        if !is_slug(z) {
            return Err(bad(format!("\"{z}\" is not a zone key")));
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

fn condition(c: &Condition) -> CoreResult<()> {
    crate::effects::check_requirement_condition(c).map_err(bad)
}

fn element_payment(p: &ElementPayment, what: &str) -> CoreResult<()> {
    let zone = |z: &str| -> CoreResult<()> {
        if is_slug(z) {
            Ok(())
        } else {
            Err(bad(format!("{what}: \"{z}\" is not a zone key")))
        }
    };
    match p {
        ElementPayment::Pool { .. } => Ok(()),
        ElementPayment::Sacrifice {
            from_zone,
            to_zone,
            by_field,
        } => {
            zone(from_zone)?;
            zone(to_zone)?;
            if let Some(f) = by_field {
                if !is_slug(f) {
                    return Err(bad(format!("{what}: \"{f}\" is not a field key")));
                }
            }
            Ok(())
        }
        ElementPayment::Attached { to_zone, .. } => to_zone.as_deref().map(zone).unwrap_or(Ok(())),
        ElementPayment::CountOnly { zone: z } => zone(z),
        ElementPayment::Custom {
            description,
            effect_id,
            ..
        } => {
            if description.trim().is_empty() {
                return Err(bad(format!("{what}: a custom payment needs a description")));
            }
            text(description, MAX_TEXT, "a custom payment description")?;
            if let Some(e) = effect_id {
                if !crate::extensions::manifest::valid_effect_id(e) {
                    return Err(bad(format!("{what}: \"{e}\" is not a valid effect id")));
                }
            }
            Ok(())
        }
    }
}

fn keyword_params(params: &[KeywordParam]) -> CoreResult<()> {
    if params.len() > 10 {
        return Err(bad("a keyword can have at most 10 parameters"));
    }
    let mut keys = HashSet::new();
    for p in params {
        if !is_slug(&p.key) {
            return Err(bad(format!(
                "keyword parameter \"{}\" must use a-z, 0-9 and _",
                p.key
            )));
        }
        if !keys.insert(p.key.as_str()) {
            return Err(bad(format!(
                "two keyword parameters use the key \"{}\"",
                p.key
            )));
        }
        if p.label.chars().count() > MAX_NAME {
            return Err(bad(
                "a keyword parameter label can be at most 60 characters",
            ));
        }
        if p.kind == KeywordParamKind::Choice && p.options.is_empty() {
            return Err(bad(format!("choice parameter \"{}\" needs options", p.key)));
        }
        if let Some(d) = &p.default {
            keyword_param_value(p, d)
                .map_err(|e| bad(format!("default of parameter \"{}\": {e}", p.key)))?;
        }
    }
    Ok(())
}

/// Check one keyword parameter value.
pub fn keyword_param_value(p: &KeywordParam, v: &Value) -> Result<(), String> {
    match p.kind {
        KeywordParamKind::Number => {
            let n = v.as_i64().ok_or("expects a whole number")?;
            if p.min.is_some_and(|m| n < m) || p.max.is_some_and(|m| n > m) {
                return Err("is out of range".into());
            }
            Ok(())
        }
        KeywordParamKind::Text => match v.as_str() {
            Some(s) if s.chars().count() <= MAX_TEXT => Ok(()),
            _ => Err("expects short text".into()),
        },
        KeywordParamKind::Choice => match v.as_str() {
            Some(s) if p.options.iter().any(|o| o == s) => Ok(()),
            _ => Err(format!("must be one of: {}", p.options.join(", "))),
        },
        KeywordParamKind::Element | KeywordParamKind::Resource | KeywordParamKind::CardType => {
            match v.as_str() {
                Some(s) if uuid::Uuid::parse_str(s).is_ok() => Ok(()),
                _ => Err("expects an id".into()),
            }
        }
    }
}

/// Check an X rule's structure (references are checked with the other refs).
pub fn check_x_rule(r: &XRule) -> Result<(), String> {
    let lo = r.min.unwrap_or(0);
    if !(0..=MAX_X).contains(&lo) || r.max.is_some_and(|m| !(0..=MAX_X).contains(&m) || m < lo) {
        return Err(format!(
            "X must be between 0 and {MAX_X}, and its largest value at least its smallest"
        ));
    }
    match r.source {
        XSource::Choose | XSource::Count => Ok(()),
        XSource::Resource if r.resource_id.is_none() => {
            Err("X counted from a resource needs a resource".into())
        }
        XSource::Pool if r.element_id.is_none() => {
            Err("X counted from an element pool needs an element".into())
        }
        _ => Ok(()),
    }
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
            let cap = f
                .max_length
                .map(|m| m as usize)
                .unwrap_or(if f.kind == FieldKind::Text {
                    MAX_TEXT
                } else {
                    MAX_LONG_TEXT
                });
            match v.as_str() {
                Some(s) if s.chars().count() <= cap => Ok(()),
                Some(_) => Err(format!("can be at most {cap} characters")),
                None => Err("expects text".into()),
            }
        }
        FieldKind::Number => {
            if is_x(v) {
                return Ok(());
            }
            let n = v.as_f64().ok_or("expects a number or X")?;
            if f.min.is_some_and(|m| n < m) || f.max.is_some_and(|m| n > m) {
                return Err(format!(
                    "must be between {} and {}",
                    f.min.map(|x| x.to_string()).unwrap_or("any".into()),
                    f.max.map(|x| x.to_string()).unwrap_or("any".into())
                ));
            }
            Ok(())
        }
        FieldKind::Boolean => v
            .as_bool()
            .map(|_| ())
            .ok_or_else(|| "expects yes or no".into()),
        FieldKind::Choice => {
            one_or_many(&|x| x.as_str().is_some_and(|s| f.options.iter().any(|o| o == s)))
                .map_err(|_| format!("must be one of: {}", f.options.join(", ")))
        }
        FieldKind::Tags => match v.as_array() {
            Some(a)
                if a.len() <= 50
                    && a.iter().all(|t| {
                        t.as_str()
                            .is_some_and(|s| !s.trim().is_empty() && s.len() <= 40)
                    }) =>
            {
                Ok(())
            }
            _ => Err("expects a list of up to 50 short tags".into()),
        },
        FieldKind::Image | FieldKind::Rarity | FieldKind::CardSet => {
            if is_id(v) {
                Ok(())
            } else {
                Err("expects an id".into())
            }
        }
        FieldKind::Element => one_or_many(&is_id),
        FieldKind::Abilities => {
            let list: Vec<Ability> = serde_json::from_value(v.clone())
                .map_err(|e| format!("has an invalid ability: {e}"))?;
            crate::effects::validate_abilities(&list, crate::effects::AbilityHome::Card)
        }
        FieldKind::Keywords => {
            let Some(a) = v.as_array() else {
                return Err("expects a list of keywords".into());
            };
            let entries = keyword_entries(v);
            if entries.len() != a.len()
                || entries
                    .iter()
                    .any(|(id, values)| !is_id(&Value::String(id.clone())) || values.len() > 10)
            {
                return Err("expects a list of keyword ids, each optionally with values".into());
            }
            let set: HashSet<_> = entries.iter().map(|(id, _)| id.as_str()).collect();
            if set.len() == entries.len() {
                Ok(())
            } else {
                Err("lists the same item twice".into())
            }
        }
        FieldKind::Requirements => match v.as_array() {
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
            Some(o)
                if o.iter().all(|(k, n)| {
                    uuid::Uuid::parse_str(k).is_ok()
                        && (is_x(n) || n.as_i64().is_some_and(|n| n >= 0))
                }) =>
            {
                Ok(())
            }
            _ => Err("expects whole, non-negative amounts (or X) per resource".into()),
        },
        FieldKind::ElementCost => match v.as_object() {
            Some(o)
                if o.iter().all(|(k, n)| {
                    (k == ANY_ELEMENT || uuid::Uuid::parse_str(k).is_ok())
                        && (is_x(n) || n.as_i64().is_some_and(|n| (0..=99).contains(&n)))
                }) =>
            {
                Ok(())
            }
            _ => Err("expects whole amounts from 0 to 99 (or X) per element".into()),
        },
        FieldKind::XValue => {
            let rule: XRule = serde_json::from_value(v.clone())
                .map_err(|e| format!("has an invalid X rule: {e}"))?;
            check_x_rule(&rule)
        }
    }
}

fn table_box(b: &TableBox, what: &str) -> CoreResult<()> {
    let ok = [b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite())
        && (-50.0..=150.0).contains(&b.x)
        && (-50.0..=150.0).contains(&b.y)
        && b.w > 0.0
        && b.h > 0.0
        && b.w <= 200.0
        && b.h <= 200.0;
    if ok {
        Ok(())
    } else {
        Err(bad(format!(
            "{what}: the box is outside the table or has no size"
        )))
    }
}

fn table_layers(layers: &[TableLayer]) -> CoreResult<()> {
    if layers.len() > 200 {
        return Err(bad("the table can have at most 200 layers"));
    }
    let mut ids = HashSet::new();
    for l in layers {
        let what = format!(
            "table layer \"{}\"",
            if l.name.is_empty() { &l.id } else { &l.name }
        );
        if l.id.is_empty() || l.id.len() > 40 || !ids.insert(l.id.as_str()) {
            return Err(bad(format!(
                "{what}: needs a unique id of 1 to 40 characters"
            )));
        }
        text(&l.name, MAX_NAME, &format!("{what} name"))?;
        table_box(&l.area, &what)?;
        if !(l.opacity.is_finite() && (0.0..=1.0).contains(&l.opacity)) {
            return Err(bad(format!("{what}: opacity must be 0 to 1")));
        }
        if !(l.rotation.is_finite() && (-360.0..=360.0).contains(&l.rotation)) {
            return Err(bad(format!("{what}: rotation must be -360 to 360 degrees")));
        }
        match &l.kind {
            LayerKind::Image { asset_id, .. } => {
                if asset_id.is_empty() {
                    return Err(bad(format!("{what}: choose an image")));
                }
            }
            LayerKind::Text {
                text: t,
                size,
                color: c,
                ..
            } => {
                text(t, 500, &format!("{what} text"))?;
                if !(size.is_finite() && (0.5..=50.0).contains(size)) {
                    return Err(bad(format!("{what}: text size must be 0.5 to 50")));
                }
                if let Some(c) = c {
                    style_color(c, &format!("{what} color"))?;
                }
            }
            LayerKind::Shape {
                fill,
                border,
                radius,
                ..
            } => {
                for c in [fill, border].into_iter().flatten() {
                    style_color(c, &format!("{what} color"))?;
                }
                if !(radius.is_finite() && (0.0..=50.0).contains(radius)) {
                    return Err(bad(format!("{what}: corner rounding must be 0 to 50")));
                }
            }
        }
    }
    Ok(())
}

fn table(t: &TableLayout, r: &GameRules) -> CoreResult<()> {
    if t.zones.len() > 64 {
        return Err(bad("the table can lay out at most 64 zones"));
    }
    let zone_name = |id: &String| {
        r.zones
            .iter()
            .find(|x| &x.id == id)
            .map_or(id.clone(), |x| x.name.clone())
    };
    for (id, z) in &t.zones {
        let what = format!("table zone \"{}\"", zone_name(id));
        if let Some(b) = &z.area_box {
            table_box(b, &what)?;
        }
        if let Some(b) = &z.opponent_box {
            table_box(b, &what)?;
        }
        if let Some(c) = z.card_size {
            if !(c.is_finite() && (2.0..=60.0).contains(&c)) {
                return Err(bad(format!(
                    "{what}: card size must be 2 to 60 percent of the table"
                )));
            }
        }
        if let Some(l) = &z.label {
            text(l, MAX_NAME, &format!("{what} label"))?;
        }
        for c in [&z.frame.fill, &z.frame.border].into_iter().flatten() {
            style_color(c, &format!("{what} frame color"))?;
        }
        if let Some(rad) = z.frame.radius {
            if !(rad.is_finite() && (0.0..=200.0).contains(&rad)) {
                return Err(bad(format!("{what}: corner rounding must be 0 to 200")));
            }
        }
        if let Some(sl) = z.frame.image_slice {
            if !(sl.is_finite() && (1.0..=50.0).contains(&sl)) {
                return Err(bad(format!(
                    "{what}: the frame image's edge must be 1 to 50 percent"
                )));
            }
        }
        if let Some(o) = z.frame.opacity {
            if !(o.is_finite() && (0.0..=1.0).contains(&o)) {
                return Err(bad(format!("{what}: opacity must be 0 to 1")));
            }
        }
        if let Some(sp) = z.spread {
            if !(sp.is_finite() && (0.0..=120.0).contains(&sp)) {
                return Err(bad(format!(
                    "{what}: the hand's spread must be 0 to 120 degrees"
                )));
            }
        }
        if let Some(slot) = &z.draw_effect {
            crate::setup::visuals::validate_slot(slot, &format!("{what} draw effect"))
                .map_err(bad)?;
        }
    }
    if let Some(h) = &t.hover_zoom {
        if !(h.delay.is_finite() && (0.0..=10.0).contains(&h.delay)) {
            return Err(bad("enlarge on hover: the delay must be 0 to 10 seconds"));
        }
        if !(h.size.is_finite() && (20.0..=95.0).contains(&h.size)) {
            return Err(bad(
                "enlarge on hover: the size must be 20 to 95 percent of the window",
            ));
        }
    }
    if t.amounts.len() > 200 {
        return Err(bad("the table can style at most 200 amounts"));
    }
    for (id, a) in &t.amounts {
        if id.is_empty() || id.len() > 100 {
            return Err(bad("an amount's look names no resource or element"));
        }
        if let Some(c) = &a.color {
            style_color(c, "amount color")?;
        }
        if let Some(m) = a.max {
            if !(1..=1000).contains(&m) {
                return Err(bad("an amount's full bar must be 1 to 1000"));
            }
        }
    }
    table_layers(&t.layers)?;
    table_layers(&t.realms.layers)?;
    if t.realms.zones.len() > 64 {
        return Err(bad("the table can lay out at most 64 zones"));
    }
    for (id, p) in &t.realms.zones {
        for b in [&p.area_box, &p.opponent_box].into_iter().flatten() {
            table_box(b, &format!("table zone \"{}\"", zone_name(id)))?;
        }
    }
    for b in t.realms.parts.values() {
        table_box(b, "a part of the table")?;
    }
    if let Some(b) = &t.player_info {
        table_box(b, "player info")?;
    }
    Ok(())
}

/// A table look of the front end: the same checks as `rules.table`.
fn table_look(t: &TableLayout, r: &GameRules) -> CoreResult<()> {
    table_theme(&t.theme)?;
    table(t, r)
}

fn front_end(r: &GameRules) -> CoreResult<()> {
    let color_check = |c: &str, what: &str| style_color(c, what).map_err(|e| e.to_string());
    let table_check = |t: &TableLayout, what: &str| {
        table_look(t, r).map_err(|e| match e {
            CoreError::Validation(m) => format!("{what}: {m}"),
            other => format!("{what}: {other}"),
        })
    };
    let check =
        |f: &super::frontend::FrontEnd| super::frontend::validate(f, &color_check, &table_check);
    check(&r.front_end).map_err(bad)?;
    super::campaigns::check(r, &check, &color_check).map_err(bad)?;
    super::live::check(r).map_err(bad)
}

fn table_theme(t: &TableTheme) -> CoreResult<()> {
    for (c, what) in [
        (&t.background_color, "table background color"),
        (&t.mat_color, "table playmat color"),
        (&t.zone_color, "table zone color"),
        (&t.zone_border_color, "table zone outline color"),
        (&t.text_color, "table text color"),
        (&t.accent_color, "table highlight color"),
        (&t.bar_color, "turn bar color"),
        (&t.button_color, "table button color"),
        (&t.button_text_color, "table button text color"),
        (&t.info_color, "player info color"),
        (&t.hand_color, "hand backdrop color"),
    ] {
        if let Some(c) = c {
            style_color(c, what)?;
        }
    }
    if t.named_font.as_deref().is_some_and(|id| !is_slug(id)) {
        return Err(bad("the table font is not a font of the game's style"));
    }
    if let Some(f) = &t.font_family {
        text(f, 60, "table font")?;
        if f.chars()
            .any(|c| matches!(c, ';' | '{' | '}' | '"' | '\\' | '<' | '>'))
        {
            return Err(bad("table font: use only the font's name"));
        }
    }
    if let Some(scene) = &t.background_scene {
        let b = super::hub::Backing {
            scene: scene.clone(),
            ..Default::default()
        };
        super::hub::check_backing(&b, "table background").map_err(CoreError::Validation)?;
    }
    Ok(())
}

/// The game's formats: names, keys, and each one's rules as a whole.
fn formats(r: &GameRules) -> CoreResult<()> {
    if r.formats.len() > MAX_FORMATS {
        return Err(bad(format!(
            "a game can have at most {MAX_FORMATS} formats"
        )));
    }
    if r.main_format.chars().count() > MAX_NAME {
        return Err(bad(format!(
            "the main format's name can be at most {MAX_NAME} characters"
        )));
    }
    let (mut ids, mut names) = (HashSet::new(), HashSet::new());
    names.insert(r.main_format_name().to_lowercase());
    for f in &r.formats {
        if !is_slug(&f.id) || !ids.insert(f.id.as_str()) {
            return Err(bad(format!("format \"{}\" needs a key of its own", f.name)));
        }
        let name = f.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(bad(format!(
                "every format needs a name of 1 to {MAX_NAME} characters"
            )));
        }
        if !names.insert(name.to_lowercase()) {
            return Err(bad(format!("two formats are called \"{name}\"")));
        }
        text(&f.description, MAX_TEXT, "a format description")?;
        // The whole game as this format plays it must make sense.
        let mut own = GameRules {
            formats: vec![f.clone()],
            ..r.clone()
        };
        own.use_format(Some(&f.id))?;
        own.formats.clear();
        rules(&own).map_err(|e| match e {
            CoreError::Validation(m) => bad(format!("format \"{name}\": {m}")),
            e => e,
        })?;
    }
    Ok(())
}

fn shared_abilities(list: &[Ability]) -> CoreResult<()> {
    if list.len() > super::linked::MAX_SHARED {
        return Err(bad(format!(
            "a game can have at most {} shared abilities",
            super::linked::MAX_SHARED
        )));
    }
    let mut ids = HashSet::new();
    for a in list {
        if !ids.insert(a.id.as_str()) {
            return Err(bad(format!("two shared abilities use the id {}", a.id)));
        }
        if a.name.trim().is_empty() {
            return Err(bad("a shared ability needs a name"));
        }
        if a.link.is_some() {
            return Err(bad(format!(
                "the shared ability \"{}\" cannot be a copy of another one",
                a.name
            )));
        }
        crate::effects::validate_ability(a, crate::effects::AbilityHome::Card)
            .map_err(|e| bad(format!("shared ability \"{}\": {e}", a.name)))?;
    }
    Ok(())
}

pub fn rules(r: &GameRules) -> CoreResult<()> {
    table_theme(&r.table.theme)?;
    table(&r.table, r)?;
    shared_abilities(&r.shared_abilities)?;
    super::states::validate(&r.states).map_err(bad)?;
    super::markets::validate(&r.markets, &r.zones).map_err(bad)?;
    super::board::validate(r.board.as_ref(), &r.zones).map_err(bad)?;
    super::secret::validate(&r.phases).map_err(bad)?;
    super::teams::validate(r.teams.as_ref(), r.players).map_err(bad)?;
    super::combat::validate(r.combat.system.as_ref(), r.board.as_ref()).map_err(bad)?;
    if r.resource_modes.len() > 200 {
        return Err(bad("the rules can set at most 200 resources' modes"));
    }
    if r.resource_modes
        .keys()
        .any(|id| id.is_empty() || id.len() > 100)
    {
        return Err(bad("a resource mode names no resource"));
    }
    front_end(r)?;
    if !(1..=8).contains(&r.players) {
        return Err(bad("a game can have 1 to 8 players"));
    }
    let mut ids = HashSet::new();
    let (mut decks, mut hands) = (0, 0);
    for z in &r.zones {
        if !is_slug(&z.id) {
            return Err(bad(format!(
                "zone key \"{}\" must start with a lowercase letter and use only a-z, 0-9 and _",
                z.id
            )));
        }
        if !ids.insert(z.id.as_str()) {
            return Err(bad(format!("two zones use the key \"{}\"", z.id)));
        }
        if z.name.trim().is_empty() || z.name.chars().count() > MAX_NAME {
            return Err(bad(format!(
                "zone \"{}\" needs a name of 1 to {MAX_NAME} characters",
                z.id
            )));
        }
        match z.role {
            ZoneRole::Deck => decks += 1,
            ZoneRole::Hand => hands += 1,
            _ => {}
        }
    }
    if decks > 1 || hands > 1 {
        return Err(bad(
            "only one zone can be the deck and only one can be the hand",
        ));
    }
    let mut pids = HashSet::new();
    for p in &r.phases {
        if !is_slug(&p.id) {
            return Err(bad(format!(
                "phase key \"{}\" must start with a lowercase letter and use only a-z, 0-9 and _",
                p.id
            )));
        }
        if !pids.insert(p.id.as_str()) {
            return Err(bad(format!("two phases use the key \"{}\"", p.id)));
        }
        if p.name.trim().is_empty() || p.name.chars().count() > MAX_NAME {
            return Err(bad(format!(
                "phase \"{}\" needs a name of 1 to {MAX_NAME} characters",
                p.id
            )));
        }
        text(&p.description, MAX_TEXT, "a phase description")?;
    }
    if r.setup.starting_hand > 100 || r.turn.draw_per_turn > 100 {
        return Err(bad(
            "starting hand and cards drawn per turn can be at most 100",
        ));
    }
    if r.turn.decision_seconds > super::model::MAX_DECISION_SECONDS {
        return Err(bad(format!(
            "the decision timer can be at most {} seconds",
            super::model::MAX_DECISION_SECONDS
        )));
    }
    if let Some(max) = r.deck.max_size {
        if max < r.deck.min_size {
            return Err(bad("the maximum deck size is below the minimum"));
        }
    }
    for w in &r.win_conditions {
        match w {
            WinCondition::ResourceAtOrBelow { resource_id, .. }
            | WinCondition::ResourceAtOrAbove { resource_id, .. } => uuid(resource_id)?,
            WinCondition::EmptyZoneDraw { zone } if zone.is_empty() => {
                return Err(bad("an empty-zone win condition needs a zone"))
            }
            WinCondition::Custom { description } if description.trim().is_empty() => {
                return Err(bad("a custom win condition needs a description"))
            }
            WinCondition::Condition {
                condition,
                description,
                ..
            } => {
                crate::effects::check_match_condition(condition)
                    .map_err(|e| bad(format!("win condition: {e}")))?;
                text(description, MAX_TEXT, "a win condition description")?;
            }
            WinCondition::TurnLimit { turns, resource_id } => {
                if !(1..=1000).contains(turns) {
                    return Err(bad("a turn limit must be 1 to 1000 turns"));
                }
                if let Some(r) = resource_id {
                    uuid(r)?;
                }
            }
            _ => {}
        }
    }
    if r.win_conditions.len() > 20 {
        return Err(bad("a game can have at most 20 win conditions"));
    }
    for p in &r.phases {
        if p.skip_first_turn.is_some() && r.phases.len() < 2 {
            return Err(bad(format!(
                "phase \"{}\" cannot be skipped on the first turn: the turn has no other phase",
                p.name
            )));
        }
    }
    if r.phases.len() > 1 && r.phases.iter().all(|p| p.skip_first_turn.is_some()) {
        return Err(bad("at least one phase must happen on the first turn"));
    }
    let s = &r.setup;
    if let Some(m) = &s.mulligan {
        if !(1..=10).contains(&m.max) {
            return Err(bad("players may take 1 to 10 mulligans"));
        }
        if m.fewer_each_time > 10 {
            return Err(bad("a mulligan can draw at most 10 cards fewer"));
        }
    }
    if s.later_player_cards > 20 {
        return Err(bad("players going later can get at most 20 extra cards"));
    }
    for (id, n) in &s.later_player_resources {
        uuid(id)?;
        if n.abs() > 1_000_000 {
            return Err(bad("a starting resource bonus is too large"));
        }
    }
    if s.opening_deals.len() > 10 {
        return Err(bad(
            "a game can deal cards to at most 10 zones before the first turn",
        ));
    }
    for d in &s.opening_deals {
        if !is_slug(&d.zone) {
            return Err(bad("each opening deal needs a zone"));
        }
        if !(1..=100).contains(&d.count) {
            return Err(bad("an opening deal moves 1 to 100 cards"));
        }
        match r.zones.iter().find(|z| z.id == d.zone) {
            Some(z) if matches!(z.role, ZoneRole::Deck | ZoneRole::Hand) => {
                return Err(bad(format!(
                    "cards cannot be dealt to \"{}\": it is the deck or the hand (use the starting hand instead)",
                    z.name
                )))
            }
            _ => {}
        }
    }
    let t = &r.terms;
    for (w, what) in [
        (&t.tapped, "the word for tapped"),
        (&t.untapped, "the word for untapped"),
        (&t.face_down, "the word for face down"),
        (&t.face_up, "the word for face up"),
        (&t.card_set, "the word for a set"),
        (&t.colorless, "the word for colorless"),
    ] {
        if w.chars().count() > 24 {
            return Err(bad(format!("{what} can be at most 24 characters")));
        }
    }
    for k in r.deck.max_copies_by_rarity.keys() {
        uuid(k)?;
    }
    for e in &r.deck.allowed_elements {
        uuid(e)?;
    }
    if r.deck.custom.len() > 30 {
        return Err(bad("a game can have at most 30 deck rules"));
    }
    for d in &r.deck.custom {
        deck_rule(d).map_err(bad)?;
    }
    if let Some(sd) = &r.deck.secondary {
        for (label, what) in [(&sd.primary_label, "primary"), (&sd.label, "secondary")] {
            let n = label.trim().chars().count();
            if n == 0 || n > 40 {
                return Err(bad(format!(
                    "the name for {what} decks needs 1 to 40 characters"
                )));
            }
        }
        if !r.zones.iter().any(|z| z.id == sd.zone) {
            return Err(bad(format!(
                "the {} deck needs a zone to start in",
                sd.label.trim()
            )));
        }
        if r.zones.iter().any(|z| {
            z.id == sd.zone && matches!(z.role, ZoneRole::Deck | ZoneRole::Hand | ZoneRole::Play)
        }) {
            return Err(bad(format!(
                "the {} deck needs its own zone, not the deck, the hand or a play zone",
                sd.label.trim()
            )));
        }
        if r.zones.iter().any(|z| z.id == sd.zone && z.shared) {
            return Err(bad(format!(
                "the {} deck's zone can't be shared by all players",
                sd.label.trim()
            )));
        }
        if sd.max_size.is_some_and(|m| m < sd.min_size) {
            return Err(bad(format!(
                "the {} deck's maximum size is below its minimum",
                sd.label.trim()
            )));
        }
        for t in &sd.card_type_ids {
            uuid(t)?;
        }
        if sd.custom.len() > 30 {
            return Err(bad("a game can have at most 30 deck rules"));
        }
        for d in &sd.custom {
            deck_rule(d).map_err(bad)?;
        }
    }
    if let Some(l) = &r.deck.leader {
        leader_rule(l, r)?;
    }
    element_payment(&r.element_payment, "default element payment")?;
    let cp = &r.colorless_pool;
    if cp.starting < 0 || cp.max.is_some_and(|m| m < cp.starting) {
        return Err(bad(
            "the colorless pool starts at 0 or more, and its maximum is not below the start",
        ));
    }
    if !cp.empty_at_phase.is_empty() && !is_slug(&cp.empty_at_phase) {
        return Err(bad(
            "the colorless pool's emptying phase is not a phase key",
        ));
    }
    if r.state_checks.len() > 20 {
        return Err(bad("a game can have at most 20 state checks"));
    }
    for c in &r.state_checks {
        if !is_slug(&c.field) {
            return Err(bad(format!(
                "state check field \"{}\" must be a field key (a-z, 0-9 and _)",
                c.field
            )));
        }
        if c.move_to.is_empty() {
            return Err(bad("a state check needs a zone to move cards to"));
        }
        text(&c.description, MAX_TEXT, "a state check description")?;
    }
    packs(&r.packs)?;
    super::goals::check(r).map_err(bad)?;
    for id in (r.packs.packs.iter().map(|p| &p.price_currency))
        .chain(r.packs.shop.decks.iter().map(|d| &d.currency))
    {
        if !id.is_empty() && r.currency(id).is_none() {
            return Err(bad("a price uses a currency that is not in the game"));
        }
    }
    super::sound::validate(&r.sound).map_err(bad)?;
    if r.element_damage.len() > 20 {
        return Err(bad("a game can have at most 20 element damage rules"));
    }
    for d in &r.element_damage {
        if d.label.trim().is_empty() || d.label.chars().count() > 24 {
            return Err(bad(
                "an element damage rule needs a label of 1 to 24 characters",
            ));
        }
        if !(0..=1000).contains(&d.amount) {
            return Err(bad("an element damage amount must be between 0 and 1000"));
        }
    }
    style(&r.style)?;
    rulebook(&r.rulebook)?;
    tags(&r.tags)?;
    // Last, so a problem of the game's own rules is not blamed on a format.
    formats(r)
}

/// Most tags a game can keep settings for, and the longest tag name.
pub const MAX_TAGS: usize = 500;
const MAX_TAG_NAME: usize = 40;

fn tags(list: &[TagInfo]) -> CoreResult<()> {
    if list.len() > MAX_TAGS {
        return Err(bad(format!(
            "a game can keep settings for at most {MAX_TAGS} tags"
        )));
    }
    let mut seen = HashSet::new();
    for t in list {
        let name = t.name.trim();
        if name.is_empty() || name.chars().count() > MAX_TAG_NAME {
            return Err(bad(format!(
                "a tag needs a name of 1 to {MAX_TAG_NAME} characters"
            )));
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(bad(format!("the tag \"{name}\" is listed twice")));
        }
        if let Some(c) = &t.color {
            color(c, &format!("the color of tag \"{name}\""))?;
        }
        text(&t.description, MAX_TEXT, "a tag description")?;
    }
    Ok(())
}

/// Most packs a game can define, and most cards in one pack.
pub const MAX_PACKS: usize = 50;
pub const MAX_CARDS_PER_PACK: u32 = MAX_CARDS_PER_PACK_RULE;
const MAX_PACK_POOL: usize = 5000;
/// Most pack points a player can be given at the start or for one match,
/// and most points one pack can cost.
pub const MAX_EARNED: u32 = 10_000;

fn packs(p: &PackRules) -> CoreResult<()> {
    if p.packs.len() > MAX_PACKS {
        return Err(bad(format!(
            "a game can have at most {MAX_PACKS} card packs"
        )));
    }
    if p.locked_cards.len() > MAX_PACK_POOL {
        return Err(bad(format!(
            "at most {MAX_PACK_POOL} cards can need a pack to unlock"
        )));
    }
    let e = &p.earning;
    if [e.starting_packs, e.per_win, e.per_loss, e.per_match]
        .iter()
        .any(|n| *n > MAX_EARNED)
    {
        return Err(bad(format!(
            "pack points: starting points and points per match are 0 to {MAX_EARNED}"
        )));
    }
    text(&e.name, MAX_NAME, "the pack points' name")?;
    if e.icon.chars().count() > 4 {
        return Err(bad("the pack points' symbol is at most 4 characters"));
    }
    if e.min_turns > 1000 {
        return Err(bad(
            "earned packs: the turn a match must reach is 0 to 1000",
        ));
    }
    let mut ids = HashSet::new();
    for pack in &p.packs {
        if pack.id.trim().is_empty() || pack.id.len() > 64 {
            return Err(bad("a card pack needs an id of 1 to 64 characters"));
        }
        if !ids.insert(pack.id.as_str()) {
            return Err(bad(format!("two card packs use the id \"{}\"", pack.id)));
        }
        let name = pack.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(bad(format!(
                "each card pack needs a name of 1 to {MAX_NAME} characters"
            )));
        }
        let what = format!("card pack \"{name}\"");
        text(
            &pack.description,
            MAX_TEXT,
            &format!("{what}: the description"),
        )?;
        if !(1..=MAX_CARDS_PER_PACK).contains(&pack.cards_per_pack) {
            return Err(bad(format!(
                "{what}: a pack holds 1 to {MAX_CARDS_PER_PACK} cards"
            )));
        }
        if pack.cards.len() > MAX_PACK_POOL {
            return Err(bad(format!(
                "{what}: a pack can choose from at most {MAX_PACK_POOL} cards"
            )));
        }
        if let Some(s) = &pack.set_id {
            uuid(s)?;
        }
        if let Some(f) = &pack.filter {
            if pack.set_id.is_some() {
                return Err(bad(format!(
                    "{what}: it is filled by a set or by a filter, not both"
                )));
            }
            f.check().map_err(|e| bad(format!("{what}: {e}")))?;
        }
        if pack.rarity_weights.values().any(|w| *w > 1000) {
            return Err(bad(format!("{what}: a rarity weight is 0 to 1000")));
        }
        pack_look(&pack.look, &what).map_err(bad)?;
        if !(0.0..=100.0).contains(&pack.foil_chance) {
            return Err(bad(format!("{what}: the foil chance is 0 to 100 percent")));
        }
        for k in &pack.foil_kinds {
            if !p.foils.iter().any(|f| &f.id == k) {
                return Err(bad(format!(
                    "{what}: it allows a foil kind that is not in the game"
                )));
            }
        }
        if pack.point_cost.is_some_and(|n| n == 0 || n > MAX_EARNED) {
            return Err(bad(format!(
                "{what}: a pack costs 1 to {MAX_EARNED} pack points"
            )));
        }
        if pack.price.is_some_and(|n| n > MAX_PRICE) {
            return Err(bad(format!("{what}: a price is 0 to {MAX_PRICE}")));
        }
        super::progression::check_guarantees(&pack.guarantees, pack.cards_per_pack)
            .map_err(|e| bad(format!("{what}: {e}")))?;
        pack.dates.check(&what).map_err(bad)?;
    }
    foils(&p.foils)?;
    shop(&p.shop)?;
    super::progression::check_crafting(&p.crafting).map_err(bad)?;
    limited(&p.limited, &ids)
}

/// Most packs a sealed pool opens, and most rounds of a draft.
pub const MAX_SEALED_PACKS: u32 = 30;
pub const MAX_DRAFT_ROUNDS: usize = 6;
pub const MAX_DRAFT_SEATS: u32 = 8;

pub(super) fn pack_look(l: &PackLook, what: &str) -> Result<(), String> {
    let check = || -> CoreResult<()> {
        color(&l.color, &format!("{what}: the color"))?;
        color(&l.color2, &format!("{what}: the second color"))?;
        color(&l.text_color, &format!("{what}: the text color"))?;
        text(&l.tagline, MAX_NAME, &format!("{what}: the tagline"))
    };
    check().map_err(|e| match e {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    })?;
    if l.special_rarities.len() > 100 {
        return Err(format!("{what}: too many special rarities"));
    }
    Ok(())
}

fn shop(s: &ShopRules) -> CoreResult<()> {
    let c = &s.currency;
    if s.enabled && c.name.trim().is_empty() {
        return Err(bad("the shop's currency needs a name"));
    }
    text(&c.name, MAX_NAME, "the currency's name")?;
    if c.icon.chars().count() > 4 {
        return Err(bad("the currency's symbol is at most 4 characters"));
    }
    if [c.starting, c.per_win, c.per_loss, c.per_match]
        .iter()
        .any(|n| *n > MAX_PRICE)
    {
        return Err(bad(format!(
            "the currency: starting amount and amounts per match are 0 to {MAX_PRICE}"
        )));
    }
    if c.min_turns > 1000 {
        return Err(bad(
            "the currency: the turn a match must reach is 0 to 1000",
        ));
    }
    if s.decks.len() > MAX_SHOP_DECKS {
        return Err(bad(format!(
            "the shop sells at most {MAX_SHOP_DECKS} decks"
        )));
    }
    let mut seen = HashSet::new();
    for d in &s.decks {
        uuid(&d.deck_id)?;
        if !seen.insert(d.deck_id.as_str()) {
            return Err(bad("the shop lists a deck twice"));
        }
        if d.price > MAX_PRICE {
            return Err(bad(format!("a deck's price is 0 to {MAX_PRICE}")));
        }
        d.dates.check("a deck for sale").map_err(bad)?;
    }
    Ok(())
}

fn foils(kinds: &[FoilKind]) -> CoreResult<()> {
    if kinds.len() > MAX_FOIL_KINDS {
        return Err(bad(format!(
            "a game has at most {MAX_FOIL_KINDS} foil kinds"
        )));
    }
    let mut ids = HashSet::new();
    for f in kinds {
        if f.id.trim().is_empty() || f.id.len() > 64 {
            return Err(bad("a foil kind needs an id of 1 to 64 characters"));
        }
        if !ids.insert(f.id.as_str()) {
            return Err(bad(format!("two foil kinds use the id \"{}\"", f.id)));
        }
        let name = f.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(bad(format!(
                "each foil kind needs a name of 1 to {MAX_NAME} characters"
            )));
        }
        let what = format!("foil \"{name}\"");
        if f.weight > 1000 {
            return Err(bad(format!("{what}: the weight is 0 to 1000")));
        }
        let l = &f.look;
        if l.colors.is_empty() || l.colors.len() > 6 {
            return Err(bad(format!("{what}: choose 1 to 6 colors")));
        }
        for c in &l.colors {
            color(c, &format!("{what}: a color"))?;
        }
        if !(0.0..=1.0).contains(&l.intensity) {
            return Err(bad(format!("{what}: the strength is 0 to 1")));
        }
        if !(0.0..=360.0).contains(&l.angle) {
            return Err(bad(format!("{what}: the angle is 0 to 360 degrees")));
        }
        if !(0.0..=30.0).contains(&l.speed) {
            return Err(bad(format!("{what}: a sweep takes 0 to 30 seconds")));
        }
    }
    Ok(())
}

fn limited(l: &LimitedRules, pack_ids: &HashSet<&str>) -> CoreResult<()> {
    let known = |id: &str, what: &str| {
        if pack_ids.contains(id) {
            Ok(())
        } else {
            Err(bad(format!(
                "{what} uses a card pack that is not in the game"
            )))
        }
    };
    let s = &l.sealed;
    if s.packs.len() > MAX_PACKS {
        return Err(bad("sealed: too many kinds of pack"));
    }
    let mut total = 0u32;
    for pc in &s.packs {
        known(&pc.pack_id, "sealed")?;
        if !(1..=MAX_SEALED_PACKS).contains(&pc.count) {
            return Err(bad(format!(
                "sealed: open 1 to {MAX_SEALED_PACKS} packs of a kind"
            )));
        }
        total += pc.count;
    }
    if total > MAX_SEALED_PACKS {
        return Err(bad(format!(
            "sealed: a player opens at most {MAX_SEALED_PACKS} packs"
        )));
    }
    if s.enabled && total == 0 {
        return Err(bad("sealed: choose the packs a player opens"));
    }
    let d = &l.draft;
    if !(2..=MAX_DRAFT_SEATS).contains(&d.seats) {
        return Err(bad(format!(
            "draft: 2 to {MAX_DRAFT_SEATS} drafters, the player included"
        )));
    }
    if d.rounds.len() > MAX_DRAFT_ROUNDS {
        return Err(bad(format!("draft: at most {MAX_DRAFT_ROUNDS} rounds")));
    }
    for r in &d.rounds {
        known(r, "draft")?;
    }
    if d.enabled && d.rounds.is_empty() {
        return Err(bad("draft: choose the pack for each round"));
    }
    let k = &l.deck;
    if k.min_cards.is_some_and(|n| n > 500) || k.max_cards.is_some_and(|n| n == 0 || n > 500) {
        return Err(bad("sealed and draft decks: sizes are 1 to 500 cards"));
    }
    if let (Some(a), Some(b)) = (k.min_cards, k.max_cards) {
        if a > b {
            return Err(bad(
                "sealed and draft decks: the fewest cards is more than the most",
            ));
        }
    }
    if k.free_cards.len() > 200 {
        return Err(bad("sealed and draft decks: at most 200 free cards"));
    }
    Ok(())
}

fn leader_rule(l: &LeaderRule, r: &GameRules) -> CoreResult<()> {
    let label = l.label.trim();
    if label.is_empty() || label.chars().count() > 40 {
        return Err(bad("the leader rule needs a name of 1 to 40 characters"));
    }
    let e = &l.eligible;
    if e.card_type_ids.len() > 50 || e.rarity_ids.len() > 50 || e.tags.len() > 20 {
        return Err(bad(format!("{label}: too many eligibility choices")));
    }
    for id in e.card_type_ids.iter().chain(&e.rarity_ids) {
        uuid(id)?;
    }
    for t in &e.tags {
        if t.trim().is_empty() || t.chars().count() > 40 {
            return Err(bad(format!("{label}: a tag needs 1 to 40 characters")));
        }
    }
    if !l.start_zone.is_empty() && !r.zones.iter().any(|z| z.id == l.start_zone) {
        return Err(bad(format!(
            "{label}: the starting zone \"{}\" is not one of the game's zones",
            l.start_zone
        )));
    }
    if l.stays {
        let in_hand = r
            .zones
            .iter()
            .any(|z| z.id == l.start_zone && z.role == ZoneRole::Hand);
        if l.start_zone.is_empty() || in_hand {
            return Err(bad(format!(
                "{label}: a leader that never leaves its zone needs a starting zone other than the hand"
            )));
        }
        if l.playable_from_start {
            return Err(bad(format!(
                "{label}: a leader that never leaves its zone can't also be played from there"
            )));
        }
    }
    if l.always_allowed_elements.len() > 100 {
        return Err(bad(format!("{label}: too many always-allowed elements")));
    }
    for id in &l.always_allowed_elements {
        uuid(id)?;
    }
    Ok(())
}

/// Checks one counted deck rule (the game's, the secondary deck's or a
/// leader's). Messages start with "deck rule" or "each deck rule".
pub(crate) fn deck_rule(d: &DeckRule) -> Result<(), String> {
    if d.name.trim().is_empty() || d.name.chars().count() > MAX_NAME {
        return Err(format!(
            "each deck rule needs a name of 1 to {MAX_NAME} characters"
        ));
    }
    if !d.every_card && d.min.is_none() && d.max.is_none() {
        return Err(format!(
            "deck rule \"{}\" needs a minimum or a maximum",
            d.name
        ));
    }
    if let (Some(a), Some(b)) = (d.min, d.max) {
        if b < a {
            return Err(format!(
                "deck rule \"{}\": the maximum is below the minimum",
                d.name
            ));
        }
    }
    if d.or_filters.len() > 9 {
        return Err(format!(
            "deck rule \"{}\": at most 10 kinds of cards in one rule",
            d.name
        ));
    }
    for f in d.filters() {
        for id in [&f.card_type_id, &f.element_id, &f.keyword_id, &f.rarity_id]
            .into_iter()
            .flatten()
        {
            if id.is_empty() {
                return Err(format!("deck rule \"{}\": choose what it counts", d.name));
            }
            uuid(id).map_err(|_| format!("deck rule \"{}\" is not valid", d.name))?;
        }
        if let Some(t) = &f.tag {
            if t.trim().is_empty() || t.chars().count() > 40 {
                return Err(format!(
                    "deck rule \"{}\": a tag needs 1 to 40 characters",
                    d.name
                ));
            }
        }
    }
    Ok(())
}
