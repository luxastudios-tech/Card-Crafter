//! Card packs: opening packs to unlock cards, and what a player may put in
//! a deck when a game uses packs.
//!
//! Packs are part of the game rules ([`PackRules`]), so they travel with a
//! published game. What a player has pulled lives with the player (CardForge
//! Player keeps it by card key, see [`crate::player`]); this module works on
//! card ids and knows nothing about where the collection is stored.

use crate::crafting::{self, CraftAction, CraftOutcome, CraftStatus};
use crate::decks::{card_rarities, DeckEntry, DeckProblem, ProblemKind};
use crate::engine::rng;
use crate::error::{CoreError, CoreResult};
use crate::setup::cards::{kept_out, refs_of_kind};
use crate::setup::dates::Dates;
use crate::setup::model::{
    Card, CardPack, CollectionMode, FieldKind, FoilKind, GameRules, PackRules,
    DEFAULT_RARITY_WEIGHT,
};
use crate::setup::progression::PullGuarantee;
use crate::setup::refs::State;
use crate::setup::versions;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Most packs a player can open in one go.
pub const MAX_OPEN_AT_ONCE: u32 = 5;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// A card found only in campaigns.
pub fn campaign_only(rules: &GameRules, card_id: &str) -> bool {
    rules.campaigns.only_cards.iter().any(|c| c == card_id)
}

/// Every player has the card from the start.
pub fn everyone_has(rules: &GameRules, card_id: &str) -> bool {
    !campaign_only(rules, card_id)
        && (!rules.packs.enabled || rules.packs.unlocked_by_default(card_id))
}

/// Players may lack some cards: the game has packs, or cards only
/// campaigns give.
pub fn cards_can_be_locked(rules: &GameRules) -> bool {
    rules.packs.enabled || !rules.campaigns.only_cards.is_empty()
}

/// Copies of a card a player may use: `None` means as many as the deck
/// rules allow.
pub fn allowed_copies(game: &GameRules, card_id: &str, pulled: u32) -> Option<u32> {
    if everyone_has(game, card_id) {
        return None;
    }
    let rules = &game.packs;
    if !rules.enabled {
        return if pulled > 0 { None } else { Some(0) };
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

/// The card ids a pack can hold: every live card that fits its filter or is
/// in its set, or its own list of cards.
pub fn pool_ids(state: &State, pack: &CardPack) -> Vec<String> {
    let live = |fits: &dyn Fn(&Card) -> bool| {
        state
            .cards
            .iter()
            .filter(|c| c.deleted_at.is_none() && !kept_out(state, c) && fits(c))
            .map(|c| c.id.clone())
            .collect()
    };
    match (&pack.filter, &pack.set_id) {
        (Some(filter), _) => live(&|c| filter.fits(state, c)),
        (None, Some(set)) => live(&|c| in_set(state, c, set)),
        (None, None) => pack.cards.clone(),
    }
}

/// How likely each card of a pack is, as (card id, weight). Cards that are
/// gone or in the trash are left out.
pub fn odds(state: &State, pack: &CardPack) -> Vec<(String, u32)> {
    let mut seen = std::collections::HashSet::new();
    pool_ids(state, pack)
        .into_iter()
        .filter(|id| !campaign_only(&state.rules, id))
        .filter(|id| seen.insert(id.clone()))
        .filter_map(|id| {
            let card = state
                .cards
                .iter()
                .find(|c| c.id == id && c.deleted_at.is_none() && !kept_out(state, c))?;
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
    open_counting(state, pack_id, seed, &mut BTreeMap::new())
}

fn open_counting(
    state: &State,
    pack_id: &str,
    seed: u64,
    counters: &mut PackCounters,
) -> CoreResult<Vec<String>> {
    let rules = &state.rules.packs;
    if !rules.enabled {
        return Err(refuse("this game does not use card packs"));
    }
    let pack = rules
        .packs
        .iter()
        .find(|p| p.id == pack_id)
        .ok_or_else(|| CoreError::NotFound(format!("card pack {pack_id}")))?;
    pull_counting(state, pack, seed, counters)
}

/// Pull one pack of this kind, whether or not the game unlocks cards with
/// packs (sealed and draft use it too). It keeps the promises a pack makes
/// for every pack; promises over several packs need [`pull_counting`].
pub fn pull(state: &State, pack: &CardPack, seed: u64) -> CoreResult<Vec<String>> {
    pull_counting(state, pack, seed, &mut BTreeMap::new())
}

/// Packs opened since each of a pack's guarantees last came true, by
/// guarantee id.
pub type PackCounters = BTreeMap<String, u32>;

/// Pull one pack and keep its guarantees, counting the packs opened since
/// each last came true.
pub fn pull_counting(
    state: &State,
    pack: &CardPack,
    seed: u64,
    counters: &mut PackCounters,
) -> CoreResult<Vec<String>> {
    let mut out = pull_plain(state, pack, seed)?;
    if pack.guarantees.is_empty() {
        return Ok(out);
    }
    let pool = odds(state, pack);
    let has = |id: &str, g: &PullGuarantee| {
        state.cards.iter().find(|c| c.id == id).is_some_and(|c| {
            card_rarities(state, c)
                .iter()
                .any(|r| g.rarity_ids.contains(r))
        })
    };
    // Its own stream of the seed, so the other cards stay as they were.
    let mut r = rng::seed(seed ^ 0x2c71_93d5_6e0a_48bf);
    // Cards that keep an earlier promise are never swapped out for a later one.
    let mut kept = vec![false; out.len()];
    for g in &pack.guarantees {
        let since = counters.get(&g.id).copied().unwrap_or(0);
        let mut found = 0;
        for (i, id) in out.iter().enumerate() {
            if found < g.count && has(id, g) {
                kept[i] = true;
                found += 1;
            }
        }
        if since.saturating_add(1) >= g.every {
            while found < g.count {
                let mut choices: Vec<(&str, u64)> = pool
                    .iter()
                    .filter(|(id, _)| has(id, g))
                    .filter(|(id, _)| !pack.no_duplicates || !out.contains(id))
                    .map(|(id, w)| (id.as_str(), *w as u64))
                    .collect();
                // A rarity weighing 0 comes only through its guarantee.
                if choices.iter().all(|(_, w)| *w == 0) {
                    choices.iter_mut().for_each(|(_, w)| *w = 1);
                } else {
                    choices.retain(|(_, w)| *w > 0);
                }
                if choices.is_empty() {
                    break;
                }
                let total = choices.iter().map(|(_, w)| w).sum();
                let mut pick = rng::below(&mut r, total);
                let mut i = 0;
                while pick >= choices[i].1 {
                    pick -= choices[i].1;
                    i += 1;
                }
                let id = choices[i].0.to_string();
                if out.len() < pack.cards_per_pack as usize {
                    // A pack that ran out of different cards has room left.
                    out.push(id);
                    kept.push(true);
                } else if let Some(slot) = (0..out.len()).rev().find(|s| !kept[*s]) {
                    out[slot] = id;
                    kept[slot] = true;
                } else {
                    break;
                }
                found += 1;
            }
        }
        if g.every > 1 {
            if found >= g.count {
                counters.remove(&g.id);
            } else {
                // Stays due until a pack can keep it.
                counters.insert(g.id.clone(), since.saturating_add(1).min(g.every));
            }
        }
    }
    Ok(out)
}

fn pull_plain(state: &State, pack: &CardPack, seed: u64) -> CoreResult<Vec<String>> {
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
    let rules = &state.rules;
    if !cards_can_be_locked(rules) {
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
    let (from_campaigns, locked): (Vec<String>, Vec<String>) =
        locked.into_iter().partition(|id| campaign_only(rules, id));
    if !from_campaigns.is_empty() {
        let names: Vec<String> = from_campaigns.iter().map(|id| name(id)).collect();
        out.push(DeckProblem {
            kind: ProblemKind::Locked,
            message: format!("found only in a campaign: {}", names.join(", ")),
            card_ids: from_campaigns,
        });
    }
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

/// What a player owns that packs and crafting change, by card id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Holdings {
    /// Copies pulled or made.
    pub cards: HashMap<String, u32>,
    /// Of those, foil copies.
    pub foils: FoilCopies,
    /// Pack id -> packs opened since each guarantee last came true.
    pub guarantees: BTreeMap<String, PackCounters>,
    /// The crafting material.
    pub dust: u64,
}

/// How close a promise over several packs is.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GuaranteeStatus {
    pub pack_id: String,
    pub guarantee_id: String,
    /// Packs opened since it last came true.
    pub since: u32,
    /// It comes true within this many more packs (1: the next one).
    pub within: u32,
}

/// Every promise that stretches over several packs, and how close it is.
pub fn guarantee_status(state: &State, h: &Holdings) -> Vec<GuaranteeStatus> {
    let mut out = vec![];
    for p in &state.rules.packs.packs {
        for g in p.guarantees.iter().filter(|g| g.every > 1) {
            let since = h
                .guarantees
                .get(&p.id)
                .and_then(|c| c.get(&g.id))
                .copied()
                .unwrap_or(0)
                .min(g.every);
            out.push(GuaranteeStatus {
                pack_id: p.id.clone(),
                guarantee_id: g.id.clone(),
                since,
                within: (g.every - since).max(1),
            });
        }
    }
    out
}

pub fn ownership(
    state: &State,
    pulled: &HashMap<String, u32>,
    foils: &FoilCopies,
) -> Vec<CardOwnership> {
    state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none() && !kept_out(state, c))
        .map(|c| {
            let n = pulled.get(&c.id).copied().unwrap_or(0);
            CardOwnership {
                card_id: c.id.clone(),
                foils: foils.get(&c.id).cloned().unwrap_or_default(),
                pulled: n,
                allowed: allowed_copies(&state.rules, &c.id, n),
            }
        })
        .collect()
}

/// The Packs screen: the game's pack settings and what the player owns.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackStatus {
    pub enabled: bool,
    /// Players can lack cards, from packs or from campaigns.
    pub some_locked: bool,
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
    /// Promises over several packs, and how close each is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guarantees: Vec<GuaranteeStatus>,
    /// Games with crafting: the player's material and each card's amounts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crafting: Option<CraftStatus>,
    /// The game's other currencies.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub money: Vec<crate::progress::Money>,
    /// Pack id -> packs from rewards, to open at no cost.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub granted: BTreeMap<String, u32>,
}

/// A deck for sale, as the shop shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShopDeckView {
    pub deck_id: String,
    pub name: String,
    pub description: String,
    pub price: u32,
    /// The currency of `price`; empty: the shop's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub currency: String,
    /// Cards in the deck, counting copies.
    pub card_count: u32,
    /// The card shown on the deck box: its leader, else its first card.
    pub cover_card_id: Option<String>,
    /// Each card of the deck once.
    pub card_ids: Vec<String>,
    pub bought: bool,
    /// On sale only on these days.
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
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
/// random seeds and add the cards to what the player owns. Nothing is
/// added when any pack cannot be opened.
pub fn open_into(
    state: &State,
    pack_id: &str,
    count: u32,
    owned: &mut Holdings,
) -> CoreResult<Vec<Vec<PulledCard>>> {
    if !(1..=MAX_OPEN_AT_ONCE).contains(&count) {
        return Err(refuse(format!(
            "open 1 to {MAX_OPEN_AT_ONCE} packs at a time"
        )));
    }
    let rules = &state.rules.packs;
    let mut pulls = vec![];
    let mut counters = owned.guarantees.get(pack_id).cloned().unwrap_or_default();
    for _ in 0..count {
        let seed = random_seed();
        let ids = open_counting(state, pack_id, seed, &mut counters)?;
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
    if counters.is_empty() {
        owned.guarantees.remove(pack_id);
    } else {
        owned.guarantees.insert(pack_id.to_string(), counters);
    }
    let Holdings {
        cards: pulled,
        foils,
        ..
    } = owned;
    Ok(pulls
        .into_iter()
        .map(|ids| {
            ids.into_iter()
                .map(|(id, (foil, version))| {
                    let n = pulled.entry(id.clone()).or_default();
                    let before = allowed_copies(&state.rules, &id, *n);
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
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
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
    /// Pack id -> guarantee id -> packs since it last came true.
    #[serde(default)]
    pub guarantees: BTreeMap<String, PackCounters>,
    /// The crafting material.
    #[serde(default)]
    pub dust: u64,
}

impl TestCollection {
    pub fn holdings(&self) -> Holdings {
        Holdings {
            cards: self.cards.clone(),
            foils: self.foils.clone(),
            guarantees: self.guarantees.clone(),
            dust: self.dust,
        }
    }

    fn with(&self, h: Holdings) -> TestCollection {
        TestCollection {
            cards: h.cards,
            foils: h.foils,
            guarantees: h.guarantees,
            dust: h.dust,
            packs_opened: self.packs_opened,
        }
    }
}

/// What a player with this collection would see on the Packs screen.
pub fn test_status(state: &State, collection: &TestCollection) -> PackStatus {
    PackStatus {
        enabled: state.rules.packs.enabled,
        some_locked: cards_can_be_locked(&state.rules),
        packs_opened: collection.packs_opened,
        cards: ownership(state, &collection.cards, &collection.foils),
        packs_to_open: None,
        earning: state.rules.packs.earning.clone(),
        currency: None,
        bought_decks: vec![],
        shop_decks: vec![],
        guarantees: guarantee_status(state, &collection.holdings()),
        crafting: crafting::status(state, &collection.holdings()),
        money: vec![],
        granted: Default::default(),
    }
}

/// Crafting on a pretend collection: the collection afterwards.
pub fn test_craft(
    state: &State,
    collection: &TestCollection,
    action: &CraftAction,
) -> CoreResult<CraftOutcome> {
    let mut h = collection.holdings();
    let (gained, spent) = action.run(state, &mut h)?;
    let next = collection.with(h);
    Ok(CraftOutcome {
        gained,
        spent,
        status: test_status(state, &next),
        collection: Some(next),
    })
}

/// Open packs into a pretend collection, the same way CardForge Player
/// opens them for a player of the published game.
pub fn test_open(
    state: &State,
    collection: &TestCollection,
    pack_id: &str,
    count: u32,
) -> CoreResult<PackOpening> {
    let mut owned = collection.holdings();
    let packs = open_into(state, pack_id, count, &mut owned)?;
    let mut next = collection.with(owned);
    next.packs_opened += count as u64;
    Ok(PackOpening {
        pack_id: pack_id.to_string(),
        cards: packs.iter().flatten().cloned().collect(),
        packs,
        status: test_status(state, &next),
    })
}
