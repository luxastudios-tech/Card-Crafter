//! What players of a published game collect and earn besides plain packs:
//! promises a pack keeps ([`PullGuarantee`]) and crafting ([`CraftRules`]).
//! Everything here is part of the game rules and off until a game uses it.

use super::model::{MAX_CARDS_PER_PACK_RULE, MAX_PRICE};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Most promises one pack can make.
pub const MAX_GUARANTEES: usize = 10;
/// Most packs a promise can stretch over.
pub const MAX_GUARANTEE_PACKS: u32 = 1000;
const MAX_NAME: usize = 60;

/// A promise a pack keeps: at least `count` cards of these rarities in
/// every pack, or in at least one of every `every` packs opened.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PullGuarantee {
    /// Unique within its pack, so players' counters survive changes.
    pub id: String,
    /// Any of these rarities keeps the promise.
    pub rarity_ids: Vec<String>,
    /// Cards of those rarities, 1 or more.
    pub count: u32,
    /// 1: every pack. More: at least one pack in every so many.
    pub every: u32,
}

impl Default for PullGuarantee {
    fn default() -> Self {
        Self {
            id: String::new(),
            rarity_ids: vec![],
            count: 1,
            every: 1,
        }
    }
}

/// Structural checks of one pack's promises; errors are plain sentences.
pub fn check_guarantees(list: &[PullGuarantee], cards_per_pack: u32) -> Result<(), String> {
    if list.len() > MAX_GUARANTEES {
        return Err(format!(
            "a pack can make at most {MAX_GUARANTEES} guarantees"
        ));
    }
    let mut ids = HashSet::new();
    for g in list {
        if g.id.trim().is_empty() || g.id.len() > 64 || !ids.insert(g.id.as_str()) {
            return Err("each guarantee needs its own id of 1 to 64 characters".into());
        }
        if g.rarity_ids.is_empty() {
            return Err("choose at least one rarity for each guarantee".into());
        }
        if g.count == 0 || g.count > cards_per_pack.min(MAX_CARDS_PER_PACK_RULE) {
            return Err(format!(
                "a guarantee promises 1 to {cards_per_pack} cards, the size of the pack"
            ));
        }
        if g.every == 0 || g.every > MAX_GUARANTEE_PACKS {
            return Err(format!(
                "a guarantee covers 1 to {MAX_GUARANTEE_PACKS} packs"
            ));
        }
    }
    Ok(())
}

/// Crafting: players break spare copies down into a material and make the
/// cards they want with it. Works in games that unlock cards with packs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CraftRules {
    pub enabled: bool,
    /// What the material is called.
    pub name: String,
    /// A short symbol shown with the amount (an emoji or up to 4 letters).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// Players may break down copies they still need too, not only spares.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub any_copy: bool,
    /// What a foil copy gives, in percent of a normal one (0 to 10000).
    pub foil_percent: u32,
    /// Rarity id -> what its cards give and cost.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rarities: BTreeMap<String, CraftValue>,
    /// Cards without a rarity, and rarities not listed above.
    pub other: CraftValue,
}

/// What one card gives when broken down, and costs to make.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CraftValue {
    /// `None`: it cannot be broken down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gives: Option<u32>,
    /// `None`: it cannot be made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub costs: Option<u32>,
}

impl Default for CraftRules {
    fn default() -> Self {
        Self {
            enabled: false,
            name: "Dust".into(),
            icon: String::new(),
            any_copy: false,
            foil_percent: 400,
            rarities: BTreeMap::new(),
            other: CraftValue {
                gives: Some(5),
                costs: Some(40),
            },
        }
    }
}

impl CraftRules {
    pub fn is_default(&self) -> bool {
        *self == CraftRules::default()
    }
}

/// Structural checks of the crafting rules; errors are plain sentences.
pub fn check_crafting(c: &CraftRules) -> Result<(), String> {
    if c.enabled && c.name.trim().is_empty() {
        return Err("crafting: the material needs a name".into());
    }
    if c.name.chars().count() > MAX_NAME {
        return Err(format!(
            "crafting: the material's name can be at most {MAX_NAME} characters"
        ));
    }
    if c.icon.chars().count() > 4 {
        return Err("crafting: the material's symbol is at most 4 characters".into());
    }
    if c.foil_percent > 10_000 {
        return Err("crafting: a foil copy gives 0 to 10000 percent".into());
    }
    for v in c.rarities.values().chain([&c.other]) {
        if v.gives.is_some_and(|n| n > MAX_PRICE) || v.costs.is_some_and(|n| n > MAX_PRICE) {
            return Err(format!("crafting: amounts are 0 to {MAX_PRICE}"));
        }
        // Free cards for nothing, or a profit loop, would make the material
        // worthless.
        if let (Some(g), Some(m)) = (v.gives, v.costs) {
            if g > m {
                return Err(
                    "crafting: breaking a card down cannot give more than making it costs".into(),
                );
            }
        }
    }
    Ok(())
}
