//! Sealed and draft: a player builds a deck for one event from packs opened
//! for it, then plays computer rivals who did the same.
//!
//! - **Sealed**: the player opens the packs the game names
//!   ([`SealedRules`]) and builds a deck from them.
//! - **Draft**: every seat at the table opens a pack, takes one card and
//!   passes the rest; when the packs are empty the next round's packs are
//!   opened and passed the other way ([`DraftRules`]). The player sits at
//!   seat 0, computer drafters at the others.
//!
//! An event ([`LimitedEvent`]) is plain data, by card id. CardForge Player
//! keeps it by card key with the player's other files; the studio's test
//! screen keeps it in the screen. Cards of an event are only for that event:
//! they never join the player's collection, and the player's collection does
//! not limit an event's deck.

use crate::decks::{self, DeckEntry, DeckProblem, DeckReport, ProblemKind};
use crate::engine::ai::{AiLevel, AiProfile};
use crate::engine::bench::BenchSetup;
use crate::engine::{rng, GameDef, Seat};
use crate::error::{CoreError, CoreResult};
use crate::packs;
use crate::setup::cards::refs_of_kind;
use crate::setup::model::{CardPack, DeckRules, FieldKind, LimitedRules, DEFAULT_RARITY_WEIGHT};
use crate::setup::refs::State;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Computer players at a sealed event (each opens the same packs).
pub const SEALED_RIVALS: usize = 3;
/// Deck size for computer rivals when neither the event nor the game sets one.
const FALLBACK_DECK_SIZE: u32 = 40;
/// Share of a rival's deck that is opened cards when the game has free cards
/// (the rest are free cards, like lands).
const OPENED_SHARE: f64 = 0.575;

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitedMode {
    Sealed,
    Draft,
}

/// A computer player at the event and the cards it opened or picked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rival {
    pub name: String,
    pub pool: Vec<String>,
}

/// Where a draft is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftProgress {
    /// Pack id of each round, copied when the draft started.
    pub rounds: Vec<String>,
    /// The round being drafted (0-based); `rounds.len()` when done.
    pub round: usize,
    /// Picks taken this round by each seat.
    pub pick: u32,
    /// The pack in front of each seat (seat 0 is the player).
    pub packs: Vec<Vec<String>>,
}

impl DraftProgress {
    pub fn done(&self) -> bool {
        self.round >= self.rounds.len()
    }
}

/// One sealed or draft event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitedEvent {
    pub mode: LimitedMode,
    pub seed: u64,
    /// The player's cards, in the order they were opened or picked.
    pub pool: Vec<String>,
    pub rivals: Vec<Rival>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<DraftProgress>,
    /// The deck the player is building from the pool (and free cards).
    #[serde(default)]
    pub deck: Vec<DeckEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader_id: Option<String>,
    #[serde(default)]
    pub started_at: String,
}

impl LimitedEvent {
    /// The pool is complete: sealed at once, a draft once every pick is made.
    pub fn ready(&self) -> bool {
        self.draft.as_ref().is_none_or(DraftProgress::done)
    }
}

/// A different, repeatable seed for each part of an event.
fn sub_seed(seed: u64, a: u64, b: u64, c: u64) -> u64 {
    rng::seed(
        seed ^ a.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ c.wrapping_mul(0x1656_67B1_9E37_79F9),
    )
}

fn pack<'a>(state: &'a State, id: &str) -> CoreResult<&'a CardPack> {
    state
        .rules
        .packs
        .packs
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| refuse("a card pack used by sealed or draft is no longer in the game"))
}

fn rival_name(i: usize) -> String {
    format!("Rival {}", i + 1)
}

/// Start a sealed or draft event, as the game's rules set it up.
pub fn start(state: &State, mode: LimitedMode, seed: u64) -> CoreResult<LimitedEvent> {
    let rules = &state.rules.packs.limited;
    let rivals = match mode {
        LimitedMode::Sealed if !rules.sealed.enabled => {
            return Err(refuse("this game has no sealed events"));
        }
        LimitedMode::Draft if !rules.draft.enabled => {
            return Err(refuse("this game has no drafts"));
        }
        LimitedMode::Sealed => SEALED_RIVALS,
        LimitedMode::Draft => rules.draft.seats.clamp(2, 8) as usize - 1,
    };
    start_with(state, mode, seed, rivals)
}

/// [`start`] against any number of rivals, also in a game that offers the
/// packs only at tournaments.
pub(crate) fn start_with(
    state: &State,
    mode: LimitedMode,
    seed: u64,
    rivals: usize,
) -> CoreResult<LimitedEvent> {
    let rules = &state.rules.packs.limited;
    let mut ev = LimitedEvent {
        mode,
        seed,
        pool: vec![],
        rivals: vec![],
        draft: None,
        deck: vec![],
        leader_id: None,
        started_at: crate::fsutil::now_iso(),
    };
    match mode {
        LimitedMode::Sealed => {
            let s = &rules.sealed;
            for seat in 0..=rivals {
                let mut cards = vec![];
                let mut n = 0u64;
                for pc in &s.packs {
                    let p = pack(state, &pc.pack_id)?;
                    for _ in 0..pc.count {
                        cards.extend(packs::pull(state, p, sub_seed(seed, 1, seat as u64, n))?);
                        n += 1;
                    }
                }
                if seat == 0 {
                    ev.pool = cards;
                } else {
                    ev.rivals.push(Rival {
                        name: rival_name(seat - 1),
                        pool: cards,
                    });
                }
            }
        }
        LimitedMode::Draft => {
            let d = &rules.draft;
            if d.rounds.is_empty() {
                return Err(refuse("this game has no packs to draft"));
            }
            let seats = rivals + 1;
            ev.rivals = (0..seats - 1)
                .map(|i| Rival {
                    name: rival_name(i),
                    pool: vec![],
                })
                .collect();
            let mut progress = DraftProgress {
                rounds: d.rounds.clone(),
                round: 0,
                pick: 0,
                packs: vec![],
            };
            open_round(state, &mut progress, seed, seats)?;
            ev.draft = Some(progress);
        }
    }
    Ok(ev)
}

/// Open the current round's pack at every seat.
fn open_round(state: &State, d: &mut DraftProgress, seed: u64, seats: usize) -> CoreResult<()> {
    let p = pack(state, &d.rounds[d.round])?;
    d.packs = (0..seats)
        .map(|s| packs::pull(state, p, sub_seed(seed, 2 + d.round as u64, s as u64, 0)))
        .collect::<CoreResult<_>>()?;
    d.pick = 0;
    Ok(())
}

/// A card's elements (its element fields).
pub fn card_elements(state: &State, card_id: &str) -> Vec<String> {
    state
        .cards
        .iter()
        .find(|c| c.id == card_id)
        .and_then(|c| {
            state.card_type(&c.card_type_id).map(|t| {
                refs_of_kind(c, t, FieldKind::Element)
                    .into_iter()
                    .map(String::from)
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// What a computer drafter knows about cards: rarity weights by pack, the
/// AI's sense of a card's worth, and each card's elements.
struct Judge<'a> {
    state: &'a State,
    worth: Option<AiProfile>,
    elements: HashMap<String, Vec<String>>,
    rarity: HashMap<String, f64>,
}

impl<'a> Judge<'a> {
    fn new(state: &'a State) -> Self {
        let worth = GameDef::from_state(state)
            .ok()
            .map(|def| AiProfile::study(&def, &[]));
        let elements = state
            .cards
            .iter()
            .filter(|c| c.deleted_at.is_none())
            .map(|c| (c.id.clone(), card_elements(state, &c.id)))
            .collect();
        // Rarer cards (a lower weight in the packs they come from) score
        // higher: 0 for the commonest, up to 2 for the rarest.
        let mut weight: HashMap<String, u32> = HashMap::new();
        for p in &state.rules.packs.packs {
            for (id, w) in packs::odds(state, p) {
                let e = weight.entry(id).or_insert(w);
                *e = (*e).min(w);
            }
        }
        let max = weight
            .values()
            .copied()
            .max()
            .unwrap_or(DEFAULT_RARITY_WEIGHT)
            .max(1) as f64;
        let min = weight
            .values()
            .copied()
            .filter(|w| *w > 0)
            .min()
            .unwrap_or(DEFAULT_RARITY_WEIGHT)
            .max(1) as f64;
        let span = (max / min).ln();
        let rarity = weight
            .into_iter()
            .map(|(id, w)| {
                let r = if span > 0.0 {
                    2.0 * (max / (w.max(1) as f64)).ln() / span
                } else {
                    0.0
                };
                (id, r)
            })
            .collect();
        Judge {
            state,
            worth,
            elements,
            rarity,
        }
    }

    fn elements(&self, id: &str) -> &[String] {
        self.elements.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// How good a card is on its own.
    fn base(&self, id: &str) -> f64 {
        let r = self.rarity.get(id).copied().unwrap_or(0.0);
        let w = self.worth.as_ref().map(|p| p.card_worth(id)).unwrap_or(1.0);
        r + 0.25 * w.min(4.0)
    }

    /// The elements a pool leans to, best first, scored by its cards.
    fn leaning(&self, pool: &[String]) -> Vec<String> {
        let mut score: BTreeMap<&str, f64> = BTreeMap::new();
        for id in pool {
            for e in self.elements(id) {
                *score.entry(e.as_str()).or_default() += 1.0 + self.base(id);
            }
        }
        let mut v: Vec<(&str, f64)> = score.into_iter().collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        v.into_iter().map(|(e, _)| e.to_string()).collect()
    }

    /// Most elements a deck should mix: two, or fewer if the game says so.
    fn colors(&self) -> usize {
        self.state
            .rules
            .deck
            .max_elements
            .map(|n| n.clamp(1, 2) as usize)
            .unwrap_or(2)
    }

    /// A computer drafter's pick from `pack`, given what it took so far.
    fn pick(&self, pack: &[String], picked: &[String], r: &mut u64) -> usize {
        let lean = self.leaning(picked);
        let top: HashSet<&str> = lean
            .iter()
            .take(self.colors())
            .map(String::as_str)
            .collect();
        // Commit to its elements gradually over its first eight picks.
        let commit = if picked.len() < 3 {
            0.0
        } else {
            (picked.len() as f64 / 8.0).min(1.0)
        };
        let mut best = (0, f64::MIN);
        for (i, id) in pack.iter().enumerate() {
            let els = self.elements(id);
            let fit = if els.is_empty() {
                0.3
            } else if els.iter().all(|e| top.contains(e.as_str())) {
                1.0
            } else {
                -0.8 * els.iter().filter(|e| !top.contains(e.as_str())).count() as f64
            };
            let noise = rng::below(r, 1000) as f64 / 2000.0;
            let s = self.base(id) + commit * fit + noise;
            if s > best.1 {
                best = (i, s);
            }
        }
        best.0
    }
}

/// Take `card_id` from the player's pack, let every computer drafter pick,
/// and pass the packs on. Opens the next round when the packs are empty.
pub fn pick(state: &State, ev: &mut LimitedEvent, card_id: &str) -> CoreResult<()> {
    let seed = ev.seed;
    let d = ev
        .draft
        .as_mut()
        .ok_or_else(|| refuse("this event is not a draft"))?;
    if d.done() {
        return Err(refuse("the draft is over: build your deck"));
    }
    let at = d.packs[0]
        .iter()
        .position(|c| c == card_id)
        .ok_or_else(|| refuse("that card is not in your pack"))?;
    ev.pool.push(d.packs[0].remove(at));
    let judge = Judge::new(state);
    let seats = d.packs.len();
    loop {
        for s in 1..seats {
            if d.packs[s].is_empty() {
                continue;
            }
            let mut r = sub_seed(seed, 100 + d.round as u64, s as u64, d.pick as u64 + 1);
            let i = judge.pick(&d.packs[s], &ev.rivals[s - 1].pool, &mut r);
            let c = d.packs[s].remove(i);
            ev.rivals[s - 1].pool.push(c);
        }
        d.pick += 1;
        // Round 1 passes to the left (seat 0 to seat 1), round 2 to the
        // right, and so on.
        if d.round % 2 == 0 {
            d.packs.rotate_right(1);
        } else {
            d.packs.rotate_left(1);
        }
        if d.packs.iter().all(Vec::is_empty) {
            d.round += 1;
            if d.done() {
                d.packs = vec![vec![]; seats];
                return Ok(());
            }
            open_round(state, d, seed, seats)?;
        }
        // Packs that came out short can leave the player with nothing to
        // pick while others still have cards: the computers go on alone.
        if !d.packs[0].is_empty() {
            return Ok(());
        }
    }
}

/// Copies of each card in a pool.
fn counts(pool: &[String]) -> HashMap<&str, u32> {
    let mut m = HashMap::new();
    for id in pool {
        *m.entry(id.as_str()).or_default() += 1;
    }
    m
}

fn free_cards(state: &State) -> Vec<&str> {
    state
        .rules
        .packs
        .limited
        .deck
        .free_cards
        .iter()
        .filter(|id| {
            state
                .cards
                .iter()
                .any(|c| &c.id == *id && c.deleted_at.is_none())
        })
        .map(String::as_str)
        .collect()
}

/// The deck rules for an event's decks: the game's, with the event's size,
/// and without copy limits unless the game keeps them.
fn event_rules(state: &State, leader_id: Option<&str>) -> DeckRules {
    let l: &LimitedRules = &state.rules.packs.limited;
    let mut r = state.rules.deck.clone();
    if let Some(ls) = leader_id
        .filter(|_| r.leader.as_ref().is_some_and(|x| x.leader_stats))
        .and_then(|id| state.cards.iter().find(|c| c.id == id))
        .and_then(|c| crate::setup::leader::of_values(&c.values))
    {
        if let Some(n) = ls.deck_min_size {
            r.min_size = n;
        }
        if ls.deck_max_size.is_some() {
            r.max_size = ls.deck_max_size;
        }
    }
    if let Some(n) = l.deck.min_cards {
        r.min_size = n;
    }
    if l.deck.max_cards.is_some() || l.deck.min_cards.is_some() {
        r.max_size = l.deck.max_cards;
    }
    if !l.deck.keep_copy_limits {
        r.max_copies = None;
        r.max_copies_by_rarity.clear();
    }
    r
}

/// Check a deck built from a pool: the game's deck rules (with the event's
/// size), and no card more often than it is in the pool (free cards aside).
pub fn check_deck(
    state: &State,
    pool: &[String],
    cards: &[DeckEntry],
    leader_id: Option<&str>,
) -> DeckReport {
    let rules = event_rules(state, leader_id);
    let mut report = decks::check_with(state, &rules, cards, leader_id);
    if !state.rules.packs.limited.deck.keep_copy_limits {
        report.problems.retain(|p| p.kind != ProblemKind::Copies);
    }
    let have = counts(pool);
    let free: HashSet<&str> = free_cards(state).into_iter().collect();
    let mut wanted: BTreeMap<&str, u32> = BTreeMap::new();
    for e in cards {
        *wanted.entry(e.card_id.as_str()).or_default() += e.count;
    }
    if let Some(l) = leader_id.filter(|_| state.rules.deck.leader.is_some()) {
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
    let mut missing = vec![];
    for (id, n) in wanted {
        if free.contains(id) {
            continue;
        }
        match have.get(id).copied().unwrap_or(0) {
            0 => missing.push(id.to_string()),
            h if h < n => report.problems.push(DeckProblem {
                kind: ProblemKind::Pool,
                message: format!("{}: the deck has {n}, your pool has {h}", name(id)),
                card_ids: vec![id.to_string()],
            }),
            _ => {}
        }
    }
    if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(|id| name(id)).collect();
        report.problems.push(DeckProblem {
            kind: ProblemKind::Pool,
            message: format!("not in your pool: {}", names.join(", ")),
            card_ids: missing,
        });
    }
    report.valid = report.problems.is_empty();
    report
}

/// Build a deck from a pool on its own: the best cards of the pool's two
/// strongest elements (fewer if the game limits elements, or the leader's
/// elements in a game whose cards must match the leader), then free cards
/// to fill it, as a computer rival does. Also offered to players.
pub fn auto_deck(state: &State, pool: &[String]) -> (Vec<DeckEntry>, Option<String>) {
    let judge = Judge::new(state);
    let rules = event_rules(state, None);
    let mut sorted: Vec<&String> = pool.iter().collect();
    sorted.sort_by(|a, b| judge.base(b).total_cmp(&judge.base(a)).then(a.cmp(b)));
    sorted.dedup();

    // A leader (games with a leader rule): of the cards that may lead, the
    // one whose elements let the most of the pool's strength into the deck.
    let mut leader: Option<String> = None;
    let mut leader_colors: Option<HashSet<String>> = None;
    if state.rules.deck.leader.is_some() {
        let mut best = f64::MIN;
        for id in &sorted {
            let r = decks::check_with(state, &rules, &[], Some(id));
            if r.problems.iter().any(|p| p.kind == ProblemKind::Leader) {
                continue;
            }
            let allowed: HashSet<String> = r
                .leader
                .map(|l| l.allowed_elements.into_iter().collect())
                .unwrap_or_default();
            let score = judge.base(id)
                + pool
                    .iter()
                    .filter(|c| {
                        allowed.is_empty() || judge.elements(c).iter().all(|e| allowed.contains(e))
                    })
                    .map(|c| 1.0 + judge.base(c))
                    .sum::<f64>();
            if score > best {
                best = score;
                leader = Some((*id).clone());
                leader_colors = (!allowed.is_empty()).then_some(allowed);
            }
        }
    }
    let colors: HashSet<String> = match leader_colors {
        Some(c) => c,
        None => {
            let allowed = &state.rules.deck.allowed_elements;
            judge
                .leaning(pool)
                .into_iter()
                .filter(|e| allowed.is_empty() || allowed.contains(e))
                .take(judge.colors())
                .collect()
        }
    };
    let rules = event_rules(state, leader.as_deref());
    let target = if rules.min_size > 0 {
        rules.min_size
    } else {
        rules
            .max_size
            .unwrap_or(FALLBACK_DECK_SIZE)
            .min(FALLBACK_DECK_SIZE)
    } as usize;
    let fits = |id: &str| judge.elements(id).iter().all(|e| colors.contains(e));
    let free_fit: Vec<&str> = free_cards(state)
        .into_iter()
        .filter(|id| fits(id))
        .collect();

    // Build, check, and leave out any card the deck rules still object to
    // (an element cost the leader does not have, say), a few times over.
    let mut banned: HashSet<String> = HashSet::new();
    let mut entries = vec![];
    for _ in 0..6 {
        let mut left = counts(pool);
        if let Some(l) = &leader {
            if let Some(n) = left.get_mut(l.as_str()) {
                *n = n.saturating_sub(1);
            }
        }
        let free: Vec<&str> = free_fit
            .iter()
            .copied()
            .filter(|id| !banned.contains(*id))
            .collect();
        let opened_target = if free.is_empty() {
            target
        } else {
            ((target as f64) * OPENED_SHARE).round() as usize
        };
        let mut deck: Vec<String> = vec![];
        let mut take = |only_fitting: bool, deck: &mut Vec<String>, until: usize| {
            for id in &sorted {
                if deck.len() >= until {
                    break;
                }
                if banned.contains(id.as_str()) || (only_fitting && !fits(id)) {
                    continue;
                }
                let n = left.get_mut(id.as_str()).unwrap();
                while *n > 0 && deck.len() < until {
                    *n -= 1;
                    deck.push((*id).clone());
                }
            }
        };
        take(true, &mut deck, opened_target);
        if free.is_empty() {
            // No free cards to fill with: the next best cards of the pool.
            take(false, &mut deck, target);
        } else {
            let mut i = 0;
            while deck.len() < target {
                deck.push(free[i % free.len()].to_string());
                i += 1;
            }
        }
        let mut m: BTreeMap<String, u32> = BTreeMap::new();
        for id in deck {
            *m.entry(id).or_default() += 1;
        }
        entries = m
            .into_iter()
            .map(|(card_id, count)| DeckEntry { card_id, count })
            .collect::<Vec<_>>();
        let report = check_deck(state, pool, &entries, leader.as_deref());
        let offenders: Vec<String> = report
            .problems
            .iter()
            .filter(|p| {
                matches!(
                    p.kind,
                    ProblemKind::Element | ProblemKind::LeaderElement | ProblemKind::Section
                )
            })
            .flat_map(|p| p.card_ids.iter().cloned())
            .filter(|id| Some(id) != leader.as_ref() && !banned.contains(id))
            .collect();
        if offenders.is_empty() {
            break;
        }
        banned.extend(offenders);
    }
    // A pool too narrow for the rules (few cards of the leader's elements,
    // say) still gives a full deck: the rest of the pool, then any free
    // card. It may break an element rule; the player can fix theirs.
    let mut have: BTreeMap<String, u32> = entries
        .iter()
        .map(|e| (e.card_id.clone(), e.count))
        .collect();
    let mut size: usize = have.values().map(|n| *n as usize).sum();
    if size < target {
        let mut left = counts(pool);
        if let Some(l) = &leader {
            if let Some(n) = left.get_mut(l.as_str()) {
                *n = n.saturating_sub(1);
            }
        }
        for id in &sorted {
            let n = left.get(id.as_str()).copied().unwrap_or(0);
            let used = have.get(id.as_str()).copied().unwrap_or(0);
            let mut spare = n.saturating_sub(used);
            while spare > 0 && size < target {
                *have.entry((*id).clone()).or_default() += 1;
                spare -= 1;
                size += 1;
            }
        }
        let free = free_cards(state);
        let mut i = 0;
        while size < target && !free.is_empty() {
            *have.entry(free[i % free.len()].to_string()).or_default() += 1;
            i += 1;
            size += 1;
        }
        entries = have
            .into_iter()
            .map(|(card_id, count)| DeckEntry { card_id, count })
            .collect();
    }
    (entries, leader)
}

/// Keep the player's deck with the event (it may break the rules while it
/// is being built).
pub fn set_deck(
    state: &State,
    ev: &mut LimitedEvent,
    cards: Vec<DeckEntry>,
    leader_id: Option<String>,
) -> CoreResult<()> {
    if !ev.ready() {
        return Err(refuse("finish the draft before building a deck"));
    }
    let mut merged: BTreeMap<String, u32> = BTreeMap::new();
    for e in cards {
        if e.count == 0 {
            continue;
        }
        if !state.cards.iter().any(|c| c.id == e.card_id) {
            return Err(refuse("the deck has a card that is not in this game"));
        }
        let n = merged.entry(e.card_id).or_default();
        *n = (*n + e.count).min(999);
    }
    ev.deck = merged
        .into_iter()
        .map(|(card_id, count)| DeckEntry { card_id, count })
        .collect();
    ev.leader_id = leader_id.filter(|_| state.rules.deck.leader.is_some());
    Ok(())
}

/// What the player sees of a draft: only the pack in front of them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    /// 1-based.
    pub round: usize,
    pub rounds: usize,
    /// 1-based pick of this round.
    pub pick: u32,
    pub pack_id: Option<String>,
    pub pack: Vec<String>,
    /// This round's packs go to the left (to the next seat).
    pub pass_left: bool,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RivalView {
    pub index: usize,
    pub name: String,
    /// Cards it has.
    pub cards: usize,
    /// The elements its pool leans to, once the pool is complete.
    pub elements: Vec<String>,
}

/// An event as the player sees it. Rivals' cards and other seats' packs are
/// left out.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitedView {
    pub mode: LimitedMode,
    pub pool: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<DraftView>,
    pub ready: bool,
    pub deck: Vec<DeckEntry>,
    pub leader_id: Option<String>,
    pub free_cards: Vec<String>,
    pub rivals: Vec<RivalView>,
    pub report: DeckReport,
    pub started_at: String,
}

pub fn view(state: &State, ev: &LimitedEvent) -> LimitedView {
    let ready = ev.ready();
    let judge = Judge::new(state);
    LimitedView {
        mode: ev.mode,
        pool: ev.pool.clone(),
        draft: ev.draft.as_ref().map(|d| DraftView {
            round: (d.round + 1).min(d.rounds.len()),
            rounds: d.rounds.len(),
            pick: d.pick + 1,
            pack_id: d.rounds.get(d.round).cloned(),
            pack: d.packs.first().cloned().unwrap_or_default(),
            pass_left: d.round % 2 == 0,
            done: d.done(),
        }),
        ready,
        deck: ev.deck.clone(),
        leader_id: ev.leader_id.clone(),
        free_cards: free_cards(state).into_iter().map(String::from).collect(),
        rivals: ev
            .rivals
            .iter()
            .enumerate()
            .map(|(i, r)| RivalView {
                index: i,
                name: r.name.clone(),
                cards: r.pool.len(),
                elements: if ready {
                    judge
                        .leaning(&r.pool)
                        .into_iter()
                        .take(judge.colors())
                        .collect()
                } else {
                    vec![]
                },
            })
            .collect(),
        report: check_deck(state, &ev.pool, &ev.deck, ev.leader_id.as_deref()),
        started_at: ev.started_at.clone(),
    }
}

/// A match of the player's deck against a rival's deck (built from its own
/// pool). Refused while the player's deck breaks the rules.
pub fn match_setup(
    state: &State,
    ev: &LimitedEvent,
    rival: usize,
    level: AiLevel,
    player_name: &str,
) -> CoreResult<BenchSetup> {
    if !ev.ready() {
        return Err(refuse("finish the draft and build a deck first"));
    }
    let report = check_deck(state, &ev.pool, &ev.deck, ev.leader_id.as_deref());
    if let Some(p) = report.problems.first() {
        return Err(refuse(format!("your deck: {}", p.message)));
    }
    let r = ev
        .rivals
        .get(rival)
        .ok_or_else(|| refuse("there is no such rival at this event"))?;
    let (cards, leader) = auto_deck(state, &r.pool);
    let expand = |es: &[DeckEntry]| -> Vec<String> {
        es.iter()
            .flat_map(|e| std::iter::repeat_n(e.card_id.clone(), e.count as usize))
            .collect()
    };
    let rival_deck = expand(&cards);
    if rival_deck.is_empty() {
        return Err(refuse(format!("{} has no cards to play", r.name)));
    }
    let leaders = if state.rules.deck.leader.is_some() {
        vec![ev.leader_id.clone(), leader]
    } else {
        vec![]
    };
    Ok(BenchSetup {
        scenario: None,
        keep_decks: false,
        format: None,
        decks: vec![expand(&ev.deck), rival_deck],
        seed: None,
        first_player: None,
        developer: false,
        seats: vec![
            Seat {
                name: player_name.trim().chars().take(40).collect(),
                ..Seat::default()
            },
            Seat {
                name: r.name.clone(),
                ai: Some(level),
                ..Seat::default()
            },
        ],
        always_ask: false,
        leaders,
        secondary: vec![],
        opponents: vec![],
        background: Default::default(),
    })
}

/// Drop cards that are gone from the project (an event kept across a game
/// update, or a test event across edits). Returns how many were dropped.
pub fn tidy(state: &State, ev: &mut LimitedEvent) -> usize {
    let live: HashSet<&str> = state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| c.id.as_str())
        .collect();
    let mut dropped = 0;
    let mut keep = |v: &mut Vec<String>| {
        let before = v.len();
        v.retain(|id| live.contains(id.as_str()));
        dropped += before - v.len();
    };
    keep(&mut ev.pool);
    for r in &mut ev.rivals {
        keep(&mut r.pool);
    }
    if let Some(d) = &mut ev.draft {
        for p in &mut d.packs {
            keep(p);
        }
    }
    ev.deck.retain(|e| live.contains(e.card_id.as_str()));
    if ev.leader_id.as_deref().is_some_and(|l| !live.contains(l)) {
        ev.leader_id = None;
    }
    dropped
}

/// Rename every card of an event through `map` (card id to card key, or
/// back); cards the map does not know are dropped. CardForge Player stores
/// events by card key so they survive game updates.
pub fn rekey(ev: &mut LimitedEvent, map: &HashMap<String, String>) {
    let conv = |v: &mut Vec<String>| {
        *v = v.iter().filter_map(|id| map.get(id).cloned()).collect();
    };
    conv(&mut ev.pool);
    for r in &mut ev.rivals {
        conv(&mut r.pool);
    }
    if let Some(d) = &mut ev.draft {
        for p in &mut d.packs {
            conv(p);
        }
    }
    ev.deck = ev
        .deck
        .iter()
        .filter_map(|e| {
            map.get(&e.card_id).map(|k| DeckEntry {
                card_id: k.clone(),
                count: e.count,
            })
        })
        .collect();
    ev.leader_id = ev.leader_id.as_ref().and_then(|l| map.get(l).cloned());
}
