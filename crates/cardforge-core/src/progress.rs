//! What a player of a published game has besides cards: other currencies,
//! looks, titles, and how far they are with achievements and quests. The
//! definitions are [`crate::setup::goals`]; this is each player's side of
//! them, kept in the same file as the collection so a reward and what
//! earned it are saved together or not at all.

use crate::error::CoreResult;
use crate::fsutil::{now_iso, write_json_atomic};
use crate::player::{refuse, CollectionStore, Library, PlayerDeck};
use crate::project::Project;
use crate::setup::cards::{kept_out, refs_of_kind};
use crate::setup::dates::{day_text, today, Dates, NO_END};
use crate::setup::goals::{
    CardPick, DeckStyle, GameCurrency, Goal, GoalKind, Look, LookKind, ProgressionRules, Reward,
};
use crate::setup::model::{Card, FieldKind, GameRules};
use crate::setup::refs::State;
use crate::stats::{MatchFacts, Outcome};
use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Match keys remembered so a match counts once.
const MAX_MATCHES: usize = 200;
/// Unread news kept for the player.
const MAX_NEWS: usize = 50;
/// A computer clock this far behind the quest board was wrong before: the
/// board starts again.
const CLOCK_SLIP_DAYS: i64 = 31;

/// How far along one achievement or quest is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GoalState {
    pub id: String,
    pub n: u32,
    /// When it was reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
}

/// The quests a player has now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QuestBoard {
    /// The day and the week (its Monday) the quests are for, `2026-12-22`.
    pub day: String,
    pub week: String,
    pub daily: Vec<GoalState>,
    pub weekly: Vec<GoalState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NewsKind {
    Match,
    Achievement,
    Quest,
    Tournament,
    /// A campaign battle was won.
    Campaign,
    /// A run ended.
    Run,
    /// An event's quest was done.
    Event,
    /// A prize on a reward track.
    Track,
    /// A login gift.
    Gift,
    /// An event is over and what was left of its currency turned into another.
    Leftover,
}

/// Something the player was given, to tell them about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct News {
    pub kind: NewsKind,
    /// The achievement's or quest's name.
    pub name: String,
    pub rewards: Vec<Reward>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ProgressStore {
    /// Currency id -> amount (the shop's currency is kept with the packs).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub wallet: BTreeMap<String, u64>,
    /// Currency id -> last day of the event its amount is from, for
    /// currencies that run out.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub looks: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub titles: BTreeSet<String>,
    /// Pack id -> packs to open at no cost.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub packs: BTreeMap<String, u32>,
    /// Unlock Pack id -> packs to open.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub unlocks: BTreeMap<String, u32>,
    /// Bonus codes used, by id.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub codes: BTreeSet<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<GoalState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<QuestBoard>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub matches: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub news: Vec<News>,
    /// Events, login gifts and reward tracks.
    #[serde(skip_serializing_if = "crate::live::LiveStore::is_empty")]
    pub live: crate::live::LiveStore,
}

impl ProgressStore {
    pub fn is_empty(&self) -> bool {
        *self == ProgressStore::default()
    }
}

/// An amount of one of the game's currencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    /// Empty: the shop's currency.
    pub id: String,
    pub name: String,
    pub icon: String,
    pub amount: u64,
    /// The last day of its event.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub until: String,
    /// Its event is not on, and the player has none: nothing to show.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
}

/// A currency that is gone after its event.
fn event<'a>(rules: &'a GameRules, id: &str) -> Option<&'a GameCurrency> {
    (rules.progression.currencies.iter()).find(|c| c.expires && c.id == id)
}

impl CollectionStore {
    /// What the player has of a currency; `None`: the game does not use it.
    pub(crate) fn balance(&self, rules: &GameRules, id: &str) -> Option<u64> {
        let c = rules.currency(id)?;
        if let Some(e) = event(rules, id) {
            let Some(run) = e.dates.running(today()) else {
                return Some(0);
            };
            // An amount from an earlier event is gone, and this one starts anew.
            if !self.is_from(id, &run) {
                return Some(c.starting as u64);
            }
        }
        let have = if id.is_empty() {
            self.currency
        } else {
            self.progress.wallet.get(id).copied()
        };
        Some(have.unwrap_or(c.starting as u64))
    }

    /// Whether what the player has of an event's currency is from `run`.
    fn is_from(&self, id: &str, run: &Dates) -> bool {
        (self.progress.events.get(id)).is_some_and(|last| *last >= run.from)
    }

    /// Turn what is left of currencies whose event is over into what the
    /// creator chose, and tell the player.
    pub(crate) fn settle(&mut self, rules: &GameRules) {
        let day = today();
        for c in rules.progression.currencies.iter().filter(|c| c.expires) {
            let (Some(x), Some(last)) = (&c.converts, self.progress.events.get(&c.id)) else {
                continue;
            };
            let still_on = (c.dates.running(day)).is_some_and(|run| self.is_from(&c.id, &run));
            if still_on || *last >= day_text(day) {
                continue;
            }
            let left = self.progress.wallet.get(&c.id).copied().unwrap_or(0);
            // A currency that is off now may come back: wait for it.
            let Some(have) = self.balance(rules, &x.to) else {
                continue;
            };
            self.progress.wallet.remove(&c.id);
            self.progress.events.remove(&c.id);
            let gives = (left / x.per.max(1) as u64).saturating_mul(x.gives as u64);
            if gives > 0 {
                self.set_balance(rules, &x.to, have.saturating_add(gives));
                tell(
                    self,
                    News {
                        kind: NewsKind::Leftover,
                        name: format!("{left} {}", c.currency.name),
                        rewards: vec![Reward::Currency {
                            currency: x.to.clone(),
                            amount: u32::try_from(gives).unwrap_or(u32::MAX),
                        }],
                    },
                );
            }
        }
    }

    pub(crate) fn set_balance(&mut self, rules: &GameRules, id: &str, amount: u64) {
        if let Some(run) = event(rules, id).and_then(|e| e.dates.running(today())) {
            let last = if run.until.is_empty() {
                NO_END.to_string()
            } else {
                run.until
            };
            self.progress.events.insert(id.to_string(), last);
        }
        if id.is_empty() {
            self.currency = Some(amount);
        } else {
            self.progress.wallet.insert(id.to_string(), amount);
        }
    }

    /// Have at least `amount` of everything the game counts.
    pub(crate) fn fill_wallet(&mut self, rules: &GameRules, amount: u64) {
        let ids: Vec<String> = self.all_money(rules).into_iter().map(|m| m.id).collect();
        for id in ids {
            if event(rules, &id).is_none_or(|e| e.dates.now()) {
                let have = self.balance(rules, &id).unwrap_or(0);
                self.set_balance(rules, &id, have.max(amount));
            }
        }
        if rules.packs.enabled && rules.packs.earning.enabled {
            self.packs_to_open = Some(self.packs_to_open.unwrap_or(0).max(amount));
        }
        if rules.packs.crafting.enabled {
            self.dust = self.dust.max(amount);
        }
    }

    /// Take `amount` for `what`, or say what is missing.
    pub(crate) fn pay(
        &mut self,
        rules: &GameRules,
        id: &str,
        amount: u64,
        what: &str,
    ) -> CoreResult<()> {
        self.settle(rules);
        let (Some(c), Some(have)) = (rules.currency(id), self.balance(rules, id)) else {
            return Err(refuse(format!(
                "{what} is sold for a currency this game does not use"
            )));
        };
        if have < amount {
            return Err(refuse(format!(
                "{what} costs {amount} {}; you have {have}",
                c.name
            )));
        }
        if amount > 0 {
            self.set_balance(rules, id, have - amount);
        }
        Ok(())
    }

    fn earn(&mut self, rules: &GameRules, id: &str, amount: u64) {
        self.settle(rules);
        if event(rules, id).is_some_and(|e| !e.dates.now()) {
            return;
        }
        if let Some(have) = self.balance(rules, id) {
            self.set_balance(rules, id, have.saturating_add(amount));
        }
    }

    /// The currencies besides the shop's.
    pub(crate) fn money(&self, rules: &GameRules) -> Vec<Money> {
        let extra = &rules.progression.currencies;
        extra
            .iter()
            .filter_map(|c| Some((c, self.balance(rules, &c.id)?)))
            .map(|(c, amount)| Money {
                id: c.id.clone(),
                name: c.currency.name.clone(),
                icon: c.currency.icon.clone(),
                amount,
                until: (c.dates.running(today())).map_or(String::new(), |r| r.until),
                closed: amount == 0 && !c.dates.now(),
            })
            .collect()
    }

    /// Every currency, the shop's first.
    pub(crate) fn all_money(&self, rules: &GameRules) -> Vec<Money> {
        let shop = rules.currency("").zip(self.balance(rules, ""));
        (shop.into_iter())
            .map(|(c, amount)| Money {
                id: String::new(),
                name: c.name.clone(),
                icon: c.icon.clone(),
                amount,
                until: String::new(),
                closed: false,
            })
            .chain(self.money(rules))
            .collect()
    }

    pub(crate) fn take_granted(&mut self, pack_id: &str, count: u32) -> CoreResult<()> {
        let have = self.progress.packs.get(pack_id).copied().unwrap_or(0);
        if count == 0 || have < count {
            return Err(refuse("you have no more of these packs from rewards"));
        }
        if have == count {
            self.progress.packs.remove(pack_id);
        } else {
            self.progress
                .packs
                .insert(pack_id.to_string(), have - count);
        }
        Ok(())
    }

    fn has_look(&self, look: &Look) -> bool {
        look.free || self.progress.looks.contains(&look.id)
    }
}

/// Give rewards; what the game no longer has is left out. `card_keys`: card
/// id -> key.
pub(crate) fn grant(
    state: &State,
    store: &mut CollectionStore,
    card_keys: &HashMap<String, String>,
    rewards: &[Reward],
) {
    let rules = &state.rules;
    for r in rewards {
        match r {
            Reward::Currency { currency, amount } => store.earn(rules, currency, *amount as u64),
            Reward::Points { amount } => {
                let e = &rules.packs.earning;
                if rules.packs.enabled && e.enabled {
                    let have = store.packs_to_open.unwrap_or(e.starting_packs as u64);
                    store.packs_to_open = Some(have.saturating_add(*amount as u64));
                }
            }
            Reward::Packs { pack_id, count } => {
                if rules.packs.packs.iter().any(|p| &p.id == pack_id) {
                    let n = store.progress.packs.entry(pack_id.clone()).or_default();
                    *n = n.saturating_add(*count);
                }
            }
            Reward::Card { card_id, count } => {
                if let Some(key) = card_keys.get(card_id) {
                    let n = store.cards.entry(key.clone()).or_default();
                    *n = n.saturating_add(*count);
                }
            }
            Reward::Title { title } => {
                store.progress.titles.insert(title.trim().to_string());
            }
            Reward::Look { look_id } => {
                store.progress.looks.insert(look_id.clone());
            }
            Reward::Deck { deck_id, .. } => {
                if let Some(d) = state.decks.iter().find(|d| &d.id == deck_id) {
                    let d = crate::decks::with_pair(d, &state.decks);
                    crate::player::own_deck_cards(state, store, card_keys, &d);
                }
            }
            Reward::UnlockPack { pack_id, count } => {
                if rules.live.unlock_packs.iter().any(|p| &p.id == pack_id) {
                    let n = store.progress.unlocks.entry(pack_id.clone()).or_default();
                    *n = n.saturating_add(*count);
                }
            }
        }
    }
}

/// Undo [`grant`], as far as the player still has it: what was spent is gone.
pub(crate) fn take_back(
    state: &State,
    store: &mut CollectionStore,
    card_keys: &HashMap<String, String>,
    rewards: &[Reward],
) {
    let rules = &state.rules;
    for r in rewards {
        match r {
            Reward::Currency { currency, amount } => {
                if let Some(have) = store.balance(rules, currency) {
                    let left = have.saturating_sub(*amount as u64);
                    store.set_balance(rules, currency, left);
                }
            }
            Reward::Points { amount } => {
                if let Some(have) = &mut store.packs_to_open {
                    *have = have.saturating_sub(*amount as u64);
                }
            }
            Reward::Packs { pack_id, count } => {
                if let Some(n) = store.progress.packs.get_mut(pack_id) {
                    *n = n.saturating_sub(*count);
                }
                store.progress.packs.retain(|_, n| *n > 0);
            }
            Reward::Card { card_id, count } => {
                if let Some(key) = card_keys.get(card_id) {
                    take_cards(store, key, *count);
                }
            }
            Reward::Title { title } => {
                store.progress.titles.remove(title.trim());
            }
            Reward::Look { look_id } => {
                store.progress.looks.remove(look_id);
            }
            Reward::Deck { deck_id, .. } => {
                if let Some(d) = state.decks.iter().find(|d| &d.id == deck_id) {
                    take_deck_back(store, card_keys, d, &state.decks);
                }
            }
            // What came out of one that was opened stays.
            Reward::UnlockPack { pack_id, count } => {
                if let Some(n) = store.progress.unlocks.get_mut(pack_id) {
                    *n = n.saturating_sub(*count);
                }
                store.progress.unlocks.retain(|_, n| *n > 0);
            }
        }
    }
}

/// Fewer copies of a card. Foils and versions are counted in them, so there
/// are never more of those than copies.
fn take_cards(store: &mut CollectionStore, key: &str, count: u32) {
    let Some(n) = store.cards.get_mut(key) else {
        return;
    };
    *n = n.saturating_sub(count);
    let left = *n;
    if left == 0 {
        store.cards.remove(key);
        store.foils.remove(key);
    } else if let Some(p) = store.foils.get_mut(key) {
        let mut room = left;
        for have in p.values_mut() {
            *have = (*have).min(room);
            room -= *have;
        }
        p.retain(|_, n| *n > 0);
    }
}

/// Undo a deck that was given, with the second one it is played with.
pub(crate) fn take_deck_back(
    store: &mut CollectionStore,
    card_keys: &HashMap<String, String>,
    deck: &crate::decks::Deck,
    every: &[crate::decks::Deck],
) {
    let deck = crate::decks::with_pair(deck, every);
    let leader = (deck.leader_id.iter())
        .filter(|l| !deck.cards.iter().any(|e| &&e.card_id == l))
        .map(|l| (l, 1));
    for (id, count) in (deck.cards.iter().map(|e| (&e.card_id, e.count))).chain(leader) {
        if let Some(key) = card_keys.get(id) {
            take_cards(store, key, count);
        }
    }
    store.bought_decks.retain(|n| n != &deck.name);
}

/// Whether a card fits a pick. `strictly`: all of its elements must be in
/// the list, not just one (what "only Water cards" means).
pub fn fits(state: &State, card: &Card, pick: &CardPick, strictly: bool) -> bool {
    if !pick.card_ids.is_empty() && !pick.card_ids.contains(&card.id) {
        return false;
    }
    if !pick.card_type_ids.is_empty() && !pick.card_type_ids.contains(&card.card_type_id) {
        return false;
    }
    let Some(ty) = state.card_type(&card.card_type_id) else {
        return pick.is_empty();
    };
    let any = |kind: FieldKind, wanted: &[String], all: bool| {
        if wanted.is_empty() {
            return true;
        }
        let have = refs_of_kind(card, ty, kind);
        let listed = |id: &&str| wanted.iter().any(|w| w == id);
        if all {
            !have.is_empty() && have.iter().all(&listed)
        } else {
            have.iter().any(listed)
        }
    };
    any(FieldKind::Element, &pick.element_ids, strictly)
        && any(FieldKind::Rarity, &pick.rarity_ids, false)
        && any(FieldKind::CardSet, &pick.set_ids, false)
}

/// The number that reaches a goal.
fn target(state: &State, g: &Goal) -> u32 {
    if g.count > 0 {
        return g.count;
    }
    let all = state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none() && fits(state, c, &g.cards, false))
        .count();
    // Nothing fits: it cannot be reached by having nothing.
    u32::try_from(all).unwrap_or(u32::MAX).max(1)
}

/// Something that can bring a goal closer.
pub(crate) enum Happening<'a> {
    Match(&'a MatchFacts),
    Opened(u32),
    Crafted(u32),
    /// The player may have new cards.
    Cards,
}

/// Whether a match is one a goal counts.
fn match_counts(state: &State, g: &Goal, f: &MatchFacts) -> bool {
    if g.computer_only && !f.computer
        || g.opponent_id.is_some() && g.opponent_id != f.opponent_id
        || g.max_turns.is_some_and(|n| f.turns > n)
    {
        return false;
    }
    g.deck.is_empty()
        || f.deck.keys().chain(&f.leader).all(|id| {
            (state.cards.iter())
                .find(|c| &c.id == id)
                .is_some_and(|c| fits(state, c, &g.deck, true))
        })
}

/// Where a goal stands after something happened; `None`: no change.
fn step(
    state: &State,
    g: &Goal,
    n: u32,
    what: &Happening,
    collected: &HashSet<&str>,
) -> Option<u32> {
    let next = match what {
        Happening::Match(f) if g.kind.from_matches() => {
            if !match_counts(state, g, f) {
                return None;
            }
            let won = f.outcome == Outcome::Won;
            let in_match = match g.kind {
                GoalKind::Win => u32::from(won),
                GoalKind::Play => 1,
                GoalKind::Streak if won => 1,
                GoalKind::Streak => return (n > 0).then_some(0),
                GoalKind::PlayCards => (f.played.iter())
                    .filter(|(id, _)| {
                        g.cards.is_empty()
                            || (state.cards.iter())
                                .find(|c| &c.id == *id)
                                .is_some_and(|c| fits(state, c, &g.cards, false))
                    })
                    .fold(0u32, |a, (_, k)| a.saturating_add(*k)),
                GoalKind::Damage => u32::try_from(f.damage).unwrap_or(u32::MAX),
                _ => 0,
            };
            let per_match = matches!(g.kind, GoalKind::PlayCards | GoalKind::Damage);
            if g.one_match && per_match {
                n.max(in_match)
            } else {
                n.saturating_add(in_match)
            }
        }
        Happening::Opened(k) if g.kind == GoalKind::OpenPacks => n.saturating_add(*k),
        Happening::Crafted(k) if g.kind == GoalKind::Craft => n.saturating_add(*k),
        _ if g.kind == GoalKind::Collect => {
            let have = state
                .cards
                .iter()
                .filter(|c| {
                    c.deleted_at.is_none()
                        && !kept_out(state, c)
                        && collected.contains(c.id.as_str())
                        && fits(state, c, &g.cards, false)
                })
                .count();
            u32::try_from(have).unwrap_or(u32::MAX)
        }
        _ => return None,
    };
    (next != n).then_some(next)
}

/// Bring every goal up to date with what happened and give what was earned.
pub(crate) fn happened(
    state: &State,
    store: &mut CollectionStore,
    card_keys: &HashMap<String, String>,
    what: &Happening,
) {
    let p = &state.rules.progression;
    let live = &state.rules.live;
    let quests = live.events.iter().map(|e| e.quests.len()).sum::<usize>();
    if p.goals().next().is_none() && quests == 0 && live.tracks.is_empty() {
        return;
    }
    if quests > 0 {
        store.progress.live.begin_events(live);
    }
    if p.quests.enabled {
        refresh_board(p, store, today());
    }
    advance(state, store, card_keys, what);
    // A reward can be the card a collection goal was waiting for, whose
    // reward can be another. Each round reaches at least one more goal.
    for _ in 0..=p.goals().count() + quests {
        if !advance(state, store, card_keys, &Happening::Cards) {
            break;
        }
    }
}

/// One pass over the goals; whether any was reached.
fn advance(
    state: &State,
    store: &mut CollectionStore,
    card_keys: &HashMap<String, String>,
    what: &Happening,
) -> bool {
    let p = &state.rules.progression;
    let have = store.cards.clone();
    let collected: HashSet<&str> = card_keys
        .iter()
        .filter(|(_, key)| have.get(*key).is_some_and(|n| *n > 0))
        .map(|(id, _)| id.as_str())
        .collect();
    let mut reached: Vec<(NewsKind, Goal)> = vec![];
    let mut run = |kind: NewsKind, goals: &[Goal], states: &mut Vec<GoalState>, add: bool| {
        for g in goals {
            let at = states.iter().position(|s| s.id == g.id);
            let (n, done) = at.map_or((0, false), |i| (states[i].n, states[i].done.is_some()));
            if done || (at.is_none() && !add) {
                continue;
            }
            let next = step(state, g, n, what, &collected);
            // A goal made easier by an update is reached by what was done.
            let now = next.unwrap_or(n);
            let hit = now >= target(state, g);
            if next.is_none() && !hit {
                continue;
            }
            let i = at.unwrap_or_else(|| {
                states.push(GoalState {
                    id: g.id.clone(),
                    ..Default::default()
                });
                states.len() - 1
            });
            states[i].n = now;
            if hit {
                states[i].done = Some(now_iso());
                reached.push((kind, g.clone()));
            }
        }
    };
    run(
        NewsKind::Achievement,
        &p.achievements,
        &mut store.progress.goals,
        true,
    );
    if let Some(b) = store.progress.board.as_mut().filter(|_| p.quests.enabled) {
        run(NewsKind::Quest, &p.quests.daily, &mut b.daily, false);
        run(NewsKind::Quest, &p.quests.weekly, &mut b.weekly, false);
    }
    for e in &state.rules.live.events {
        if let Some(at) = store.progress.live.event_goals(e) {
            run(NewsKind::Event, &e.quests, at, true);
        }
    }
    let quests = (reached.iter())
        .filter(|(kind, _)| *kind != NewsKind::Achievement)
        .count();
    for (kind, g) in &reached {
        grant(state, store, card_keys, &g.rewards);
        tell(
            store,
            News {
                kind: *kind,
                name: g.name.clone(),
                rewards: g.rewards.clone(),
            },
        );
    }
    let climbed = crate::live::climb(state, store, card_keys, |t| {
        t.per_quest.saturating_mul(quests as u32)
    });
    climbed || !reached.is_empty()
}

pub(crate) fn tell(store: &mut CollectionStore, news: News) {
    let list = &mut store.progress.news;
    list.push(news);
    if list.len() > MAX_NEWS {
        list.drain(..list.len() - MAX_NEWS);
    }
}

// ------------------------------------------------------------------ quests

fn monday(d: NaiveDate) -> NaiveDate {
    d.checked_sub_days(Days::new(d.weekday().num_days_from_monday() as u64))
        .unwrap_or(d)
}

/// `count` quests out of `list`, the ones `before` had only when there are
/// not enough others. The same day brings every player the same quests.
fn draw(list: &[Goal], count: u32, date: NaiveDate, before: &[GoalState]) -> Vec<GoalState> {
    let mut r = crate::engine::rng::seed(date.num_days_from_ce() as u64);
    let mut fresh: Vec<&Goal> = vec![];
    let mut again: Vec<&Goal> = vec![];
    for g in list {
        if before.iter().any(|b| b.id == g.id) {
            again.push(g);
        } else {
            fresh.push(g);
        }
    }
    let mut out = vec![];
    for mut pool in [fresh, again] {
        while out.len() < count as usize && !pool.is_empty() {
            let i = crate::engine::rng::below(&mut r, pool.len() as u64) as usize;
            out.push(GoalState {
                id: pool.swap_remove(i).id.clone(),
                ..Default::default()
            });
        }
    }
    out
}

/// Put the day's and the week's quests on the board. Setting the clock back
/// does not bring new ones.
pub(crate) fn refresh_board(p: &ProgressionRules, store: &mut CollectionStore, date: NaiveDate) {
    let q = &p.quests;
    let old = store.progress.board.take().unwrap_or_default();
    let due = |at: &str, now: NaiveDate| {
        let Ok(at) = at.parse::<NaiveDate>() else {
            return true;
        };
        now > at || (at - now).num_days() > CLOCK_SLIP_DAYS
    };
    let keep = |list: &[Goal], states: Vec<GoalState>| -> Vec<GoalState> {
        states
            .into_iter()
            .filter(|s| list.iter().any(|g| g.id == s.id))
            .collect()
    };
    let part = |at: String, now: NaiveDate, list: &[Goal], n: u32, states: Vec<GoalState>| {
        let kept = keep(list, states.clone());
        if due(&at, now) {
            (now.to_string(), draw(list, n, now, &states))
        } else if kept.is_empty() && !list.is_empty() {
            // An update replaced every quest of the day.
            let day = draw(list, n, now, &[]);
            (at, day)
        } else {
            (at, kept)
        }
    };
    let (day, daily) = part(old.day, date, &q.daily, q.per_day, old.daily);
    let (week, weekly) = part(old.week, monday(date), &q.weekly, q.per_week, old.weekly);
    store.progress.board = Some(QuestBoard {
        day,
        week,
        daily,
        weekly,
    });
}

// ------------------------------------------------------- what a screen gets

/// A goal and how close it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalView {
    pub id: String,
    pub n: u32,
    pub target: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressView {
    /// Every currency the game uses, the shop's first.
    pub money: Vec<Money>,
    /// Looks the player has.
    pub looks: Vec<String>,
    /// Titles the player earned.
    pub titles: Vec<String>,
    /// Pack id -> packs to open at no cost.
    pub packs: BTreeMap<String, u32>,
    /// Unlock Pack id -> packs to open.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub unlocks: BTreeMap<String, u32>,
    pub achievements: Vec<GoalView>,
    pub daily: Vec<GoalView>,
    pub weekly: Vec<GoalView>,
    /// Events, login gifts and reward tracks (games that have them).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<crate::live::LiveView>,
}

pub(crate) fn goal_view(state: &State, g: &Goal, s: Option<&GoalState>) -> GoalView {
    let target = target(state, g);
    GoalView {
        id: g.id.clone(),
        n: s.map_or(0, |s| s.n).min(target),
        target,
        done: s.and_then(|s| s.done.clone()),
    }
}

/// What a player with this collection sees.
pub(crate) fn view(state: &State, store: &CollectionStore) -> ProgressView {
    let rules = &state.rules;
    let p = &rules.progression;
    let money = store.all_money(rules);
    let board = |goals: &[Goal], states: &[GoalState]| -> Vec<GoalView> {
        states
            .iter()
            .filter_map(|s| {
                Some(goal_view(
                    state,
                    goals.iter().find(|g| g.id == s.id)?,
                    Some(s),
                ))
            })
            .collect()
    };
    let empty = QuestBoard::default();
    let b = store.progress.board.as_ref().unwrap_or(&empty);
    ProgressView {
        money,
        looks: (p.looks.iter())
            .filter(|l| store.has_look(l))
            .map(|l| l.id.clone())
            .collect(),
        titles: store.progress.titles.iter().cloned().collect(),
        packs: store.progress.packs.clone(),
        unlocks: (store.progress.unlocks.iter())
            .filter(|(id, _)| rules.live.unlock_packs.iter().any(|p| &p.id == *id))
            .map(|(id, n)| (id.clone(), *n))
            .collect(),
        achievements: (p.achievements.iter())
            .map(|g| {
                let s = store.progress.goals.iter().find(|s| s.id == g.id);
                goal_view(state, g, s)
            })
            .collect(),
        daily: board(&p.quests.daily, &b.daily),
        weekly: board(&p.quests.weekly, &b.weekly),
        live: (!rules.live.is_default()).then(|| crate::live::view(state, store)),
    }
}

/// What a new player sees, for trying the screens in the studio.
pub fn sample(state: &State) -> ProgressView {
    let mut store = CollectionStore::default();
    if state.rules.progression.quests.enabled {
        refresh_board(&state.rules.progression, &mut store, today());
    }
    view(state, &store)
}

impl Library {
    /// The rules with the avatars and titles this player earned added to
    /// what the profile offers everyone, without the outlines they do not
    /// have.
    pub(crate) fn offered(&self, game_id: &str, state: &State) -> CoreResult<GameRules> {
        let mut rules = state.rules.clone();
        let store = self.load_collection(game_id)?;
        let o = &mut rules.front_end.profile;
        for l in rules.progression.looks.iter() {
            if let (LookKind::Avatar, Some(a), true) = (l.kind, &l.asset_id, store.has_look(l)) {
                if !o.avatar_asset_ids.contains(a) {
                    o.avatar_asset_ids.push(a.clone());
                }
            }
        }
        (rules.progression.looks).retain(|l| l.kind != LookKind::Outline || store.has_look(l));
        for t in &store.progress.titles {
            if !o.titles.iter().any(|x| x.trim() == t) {
                o.titles.push(t.clone());
            }
        }
        Ok(rules)
    }

    /// Where the player is with everything they can earn.
    pub fn progress(&self, game_id: &str, project: &Project) -> CoreResult<ProgressView> {
        let state = State::load(&project.db().conn())?;
        let mut store = self.load_collection(game_id)?;
        let before = store.progress.clone();
        let (_, by_id) = Self::card_maps(project, game_id)?;
        let shop_money = store.currency;
        store.settle(&state.rules);
        happened(&state, &mut store, &by_id, &Happening::Cards);
        if store.progress != before || store.currency != shop_money {
            write_json_atomic(&self.collection_file(game_id)?, &store)?;
        }
        Ok(view(&state, &store))
    }

    /// What the player was given since they were last told.
    pub fn take_news(&self, game_id: &str) -> CoreResult<Vec<News>> {
        let mut store = self.load_collection(game_id)?;
        let news = std::mem::take(&mut store.progress.news);
        if !news.is_empty() {
            write_json_atomic(&self.collection_file(game_id)?, &store)?;
        }
        Ok(news)
    }

    pub fn buy_look(
        &self,
        game_id: &str,
        project: &Project,
        look_id: &str,
    ) -> CoreResult<ProgressView> {
        let state = State::load(&project.db().conn())?;
        let look = (state.rules.progression)
            .look(look_id)
            .ok_or_else(|| refuse("this game does not have that look"))?;
        let mut store = self.load_collection(game_id)?;
        if store.has_look(look) {
            return Err(refuse(format!("you already have \"{}\"", look.name)));
        }
        let Some(price) = &look.price else {
            return Err(refuse(format!("\"{}\" is not for sale", look.name)));
        };
        store.pay(
            &state.rules,
            &price.currency,
            price.amount as u64,
            &format!("\"{}\"", look.name),
        )?;
        store.progress.looks.insert(look.id.clone());
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        Ok(view(&state, &store))
    }

    /// Dress a deck: a box, sleeves, a card back and a playmat the player
    /// has. Premade decks can be dressed too.
    pub fn set_deck_style(
        &self,
        game_id: &str,
        project: &Project,
        deck_id: &str,
        style: &DeckStyle,
    ) -> CoreResult<PlayerDeck> {
        let state = State::load(&project.db().conn())?;
        let mine = self.load_collection(game_id)?;
        let deck = self
            .decks(game_id, project)?
            .into_iter()
            .find(|d| d.deck.id == deck_id)
            .ok_or_else(|| refuse("that deck is no longer there"))?;
        // A premade deck may keep wearing what its creator gave it.
        let own = (state.rules.progression.deck_styles)
            .get(deck_id)
            .cloned()
            .unwrap_or_default();
        for ((kind, id), (_, given)) in style.slots().into_iter().zip(own.slots()) {
            if id.is_empty() || id == given {
                continue;
            }
            match state.rules.progression.look(id) {
                Some(l) if l.kind == kind && mine.has_look(l) => {}
                Some(l) if l.kind == kind => {
                    return Err(refuse(format!("you do not have \"{}\" yet", l.name)))
                }
                _ => return Err(refuse("this game does not have that look")),
            }
        }
        let mut store = self.load_decks(game_id)?;
        store.set_style(&deck, style);
        self.save_decks(game_id, &store)?;
        Ok(PlayerDeck {
            style: style.clone(),
            ..deck
        })
    }

    /// Count a finished match for the goals, and pay the game's other
    /// currencies. A match counts once.
    pub(crate) fn progress_match(
        &self,
        game_id: &str,
        project: &Project,
        f: &MatchFacts,
    ) -> CoreResult<()> {
        let state = State::load(&project.db().conn())?;
        if state.rules.progression.is_default() && state.rules.live.is_default() {
            return Ok(());
        }
        let mut store = self.load_collection(game_id)?;
        if store.progress.matches.contains(&f.key) {
            return Ok(());
        }
        store.progress.matches.push(f.key.clone());
        let extra = store.progress.matches.len().saturating_sub(MAX_MATCHES);
        store.progress.matches.drain(..extra);
        let mut earned = vec![];
        for c in &state.rules.progression.currencies {
            let m = &c.currency;
            if f.turns < m.min_turns || !c.dates.now() {
                continue;
            }
            let won = f.outcome == Outcome::Won;
            let amount = (if won { m.per_win } else { m.per_loss }).saturating_add(m.per_match);
            if amount > 0 {
                earned.push(Reward::Currency {
                    currency: c.id.clone(),
                    amount,
                });
            }
        }
        let (_, by_id) = Self::card_maps(project, game_id)?;
        if !earned.is_empty() {
            grant(&state, &mut store, &by_id, &earned);
            tell(
                &mut store,
                News {
                    kind: NewsKind::Match,
                    name: String::new(),
                    rewards: earned,
                },
            );
        }
        crate::live::climb(&state, &mut store, &by_id, |t| {
            if f.turns < t.min_turns {
                return 0;
            }
            let won = f.outcome == Outcome::Won;
            (if won { t.per_win } else { t.per_loss }).saturating_add(t.per_match)
        });
        happened(&state, &mut store, &by_id, &Happening::Match(f));
        write_json_atomic(&self.collection_file(game_id)?, &store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(id: &str) -> Goal {
        Goal {
            id: id.into(),
            name: id.into(),
            ..Default::default()
        }
    }

    fn ids(list: &[GoalState]) -> Vec<&str> {
        list.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn quests_change_with_the_day_and_not_when_the_clock_goes_back() {
        let mut p = ProgressionRules::default();
        p.quests.enabled = true;
        p.quests.per_day = 2;
        p.quests.per_week = 1;
        p.quests.daily = ["a", "b", "c", "d"].map(goal).to_vec();
        p.quests.weekly = ["w", "x"].map(goal).to_vec();
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let mut store = CollectionStore::default();
        refresh_board(&p, &mut store, day("2026-12-22"));
        let first = store.progress.board.clone().unwrap();
        assert_eq!((first.daily.len(), first.weekly.len()), (2, 1));
        assert_eq!(first.week, "2026-12-21");
        // The same day, and a clock set back, change nothing.
        for d in ["2026-12-22", "2026-12-21", "2026-12-10"] {
            store.progress.board.as_mut().unwrap().daily[0].n = 1;
            refresh_board(&p, &mut store, day(d));
            assert_eq!(store.progress.board.as_ref().unwrap().daily[0].n, 1);
            assert_eq!(store.progress.board.as_ref().unwrap().day, "2026-12-22");
        }
        // Tomorrow brings the other two; the week goes on.
        refresh_board(&p, &mut store, day("2026-12-23"));
        let next = store.progress.board.clone().unwrap();
        assert!(ids(&next.daily)
            .iter()
            .all(|i| !ids(&first.daily).contains(i)));
        assert_eq!(next.weekly, first.weekly);
        refresh_board(&p, &mut store, day("2026-12-28"));
        assert_ne!(
            ids(&store.progress.board.as_ref().unwrap().weekly),
            ids(&first.weekly)
        );
        // A clock that was years ahead does not stop quests for good.
        refresh_board(&p, &mut store, day("2031-01-01"));
        refresh_board(&p, &mut store, day("2026-12-29"));
        assert_eq!(store.progress.board.as_ref().unwrap().day, "2026-12-29");
        // A quest that is gone from the game leaves the board.
        let gone = store.progress.board.as_ref().unwrap().daily[0].id.clone();
        p.quests.daily.retain(|g| g.id != gone);
        refresh_board(&p, &mut store, day("2026-12-29"));
        assert_eq!(store.progress.board.as_ref().unwrap().daily.len(), 1);
    }
}
