//! Living cards: artwork in depth layers that drift when a player points at
//! the card.
//!
//! The picture in a card's image field is the layer at the back. Up to
//! [`MAX_LAYERS`] more pictures with see-through parts lie on top of it, and
//! each says how far it moves. They are stored on the card in the reserved
//! value key [`CARD_LIVING_KEY`] (field key -> [`LivingArt`]), like the back
//! side, so they travel with the card. Looks only: matches never read them.

use super::model::{CardTypeData, FieldKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The card value key that holds the layers.
pub const CARD_LIVING_KEY: &str = "$living";
/// Pictures on top of the one in the field: four in all.
pub const MAX_LAYERS: usize = 3;

/// Percent of the most a layer can move; below zero it moves the other way.
fn check_move(n: f64) -> Result<(), String> {
    if n.is_finite() && (-100.0..=100.0).contains(&n) {
        Ok(())
    } else {
        Err("living artwork: movement must be between -100 and 100".into())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LivingLayer {
    pub asset_id: String,
    #[serde(rename = "move", default)]
    pub shift: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LivingArt {
    /// How far the field's own picture moves.
    #[serde(rename = "move", default)]
    pub shift: f64,
    /// From back to front.
    pub layers: Vec<LivingLayer>,
}

pub type Living = BTreeMap<String, LivingArt>;

/// Check the layers of a card of type `ty`. Layers for a field the type does
/// not have (the card was given another type) are dropped; nothing is left
/// when no field has any.
pub(crate) fn check(ty: &CardTypeData, v: &Value) -> Result<Option<Living>, String> {
    let mut all: Living =
        serde_json::from_value(v.clone()).map_err(|e| format!("living artwork: {e}"))?;
    all.retain(|k, a| {
        !a.layers.is_empty()
            && ty
                .fields
                .iter()
                .any(|f| &f.id == k && f.kind == FieldKind::Image)
    });
    for a in all.values() {
        if a.layers.len() > MAX_LAYERS {
            return Err(format!(
                "living artwork: a picture can have at most {MAX_LAYERS} layers on top of it"
            ));
        }
        check_move(a.shift)?;
        for l in &a.layers {
            check_move(l.shift)?;
        }
    }
    Ok((!all.is_empty()).then_some(all))
}

/// A card's layers (unchecked read; saving already checked them).
pub fn of_values(values: &Map<String, Value>) -> Living {
    values
        .get(CARD_LIVING_KEY)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// The layers with every picture's id changed by `f`; a picture it has
/// nothing for is left out and counted.
pub(crate) fn map_assets(v: &Value, f: impl Fn(&str) -> Option<String>) -> (Value, usize) {
    let Ok(mut all) = serde_json::from_value::<Living>(v.clone()) else {
        return (v.clone(), 0);
    };
    let mut lost = 0;
    for a in all.values_mut() {
        a.layers.retain_mut(|l| match f(&l.asset_id) {
            Some(id) => {
                l.asset_id = id;
                true
            }
            None => {
                lost += 1;
                false
            }
        });
    }
    (serde_json::to_value(all).unwrap_or_default(), lost)
}
