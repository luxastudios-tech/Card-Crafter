//! Card packs: opening packs to unlock cards, and what a player may put in
//! a deck when a game uses packs.
//!
//! Packs are part of the game rules ([`PackRules`]), so they travel with a
//! published game. What a player has pulled lives with the player (CardForge
//! Player keeps it by card key, see [`crate::player`]); this module works on
//! card ids and knows nothing about where the collection is stored.

use crate::decks::{card_rarities, DeckEntry, DeckProblem, ProblemKind};
use crate::engine::rng;
use crate::error::{CoreError, CoreResult};
use crate::setup::model::{CardPack, CollectionMode, PackRules, DEFAULT_RARITY_WEIGHT};
use crate::setup::refs::State;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// Copies of a card a player may use: `None` means as many as the deck
/// rules allow.
pub fn allowed_copies(rules: &PackRules, card_id: &str, pulled: u32) -> Option<u32> {
    if rules.unlocked_by_default(card_id) {
        return None;
    }
    match rules.collection {
        CollectionMode::Unlock if pulled > 0 => None,
        CollectionMode::Unlock => Some(0),
        CollectionMode::Copies => Some(pulled),
    }
}

/// How likely each card of a pack is, as (card id, weight). Cards that are
/// gone or in the trash are left out.
pub fn odds(state: &State, pack: &CardPack) -> Vec<(String, u32)> {
    let mut seen = std::collections::HashSet::new();
    pack.cards
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .filter_map(|id| {
            let card = state
                .cards
                .iter()
                .find(|c| &c.id == id && c.deleted_at.is_none())?;
            let rarities = card_rarities(state, card);
            let w = rarities
                .iter()
                .find_map(|r| pack.rarity_weights.get(r).copied())
                .unwrap_or(DEFAULT_RARITY_WEIGHT);
            Some((id.clone(), w))
        })
        .collect()
}

/// Pull one pack: card ids, in the order they come out. `seed` is any
/// number (a fresh random one for a real opening).
pub fn open(state: &State, pack_id: &str, seed: u64) -> CoreResult<Vec<String>> {
    let rules = &state.rules.packs;
    if !rules.enabled {
        return Err(refuse("this game does not use card packs"));
    }
    let pack = rules
        .packs
        .iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| CoreError::NotFound(format!("card pack {pack_id}")))?;
    let mut pool = odds(state, pack);
    pool.retain(|(_, w)| *w > 0);
    if pool.is_empty() {
        return Err(refuse(format!(
            "the pack \"{}\" has no cards that can be pulled",
            pack.name
        )));
    }
    let mut r = rng::seed(seed);
    let mut out = vec![];
    for _ in 0..pack.cards_per_pack {
        if pool.is_empty() {
            break;
        }
        let total: u64 = pool.iter().map(|(_, w)| *w as u64).sum();
        let mut pick = rng::below(&mut r, total);
        let mut i = 0;
        while pick >= pool[i].1 as u64 {
            pick -= pool[i].1 as u64;
            i += 1;
        }
        out.push(pool[i].0.clone());
        if pack.no_duplicates {
            pool.remove(i);
        }
    }
    Ok(out)
}

/// A fresh random seed for an opening.
pub fn random_seed() -> u64 {
    let mut b = [0u8; 8];
    if getrandom::fill(&mut b).is_err() {
        return std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
    }
    u64::from_le_bytes(b)
}

/// Problems with a deck's cards for a player who has pulled `pulled`
/// (card id -> copies). Empty when the game does not use packs.
pub fn deck_problems(
    state: &State,
    cards: &[DeckEntry],
    leader: Option<&str>,
    pulled: &HashMap<String, u32>,
) -> Vec<DeckProblem> {
    let rules = &state.rules.packs;
    if !rules.enabled {
        return vec![];
    }
    let mut wanted: BTreeMap<&str, u32> = BTreeMap::new();
    for e in cards {
        *wanted.entry(e.card_id.as_str()).or_default() += e.count;
    }
    if let Some(l) = leader.filter(|_| state.rules.deck.leader.is_some()) {
        *wanted.entry(l).or_default() += 1;
    }
    let name = |id: &str| {
        state
            .cards
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "an unknown card".into())
    };
    let mut locked = vec![];
    let mut short = vec![];
    for (id, n) in wanted {
        match allowed_copies(rules, id, pulled.get(id).copied().unwrap_or(0)) {
            None => {}
            Some(0) => locked.push(id.to_string()),
            Some(have) if have < n => short.push((id.to_string(), have, n)),
            Some(_) => {}
        }
    }
    let mut out = vec![];
    if !locked.is_empty() {
        let names: Vec<String> = locked.iter().map(|id| name(id)).collect();
        out.push(DeckProblem {
            kind: ProblemKind::Locked,
            message: format!(
                "not unlocked yet (open packs to get {}): {}",
                if locked.len() == 1 { "it" } else { "them" },
                names.join(", ")
            ),
            card_ids: locked,
        });
    }
    for (id, have, n) in short {
        out.push(DeckProblem {
            kind: ProblemKind::Locked,
            message: format!("{}: the deck has {n}, you own {have}", name(&id)),
            card_ids: vec![id],
        });
    }
    out
}

/// What the Player shows on its Packs screen for one card of a game.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CardOwnership {
    pub card_id: String,
    /// Copies pulled from packs.
    pub pulled: u32,
    /// Copies the player may use; `None`: as many as the deck rules allow.
    pub allowed: Option<u32>,
}

pub fn ownership(state: &State, pulled: &HashMap<String, u32>) -> Vec<CardOwnership> {
    state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| {
            let n = pulled.get(&c.id).copied().unwrap_or(0);
            CardOwnership {
                card_id: c.id.clone(),
                pulled: n,
                allowed: allowed_copies(&state.rules.packs, &c.id, n),
            }
        })
        .collect()
}
