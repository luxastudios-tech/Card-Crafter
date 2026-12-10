//! Visual effects: animations the game table plays when a card is played,
//! destroyed, or one of its actions runs (a fireball flying to its target).
//!
//! Visual effects are presentation only. The engine never reads them: it
//! reports what happened in its event log, and the interface looks up which
//! animation to play. A visual effect is a setup item made of layers drawn
//! together (a projectile, a burst, a glow...). Card types pick default
//! effects for "played", "destroyed" and each action; a card can override
//! any of them, and pick one for each of its own abilities, under the
//! reserved value key [`CARD_VISUALS_KEY`].

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The card value key that holds a card's visual effect settings. It starts
/// with `$`, so it can never be a field key.
pub const CARD_VISUALS_KEY: &str = "$visuals";

pub const MAX_LAYERS: usize = 12;
const MAX_SLOTS: usize = 200;

/// What a layer draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum LayerKind {
    /// Flies from the source to each target.
    #[default]
    Projectile,
    /// A line from the source to each target.
    Beam,
    /// A blast that grows and fades.
    Burst,
    /// An expanding ring.
    Ring,
    /// Sparks flying outward.
    Particles,
    /// The card glows.
    Glow,
    /// The card shakes.
    Shake,
    /// A quick flash of color over the card.
    Flash,
    /// A word, number or symbol that floats up.
    Text,
}

/// Where a layer that does not travel is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum LayerAt {
    /// On each target (on the card itself when there is no target).
    #[default]
    Target,
    /// On the card the effect comes from.
    Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Easing {
    #[default]
    EaseOut,
    EaseIn,
    Linear,
    /// Overshoots a little and settles.
    Bounce,
}

/// One part of a visual effect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct VisualLayer {
    pub kind: LayerKind,
    pub at: LayerAt,
    /// `#rrggbb`.
    pub color: String,
    /// Second color, for gradients and trails.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color2: Option<String>,
    /// A symbol or emoji drawn by projectiles, bursts, particles and text
    /// (the text itself for text layers).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub glyph: String,
    /// An image asset drawn instead of the glyph.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// Size relative to a card (1 = about a third of a card's width).
    pub size: f64,
    /// Milliseconds after the effect starts.
    pub delay_ms: u32,
    pub duration_ms: u32,
    pub easing: Easing,
    /// Particles: how many.
    pub count: u32,
    /// Projectiles: leave a fading trail.
    pub trail: bool,
    /// Projectiles: fly in an arc instead of a straight line.
    pub arc: bool,
    /// Projectiles and particles: spin while moving.
    pub spin: bool,
    pub opacity: f64,
}

impl Default for VisualLayer {
    fn default() -> Self {
        VisualLayer {
            kind: LayerKind::Projectile,
            at: LayerAt::Target,
            color: "#ff7a1a".into(),
            color2: None,
            glyph: String::new(),
            image_asset_id: None,
            size: 1.0,
            delay_ms: 0,
            duration_ms: 500,
            easing: Easing::EaseOut,
            count: 12,
            trail: false,
            arc: false,
            spin: false,
            opacity: 1.0,
        }
    }
}

/// A visual effect (setup item data).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct VisualEffectData {
    pub description: String,
    pub layers: Vec<VisualLayer>,
}

/// Which visual effect plays at one moment, with optional tweaks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct VisualSlot {
    /// The visual effect's id. `None` with `off` false: nothing set here, so
    /// the default below applies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    /// Play nothing, even if a default is set.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Replaces the first color of every layer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Size multiplier (0.25 to 4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// Speed multiplier (0.25 to 4); 2 plays twice as fast.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
}

impl VisualSlot {
    pub fn is_unset(&self) -> bool {
        self.effect.is_none() && !self.off
    }
}

/// A card type's default visual effects.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TypeVisuals {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<VisualSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destroyed: Option<VisualSlot>,
    /// Any action without its own entry in `actions`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<VisualSlot>,
    /// Effect id (such as `cardforge.damage`) -> what plays when an ability
    /// of a card of this type runs that action.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub actions: BTreeMap<String, VisualSlot>,
}

impl TypeVisuals {
    pub fn is_empty(&self) -> bool {
        self.played.is_none()
            && self.destroyed.is_none()
            && self.action.is_none()
            && self.actions.is_empty()
    }
}

/// One card's visual effect settings (stored under [`CARD_VISUALS_KEY`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardVisuals {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<VisualSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destroyed: Option<VisualSlot>,
    /// The card's own ability id -> what plays when that ability is used
    /// (once, from the card to everything the ability affects).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub abilities: BTreeMap<String, VisualSlot>,
    /// Effect id -> replaces the card type's choice for that action.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub actions: BTreeMap<String, VisualSlot>,
}

/// Every visual effect id a set of slots names.
pub fn slot_effects<'a>(slots: impl IntoIterator<Item = &'a VisualSlot>) -> Vec<String> {
    slots.into_iter().filter_map(|s| s.effect.clone()).collect()
}

impl TypeVisuals {
    pub fn slots(&self) -> Vec<(String, &VisualSlot)> {
        let mut out = vec![];
        if let Some(s) = &self.played {
            out.push(("when played".to_string(), s));
        }
        if let Some(s) = &self.destroyed {
            out.push(("when destroyed".to_string(), s));
        }
        if let Some(s) = &self.action {
            out.push(("any action".to_string(), s));
        }
        for (k, s) in &self.actions {
            out.push((format!("action {k}"), s));
        }
        out
    }
}

impl CardVisuals {
    pub fn slots(&self) -> Vec<(String, &VisualSlot)> {
        let mut out = vec![];
        if let Some(s) = &self.played {
            out.push(("when played".to_string(), s));
        }
        if let Some(s) = &self.destroyed {
            out.push(("when destroyed".to_string(), s));
        }
        for s in self.abilities.values() {
            out.push(("an ability".to_string(), s));
        }
        for (k, s) in &self.actions {
            out.push((format!("action {k}"), s));
        }
        out
    }
}

// ------------------------------------------------------------- validation

fn is_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

fn within(n: f64, min: f64, max: f64) -> bool {
    n.is_finite() && n >= min && n <= max
}

pub fn validate_effect(d: &VisualEffectData) -> Result<(), String> {
    if d.description.chars().count() > 2000 {
        return Err("the description is too long".into());
    }
    if d.layers.len() > MAX_LAYERS {
        return Err(format!(
            "a visual effect can have at most {MAX_LAYERS} layers"
        ));
    }
    for (i, l) in d.layers.iter().enumerate() {
        let what = format!("layer {}", i + 1);
        if !is_color(&l.color) {
            return Err(format!("{what}: color must look like #rrggbb"));
        }
        if l.color2.as_deref().is_some_and(|c| !is_color(c)) {
            return Err(format!("{what}: second color must look like #rrggbb"));
        }
        if l.glyph.chars().count() > 24 {
            return Err(format!(
                "{what}: the symbol or text is at most 24 characters"
            ));
        }
        if !within(l.size, 0.1, 10.0) {
            return Err(format!("{what}: size must be between 0.1 and 10"));
        }
        if l.delay_ms > 10_000 || l.duration_ms > 10_000 || l.duration_ms < 50 {
            return Err(format!(
                "{what}: duration must be 50 to 10000 ms and the delay at most 10000 ms"
            ));
        }
        if l.count > 100 {
            return Err(format!("{what}: at most 100 particles"));
        }
        if !within(l.opacity, 0.0, 1.0) {
            return Err(format!("{what}: opacity must be between 0 and 1"));
        }
    }
    Ok(())
}

pub fn validate_slot(s: &VisualSlot, what: &str) -> Result<(), String> {
    if s.color.as_deref().is_some_and(|c| !is_color(c)) {
        return Err(format!("{what}: color must look like #rrggbb"));
    }
    for (n, label) in [(s.scale, "size"), (s.speed, "speed")] {
        if n.is_some_and(|n| !within(n, 0.25, 4.0)) {
            return Err(format!("{what}: {label} must be between 0.25 and 4"));
        }
    }
    if s.effect
        .as_deref()
        .is_some_and(|e| e.is_empty() || e.len() > 100)
    {
        return Err(format!("{what}: names no visual effect"));
    }
    Ok(())
}

fn action_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 120 && !k.chars().any(char::is_whitespace)
}

pub fn validate_type_visuals(v: &TypeVisuals) -> Result<(), String> {
    if v.actions.len() > MAX_SLOTS {
        return Err("too many visual effects".into());
    }
    if let Some(k) = v.actions.keys().find(|k| !action_key(k)) {
        return Err(format!("visual effects: \"{k}\" is not an effect id"));
    }
    for (what, s) in v.slots() {
        validate_slot(s, &format!("visual effect {what}"))?;
    }
    Ok(())
}

/// Read and check a card's visual effect settings.
pub fn parse_card_visuals(v: &serde_json::Value) -> Result<CardVisuals, String> {
    let c: CardVisuals = serde_json::from_value(v.clone())
        .map_err(|e| format!("visual effect settings are not valid: {e}"))?;
    if c.actions.len() + c.abilities.len() > MAX_SLOTS {
        return Err("too many visual effects".into());
    }
    if let Some(k) = c
        .actions
        .keys()
        .chain(c.abilities.keys())
        .find(|k| !action_key(k))
    {
        return Err(format!("visual effects: \"{k}\" is not a valid key"));
    }
    for (what, s) in c.slots() {
        validate_slot(s, &format!("visual effect {what}"))?;
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn layers_default_and_validate() {
        let d: VisualEffectData =
            serde_json::from_value(json!({"layers": [{"kind": "burst", "glyph": "🔥"}]})).unwrap();
        assert_eq!(d.layers[0].duration_ms, 500);
        validate_effect(&d).unwrap();
        let bad: VisualEffectData =
            serde_json::from_value(json!({"layers": [{"color": "red"}]})).unwrap();
        assert!(validate_effect(&bad).is_err());
    }

    #[test]
    fn card_visuals_parse() {
        let c = parse_card_visuals(&json!({
            "played": {"effect": "abc"},
            "abilities": {"a1": {"off": true}},
            "actions": {"cardforge.damage": {"effect": "x", "scale": 2.0}}
        }))
        .unwrap();
        assert!(c.abilities["a1"].off);
        assert!(parse_card_visuals(&json!({"played": {"scale": 9.0}})).is_err());
        assert!(parse_card_visuals(&json!({"unknown": 1})).is_err());
    }
}
