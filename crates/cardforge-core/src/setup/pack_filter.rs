//! A card pack filled by a filter ("Fire Units of rarity Rare") instead of
//! a list of cards, so cards made later join the pack by themselves.

use super::ability::keyword_entries;
use super::cards::{keyword_ids, refs_of_kind, text_keywords};
use super::model::{Card, FieldKind, SetupKind};
use super::refs::State;
use super::validate::uuid;
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Most entries in one list of a filter.
const MAX_ENTRIES: usize = 500;
/// Most cards a filter can leave out by hand.
const MAX_EXCLUDED: usize = 5000;

/// Which cards a pack holds. Every list that is not empty must have a match
/// (any one of its entries), so an empty filter fits every card.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PackFilter {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub element_ids: Vec<String>,
    /// All of a card's elements must be in `element_ids`, not just one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_elements: bool,
    /// Tags by name, ignoring case: entries of tag and choice fields.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_type_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rarity_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keyword_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub set_ids: Vec<String>,
    /// Lowest and highest total cost. Cards of a type without a cost never
    /// fit once either is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_cost: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_cost: Option<u32>,
    /// Cards left out by hand although they fit.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl PackFilter {
    /// Whether a card fits.
    pub fn fits(&self, state: &State, card: &Card) -> bool {
        if self.exclude.contains(&card.id)
            || !self.card_type_ids.is_empty() && !self.card_type_ids.contains(&card.card_type_id)
        {
            return false;
        }
        let Some(ty) = state.card_type(&card.card_type_id) else {
            return false;
        };
        let any = |kind: FieldKind, wanted: &[String]| {
            wanted.is_empty()
                || refs_of_kind(card, ty, kind)
                    .iter()
                    .any(|id| wanted.iter().any(|w| w == id))
        };
        if !any(FieldKind::Element, &self.element_ids)
            || !any(FieldKind::Rarity, &self.rarity_ids)
            || !any(FieldKind::CardSet, &self.set_ids)
        {
            return false;
        }
        if self.only_elements
            && !self.element_ids.is_empty()
            && !refs_of_kind(card, ty, FieldKind::Element)
                .iter()
                .all(|id| self.element_ids.iter().any(|w| w == id))
        {
            return false;
        }
        if !self.tags.is_empty() {
            let mut have = refs_of_kind(card, ty, FieldKind::Tags);
            have.extend(refs_of_kind(card, ty, FieldKind::Choice));
            if !have.iter().any(|t| self.tags.iter().any(|w| same(w, t))) {
                return false;
            }
        }
        if !self.keyword_ids.is_empty() {
            let mut have = keyword_ids(card, ty);
            have.extend(text_keywords(state, card, ty));
            // Keywords every card of the type has.
            let innate = serde_json::Value::Array(ty.keywords.clone());
            have.extend(keyword_entries(&innate).into_iter().map(|(id, _)| id));
            if !have.iter().any(|k| self.keyword_ids.contains(k)) {
                return false;
            }
        }
        if self.min_cost.is_some() || self.max_cost.is_some() {
            let mut costs = ty
                .fields
                .iter()
                .filter(|f| matches!(f.kind, FieldKind::Cost | FieldKind::ElementCost))
                .peekable();
            if costs.peek().is_none() {
                return false;
            }
            // An X in a cost is not a number and counts as nothing.
            let total: f64 = costs
                .filter_map(|f| card.values.get(&f.id)?.as_object())
                .flat_map(|o| o.values())
                .filter_map(|v| v.as_f64())
                .filter(|n| *n > 0.0)
                .sum();
            if self.min_cost.is_some_and(|n| total < n as f64)
                || self.max_cost.is_some_and(|n| total > n as f64)
            {
                return false;
            }
        }
        true
    }

    /// The setup items it names. Deleting one is refused while a pack uses
    /// it: without its last element a Fire pack would hold every card.
    pub fn setup_ids(&self) -> Vec<(SetupKind, &str)> {
        [
            (SetupKind::Element, &self.element_ids),
            (SetupKind::CardType, &self.card_type_ids),
            (SetupKind::Rarity, &self.rarity_ids),
            (SetupKind::Keyword, &self.keyword_ids),
            (SetupKind::CardSet, &self.set_ids),
        ]
        .into_iter()
        .flat_map(|(kind, ids)| ids.iter().map(move |i| (kind, i.as_str())))
        .collect()
    }

    pub(crate) fn check(&self) -> CoreResult<()> {
        let bad = |m: &str| Err(CoreError::Validation(m.into()));
        for (_, id) in self.setup_ids() {
            uuid(id)?;
        }
        let long = [
            &self.element_ids,
            &self.tags,
            &self.card_type_ids,
            &self.rarity_ids,
            &self.keyword_ids,
            &self.set_ids,
        ]
        .iter()
        .any(|l| l.len() > MAX_ENTRIES);
        if long || self.exclude.len() > MAX_EXCLUDED {
            return bad("the filter has too many entries");
        }
        let mut seen = HashSet::new();
        for t in &self.tags {
            if t.trim().is_empty() || t.chars().count() > 200 {
                return bad("a tag in the filter needs 1 to 200 characters");
            }
            if !seen.insert(t.trim().to_lowercase()) {
                return bad("the filter lists a tag twice");
            }
        }
        if let (Some(a), Some(b)) = (self.min_cost, self.max_cost) {
            if a > b {
                return bad("the filter's lowest cost is above its highest");
            }
        }
        Ok(())
    }
}
