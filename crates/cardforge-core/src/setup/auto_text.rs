//! Cards whose rules text is written from their abilities.
//!
//! A card (or its other side) says so with the reserved value key
//! [`CARD_AUTO_TEXT_KEY`]; it names the text field to fill. The words come
//! from the interface, which describes abilities the same way everywhere.
//! They are stored in the field like typed text, so matches, templates,
//! exports and published games need to know nothing about it. The interface
//! asks for these cards ([`cards`]) after every change to the game and
//! stores the texts that came out different ([`save`]).

use super::back::CARD_BACK_KEY;
use super::cards::load_all;
use super::model::{Card, CardTypeData, FieldKind};
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The card value key that holds an [`AutoText`].
pub const CARD_AUTO_TEXT_KEY: &str = "$autoText";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutoText {
    /// The long text field that is filled.
    pub field: String,
    /// List the card's keywords above its abilities.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keywords: bool,
}

/// Check the setting for a card of type `ty`. Nothing when that type does
/// not have the field (the card was given another type).
pub(crate) fn check(ty: &CardTypeData, v: &Value) -> Result<Option<Value>, String> {
    let a: AutoText = serde_json::from_value(v.clone())
        .map_err(|e| format!("text written from the abilities: {e}"))?;
    let fits = ty
        .fields
        .iter()
        .any(|f| f.id == a.field && f.kind == FieldKind::LongText);
    Ok(fits.then(|| serde_json::to_value(a).unwrap_or_default()))
}

fn of(values: &Map<String, Value>) -> Option<AutoText> {
    serde_json::from_value(values.get(CARD_AUTO_TEXT_KEY)?.clone()).ok()
}

fn back_of(values: &Map<String, Value>) -> Option<&Map<String, Value>> {
    values.get(CARD_BACK_KEY)?.get("values")?.as_object()
}

/// The cards with a text that follows their abilities. None in a project
/// that can not be changed.
pub fn cards(project: &Project) -> CoreResult<Vec<Card>> {
    if project.is_read_only() {
        return Ok(vec![]);
    }
    let mut all = load_all(&project.db().conn())?;
    all.retain(|c| {
        c.deleted_at.is_none()
            && (of(&c.values).is_some() || back_of(&c.values).and_then(of).is_some())
    });
    Ok(all)
}

/// The text of one side of a card.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewText {
    pub id: String,
    /// Its other side.
    #[serde(default)]
    pub back: bool,
    pub field: String,
    pub text: String,
}

/// Store texts. A side that no longer asks for it is left alone, and so is
/// one whose text is the same. This is no edit by the creator, so it makes
/// no entry in the card's history. Returns how many cards changed.
pub fn save(project: &Project, texts: &[NewText]) -> CoreResult<usize> {
    if texts.is_empty() {
        return Ok(0);
    }
    if texts
        .iter()
        .any(|t| t.text.chars().count() > super::validate::MAX_LONG_TEXT)
    {
        return Err(CoreError::Validation("a card's text is too long".into()));
    }
    project.db().with_transaction(|tx| {
        let now = now_iso();
        let mut changed = std::collections::BTreeSet::new();
        for t in texts {
            let Some(mut card) = super::cards::get_tx(tx, &t.id)? else {
                continue;
            };
            let side = if t.back {
                card.values
                    .get_mut(CARD_BACK_KEY)
                    .and_then(|b| b.get_mut("values"))
                    .and_then(Value::as_object_mut)
            } else {
                Some(&mut card.values)
            };
            let Some(values) = side.filter(|v| of(v).is_some_and(|a| a.field == t.field)) else {
                continue;
            };
            let old = values.get(&t.field).and_then(Value::as_str).unwrap_or("");
            if old == t.text {
                continue;
            }
            if t.text.is_empty() {
                values.remove(&t.field);
            } else {
                values.insert(t.field.clone(), Value::String(t.text.clone()));
            }
            tx.execute(
                "UPDATE cards SET data = ?2, updated_at = ?3 WHERE id = ?1",
                params![t.id, Value::Object(card.values).to_string(), now],
            )?;
            changed.insert(t.id.clone());
        }
        Ok(changed.len())
    })
}
