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
use crate::setup::cards::refs_of_kind;
use crate::setup::model::{
    Card, CardPack, CollectionMode, FieldKind, FoilKind, PackRules, DEFAULT_RARITY_WEIGHT,
};
use crate::setup::refs::State;
use crate::setup::versions;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Most packs a player can open in one go.
pub const MAX_OPEN_AT_ONCE: u32 = 5;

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

/// Whether a card belongs to a set (through any set field of its type).
pub fn in_set(state: &State, card: &Card, set_id: &str) -> bool {
    state
        .card_type(&card.card_type_id)
        .is_some_and(|t| refs_of_kind(card, t, FieldKind::CardSet).contains(&set_id))
}

/// The card ids a pack can hold: every live card of its set, or its own
/// list of cards.
pub fn pool_ids(state: &State, pack: &CardPack) -> Vec<String> {
    match &pack.set_id {
        Some(set) => state
            .cards
            .iter()
            .filter(|c| c.deleted_at.is_none() && in_set(state, c, set))
            .map(|c| c.id.clone())
            .collect(),
        None => pack.cards.clone(),
    }
}

/// How likely each card of a pack is, as (card id, weight). Cards that are
/// gone or in the trash are left out.
pub fn odds(state: &State, pack: &CardPack) -> Vec<(String, u32)> {
    let mut seen = std::collections::HashSet::new();
    pool_ids(state, pack)
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .filter_map(|id| {
            let card = state
                .cards
                .iter()
                .find(|c| c.id == id && c.deleted_at.is_none())?;
            let rarities = card_rarities(state, card);
            let w = rarities
                .iter()
                .find_map(|r| pack.rarity_weights.get(r).copied())
                .unwrap_or(DEFAULT_RARITY_WEIGHT);
            Some((id, w))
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
    pull(state, pack, seed)
}

/// Pull one pack of this kind, whether or not the game unlocks cards with
/// packs (sealed and draft use it too).
pub fn pull(state: &State, pack: &CardPack, seed: u64) -> CoreResult<Vec<String>> {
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

/// Which pulled cards come out foil, and as which kind (`None`: normal).
/// Uses its own stream of the seed, so the cards pulled stay the same
/// whether or not a pack has foils.
pub fn roll_foils(
    rules: &PackRules,
    pack: &CardPack,
    cards: usize,
    seed: u64,
) -> Vec<Option<String>> {
    let kinds: Vec<&FoilKind> = rules
        .foils
        .iter()
        .filter(|f| f.weight > 0 && (pack.foil_kinds.is_empty() || pack.foil_kinds.contains(&f.id)))
        .collect();
    if kinds.is_empty() || pack.foil_chance <= 0.0 {
        return vec![None; cards];
    }
    let mut r = rng::seed(seed ^ 0x5f01_1c4a_7d3e_0b29);
    let total: u64 = kinds.iter().map(|k| k.weight as u64).sum();
    (0..cards)
        .map(|_| {
            // Chances in hundredths of a percent.
            let roll = rng::below(&mut r, 10_000) as f64;
            if roll >= pack.foil_chance * 100.0 {
                return None;
            }
            let mut pick = rng::below(&mut r, total);
            for k in &kinds {
                if pick < k.weight as u64 {
                    return Some(k.id.clone());
                }
                pick -= k.weight as u64;
            }
            None
        })
        .collect()
}

/// Which version of its card each pulled copy is (`None`: the main card), by
/// the versions' pack chances. Its own stream of the seed, like foils.
pub fn roll_versions(state: &State, cards: &[String], seed: u64) -> Vec<Option<String>> {
    let mut r = rng::seed(seed ^ 0x3a7e_55c0_91b4_ee17);
    cards
        .iter()
        .map(|id| {
            // Chances in hundredths of a percent; always rolled, so one card's
            // versions do not change what the next card gets.
            let mut roll = rng::below(&mut r, 10_000) as f64;
            let card = state.cards.iter().find(|c| &c.id == id)?;
            for v in versions::of_values(&card.values) {
                let chance = v.pack_chance * 100.0;
                if roll < chance {
                    return Some(v.id);
                }
                roll -= chance;
            }
            None
        })
        .collect()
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
    /// Copies pulled from packs (foils included).
    pub pulled: u32,
    /// Of those, foils and other versions by print (see [`versions`]): a
    /// foil kind id for a foil of the main card.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub foils: BTreeMap<String, u32>,
    /// Copies the player may use; `None`: as many as the deck rules allow.
    pub allowed: Option<u32>,
}

/// Copies a player owns that are not plain: card id -> print -> copies. A
/// foil of the main card is its foil kind id; versions are `v:<id>` and
/// `v:<id>+<foil kind id>` (see [`versions`]).
pub type FoilCopies = HashMap<String, BTreeMap<String, u32>>;

pub fn ownership(
    state: &State,
    pulled: &HashMap<String, u32>,
    foils: &FoilCopies,
) -> Vec<CardOwnership> {
    state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| {
            let n = pulled.get(&c.id).copied().unwrap_or(0);
            CardOwnership {
                card_id: c.id.clone(),
                foils: foils.get(&c.id).cloned().unwrap_or_default(),
                pulled: n,
                allowed: allowed_copies(&state.rules.packs, &c.id, n),
            }
        })
        .collect()
}

/// The Packs screen: the game's pack settings and what the player owns.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackStatus {
    pub enabled: bool,
    pub packs_opened: u64,
    pub cards: Vec<CardOwnership>,
    /// Earned packs waiting to be opened; `None` when packs are opened
    /// freely (and in CardForge's pack test, which never limits opening).
    pub packs_to_open: Option<u64>,
    /// The game's earning settings (default when packs are opened freely).
    pub earning: crate::setup::model::PackEarning,
    /// The player's money in the shop's currency; `None` without a shop
    /// (and in the pack test).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<u64>,
    /// Shop decks the player bought, by deck id in the installed game.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bought_decks: Vec<String>,
    /// The decks the shop sells, in its order (games with a shop).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shop_decks: Vec<ShopDeckView>,
}

/// A deck for sale, as the shop shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShopDeckView {
    pub deck_id: String,
    pub name: String,
    pub description: String,
    pub price: u32,
    /// Cards in the deck, counting copies.
    pub card_count: u32,
    /// The card shown on the deck box: its leader, else its first card.
    pub cover_card_id: Option<String>,
    /// Each card of the deck once.
    pub card_ids: Vec<String>,
    pub bought: bool,
}

/// One card out of an opened pack.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PulledCard {
    pub card_id: String,
    /// The foil kind this copy came out as; `None`: a normal copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foil: Option<String>,
    /// The card's version this copy is; `None`: the main card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The player could not use this card before.
    pub new: bool,
    /// Copies pulled so far, this one included.
    pub pulled: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackOpening {
    pub pack_id: String,
    /// Every card pulled, in order.
    pub cards: Vec<PulledCard>,
    /// The same cards, pack by pack (one entry per pack opened).
    pub packs: Vec<Vec<PulledCard>>,
    pub status: PackStatus,
}

/// Open `count` packs of one kind (1 to [`MAX_OPEN_AT_ONCE`]) with fresh
/// random seeds and add the cards to `pulled` (card id -> copies). Nothing
/// is added when any pack cannot be opened.
pub fn open_into(
    state: &State,
    pack_id: &str,
    count: u32,
    pulled: &mut HashMap<String, u32>,
    foils: &mut FoilCopies,
) -> CoreResult<Vec<Vec<PulledCard>>> {
    if !(1..=MAX_OPEN_AT_ONCE).contains(&count) {
        return Err(refuse(format!(
            "open 1 to {MAX_OPEN_AT_ONCE} packs at a time"
        )));
    }
    let rules = &state.rules.packs;
    let mut pulls = vec![];
    for _ in 0..count {
        let seed = random_seed();
        let ids = open(state, pack_id, seed)?;
        let pack = rules.packs.iter().find(|p| p.id == pack_id);
        let shine = pack
            .map(|p| roll_foils(rules, p, ids.len(), seed))
            .unwrap_or_else(|| vec![None; ids.len()]);
        let which = roll_versions(state, &ids, seed);
        pulls.push(
            ids.into_iter()
                .zip(shine.into_iter().zip(which))
                .collect::<Vec<_>>(),
        );
    }
    Ok(pulls
        .into_iter()
        .map(|ids| {
            ids.into_iter()
                .map(|(id, (foil, version))| {
                    let n = pulled.entry(id.clone()).or_default();
                    let before = allowed_copies(rules, &id, *n);
                    *n = n.saturating_add(1);
                    if let Some(k) = versions::print_key(version.as_deref(), foil.as_deref()) {
                        *foils.entry(id.clone()).or_default().entry(k).or_default() += 1;
                    }
                    PulledCard {
                        card_id: id,
                        foil,
                        version,
                        new: before == Some(0),
                        pulled: *n,
                    }
                })
                .collect()
        })
        .collect())
}

/// A pretend player collection for testing packs in CardForge: kept by
/// the screen, never stored in the project.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TestCollection {
    /// Copies pulled, by card id.
    #[serde(default)]
    pub cards: HashMap<String, u32>,
    /// Copies that are not plain, by card id then print.
    #[serde(default)]
    pub foils: FoilCopies,
    #[serde(default)]
    pub packs_opened: u64,
}

/// What a player with this collection would see on the Packs screen.
pub fn test_status(state: &State, collection: &TestCollection) -> PackStatus {
    PackStatus {
        enabled: state.rules.packs.enabled,
        packs_opened: collection.packs_opened,
        cards: ownership(state, &collection.cards, &collection.foils),
        packs_to_open: None,
        earning: state.rules.packs.earning.clone(),
        currency: None,
        bought_decks: vec![],
        shop_decks: vec![],
    }
}

/// Open packs into a pretend collection, the same way CardForge Player
/// opens them for a player of the published game.
pub fn test_open(
    state: &State,
    collection: &TestCollection,
    pack_id: &str,
    count: u32,
) -> CoreResult<PackOpening> {
    let mut next = collection.clone();
    let packs = open_into(state, pack_id, count, &mut next.cards, &mut next.foils)?;
    next.packs_opened += count as u64;
    Ok(PackOpening {
        pack_id: pack_id.to_string(),
        cards: packs.iter().flatten().cloned().collect(),
        packs,
        status: test_status(state, &next),
    })
}
