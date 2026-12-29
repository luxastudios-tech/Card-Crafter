//! Crafting: spare copies of cards become a material ("Dust") that makes
//! other cards. The amounts are game rules ([`CraftRules`]); what a player
//! owns is a [`Holdings`], wherever it is stored.

use crate::decks::{card_rarities, copy_limit};
use crate::error::{CoreError, CoreResult};
use crate::packs::{self, Holdings, PackStatus, TestCollection};
use crate::setup::cards::kept_out;
use crate::setup::model::{Card, CollectionMode};
use crate::setup::progression::{CraftRules, CraftValue};
use crate::setup::refs::State;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// Copies to break down: normal ones, or foil ones of a kind.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct BreakDown {
    pub card_id: String,
    /// The foil kind; `None`: normal copies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foil: Option<String>,
    pub count: u32,
}

/// What crafting can do with one card for this player.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CraftOption {
    pub card_id: String,
    /// Material for one normal copy; `None`: it cannot be broken down.
    pub gives: Option<u32>,
    /// Material for one foil copy.
    pub foil_gives: Option<u32>,
    /// Cost of one copy; `None`: it cannot be made.
    pub costs: Option<u32>,
    /// Normal copies the player may break down now.
    pub spare: u32,
    /// Foil copies the player may break down now, by foil kind.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub spare_foils: BTreeMap<String, u32>,
    /// Making a copy now would give the player something they can use.
    pub makeable: bool,
}

/// The Crafting screen: the player's material and what each card is worth.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CraftStatus {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    pub dust: u64,
    pub cards: Vec<CraftOption>,
}

fn rules(state: &State) -> Option<&CraftRules> {
    let p = &state.rules.packs;
    (p.enabled && p.crafting.enabled).then_some(&p.crafting)
}

fn rules_or_refuse(state: &State) -> CoreResult<&CraftRules> {
    rules(state).ok_or_else(|| refuse("this game has no crafting"))
}

fn live_card<'a>(state: &'a State, id: &str) -> CoreResult<&'a Card> {
    state
        .cards
        .iter()
        .find(|c| c.id == id && c.deleted_at.is_none() && !kept_out(state, c))
        .ok_or_else(|| refuse("that card is not in this game"))
}

/// A card's amounts: its rarity's, else the ones for every other card.
fn value(state: &State, c: &CraftRules, card: &Card) -> CraftValue {
    card_rarities(state, card)
        .iter()
        .find_map(|r| c.rarities.get(r))
        .unwrap_or(&c.other)
        .clone()
}

/// Copies the player keeps: none of a card everyone has, one where a copy
/// unlocks the card, and as many as a deck may hold where copies count.
fn keep(state: &State, c: &CraftRules, card: &Card) -> u32 {
    let p = &state.rules.packs;
    if c.any_copy || packs::everyone_has(&state.rules, &card.id) {
        return 0;
    }
    match p.collection {
        CollectionMode::Unlock => 1,
        CollectionMode::Copies => copy_limit(state, card).unwrap_or(u32::MAX).max(1),
    }
}

fn foil_gives(c: &CraftRules, gives: u32) -> u32 {
    (gives as u64 * c.foil_percent as u64 / 100).min(u32::MAX as u64) as u32
}

fn option(state: &State, c: &CraftRules, h: &Holdings, card: &Card) -> CraftOption {
    let v = value(state, c, card);
    let have = h.cards.get(&card.id).copied().unwrap_or(0);
    let foils = h.foils.get(&card.id);
    let shiny: u32 = foils.map(|f| f.values().sum()).unwrap_or(0);
    let spare = have.saturating_sub(keep(state, c, card));
    let can = v.gives.is_some();
    CraftOption {
        card_id: card.id.clone(),
        gives: v.gives,
        foil_gives: v.gives.map(|g| foil_gives(c, g)),
        costs: v.costs,
        spare: if can {
            spare.min(have.saturating_sub(shiny))
        } else {
            0
        },
        spare_foils: foils
            .filter(|_| can && spare > 0)
            .map(|f| {
                f.iter()
                    .filter(|(_, n)| **n > 0)
                    .map(|(k, n)| (k.clone(), (*n).min(spare)))
                    .collect()
            })
            .unwrap_or_default(),
        makeable: v.costs.is_some() && wanted(state, card, have),
    }
}

/// Whether another copy would be of any use to a player who pulled `have`.
fn wanted(state: &State, card: &Card, have: u32) -> bool {
    let p = &state.rules.packs;
    if packs::everyone_has(&state.rules, &card.id) || packs::campaign_only(&state.rules, &card.id) {
        return false;
    }
    match p.collection {
        CollectionMode::Unlock => have == 0,
        CollectionMode::Copies => copy_limit(state, card).is_none_or(|m| have < m.max(1)),
    }
}

/// What the player can craft; `None`: the game has no crafting.
pub fn status(state: &State, h: &Holdings) -> Option<CraftStatus> {
    let c = rules(state)?;
    Some(CraftStatus {
        name: c.name.clone(),
        icon: c.icon.clone(),
        dust: h.dust,
        cards: state
            .cards
            .iter()
            .filter(|x| x.deleted_at.is_none() && !kept_out(state, x))
            .map(|x| option(state, c, h, x))
            .collect(),
    })
}

/// Break copies down; the material gained. All of it happens or none.
pub fn break_down(state: &State, h: &mut Holdings, items: &[BreakDown]) -> CoreResult<u64> {
    let c = rules_or_refuse(state)?;
    if items.is_empty() {
        return Err(refuse("choose cards to break down"));
    }
    let mut next = h.clone();
    let mut gained = 0u64;
    for it in items {
        let card = live_card(state, &it.card_id)?;
        let o = option(state, c, &next, card);
        let Some(gives) = o.gives else {
            return Err(refuse(format!("{} cannot be broken down", card.name)));
        };
        let (spare, each) = match &it.foil {
            None => (o.spare, gives),
            Some(k) => (
                o.spare_foils.get(k).copied().unwrap_or(0),
                foil_gives(c, gives),
            ),
        };
        if it.count == 0 || it.count > spare {
            return Err(refuse(match spare {
                0 => format!("you have no spare copies of {}", card.name),
                1 => format!("you have only 1 spare copy of {}", card.name),
                n => format!("you have only {n} spare copies of {}", card.name),
            }));
        }
        let left = next.cards.entry(card.id.clone()).or_default();
        *left -= it.count;
        if *left == 0 {
            next.cards.remove(&card.id);
        }
        if let Some(k) = &it.foil {
            if let Some(f) = next.foils.get_mut(&card.id) {
                if let Some(n) = f.get_mut(k) {
                    *n -= it.count;
                }
                f.retain(|_, n| *n > 0);
                if f.is_empty() {
                    next.foils.remove(&card.id);
                }
            }
        }
        gained = gained.saturating_add(each as u64 * it.count as u64);
    }
    next.dust = next.dust.saturating_add(gained);
    *h = next;
    Ok(gained)
}

/// Every spare normal copy the player has. Foils are only broken down when
/// the player names them.
pub fn all_spares(state: &State, h: &Holdings) -> CoreResult<Vec<BreakDown>> {
    let c = rules_or_refuse(state)?;
    // Only true spares here, even when the game lets players break down
    // copies they still need.
    let c = CraftRules {
        any_copy: false,
        ..c.clone()
    };
    Ok(state
        .cards
        .iter()
        .filter(|x| x.deleted_at.is_none())
        .map(|x| option(state, &c, h, x))
        .filter(|o| o.spare > 0 && o.gives.unwrap_or(0) > 0)
        .map(|o| BreakDown {
            card_id: o.card_id,
            foil: None,
            count: o.spare,
        })
        .collect())
}

/// Make one normal copy of a card; its cost.
pub fn make(state: &State, h: &mut Holdings, card_id: &str) -> CoreResult<u32> {
    let c = rules_or_refuse(state)?;
    let card = live_card(state, card_id)?;
    let Some(cost) = value(state, c, card).costs else {
        return Err(refuse(format!("{} cannot be made", card.name)));
    };
    let have = h.cards.get(card_id).copied().unwrap_or(0);
    if !wanted(state, card, have) {
        return Err(refuse(format!(
            "you already have every copy of {} you can use",
            card.name
        )));
    }
    if h.dust < cost as u64 {
        return Err(refuse(format!(
            "{} costs {cost} {}; you have {}",
            card.name, c.name, h.dust
        )));
    }
    h.dust -= cost as u64;
    h.cards.insert(card_id.to_string(), have + 1);
    Ok(cost)
}

/// Something a player does on the Crafting screen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CraftAction {
    #[serde(rename_all = "camelCase")]
    BreakDown { items: Vec<BreakDown> },
    /// Break down every spare normal copy.
    AllSpares,
    #[serde(rename_all = "camelCase")]
    Make { card_id: String },
}

impl CraftAction {
    /// Do it; the material gained and spent.
    pub fn run(&self, state: &State, h: &mut Holdings) -> CoreResult<(u64, u32)> {
        match self {
            CraftAction::BreakDown { items } => Ok((break_down(state, h, items)?, 0)),
            CraftAction::AllSpares => {
                let items = all_spares(state, h)?;
                if items.is_empty() {
                    return Err(refuse("you have no spare copies to break down"));
                }
                Ok((break_down(state, h, &items)?, 0))
            }
            CraftAction::Make { card_id } => Ok((0, make(state, h, card_id)?)),
        }
    }
}

/// What crafting did, and what the player has now.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CraftOutcome {
    pub gained: u64,
    pub spent: u32,
    pub status: PackStatus,
    /// Pack test only: the pretend collection afterwards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<TestCollection>,
}
