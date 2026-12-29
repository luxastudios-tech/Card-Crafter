//! Playing a campaign ([`crate::setup::campaigns`] says what a game
//! offers): which stops are open, what each gives, the campaign's own deck,
//! its shops and its battles.
//!
//! The rules here work on a [`Journey`] and a [`Purse`], so the studio can
//! try a campaign out with pretend money while Homebrew Player keeps the
//! real thing. Stops are kept by id, so a journey survives updates of the
//! game; the cards a player starts with always come from the current rules.

use crate::deals;
use crate::decks::{self, DeckEntry};
use crate::engine::bench::BenchSetup;
use crate::engine::rng;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{now_iso, read_json, write_json_atomic};
use crate::limited::{self, LimitedEvent, LimitedMode, LimitedView};
use crate::packs;
use crate::player::{refuse, CollectionStore, Library, PackPayment};
use crate::progress::{self, Money};
use crate::project::Project;
use crate::setup::campaigns::{Battle, Campaign, DailyDeals, Shop, ShopItem, Stop, StopKind};
use crate::setup::dates;
use crate::setup::goals::{Price, Reward};
use crate::setup::hub::Backing;
use crate::setup::refs::State;
use crate::stats::{MatchFacts, Outcome};
use crate::versus::{against, Rival, Side};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A battle that was started and is not over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fight {
    pub stop: String,
    /// The match's seed in decimal, as screens cannot hold every number.
    pub seed: String,
}

/// How far a player is in one campaign.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Journey {
    pub started_at: String,
    /// Stop id -> how often it was done.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub done: BTreeMap<String, u32>,
    /// Choice stop -> the option taken.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub choices: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fight: Option<Fight>,
    /// Battles left for another one before they were over: stop -> seed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub left: BTreeMap<String, String>,
    /// Battles lost since they were last won or paid for again.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub lost: BTreeSet<String>,
    /// "shop/item" -> times bought.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bought: BTreeMap<String, u32>,
    /// Stops whose rewards joined the collection, kept when the campaign is
    /// started over so nothing is given twice.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub given: BTreeSet<String>,
    /// The campaign's own deck: cards unlocked in it (`pool`, without the
    /// ones it starts with) and the deck built from them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck: Option<LimitedEvent>,
    /// The studio's test: packs found and not opened yet. Homebrew Player
    /// keeps them with the player's collection.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub packs: BTreeMap<String, u32>,
}

/// Where the money comes from and the rewards go to.
pub trait Purse {
    fn pay(&mut self, state: &State, price: &Price, what: &str) -> CoreResult<()>;
    fn grant(&mut self, state: &State, rewards: &[Reward]);
    /// Premade decks out of a bundle, by id.
    fn decks(&mut self, _: &State, _: &[decks::Deck], _: &[String]) {}
}

/// The studio's test: everything can be paid, rewards are only shown. Packs
/// are kept, to try opening them.
#[derive(Debug, Default)]
pub struct TestPurse {
    pub packs: BTreeMap<String, u32>,
}

impl Purse for TestPurse {
    fn pay(&mut self, _: &State, _: &Price, _: &str) -> CoreResult<()> {
        Ok(())
    }
    fn grant(&mut self, _: &State, rewards: &[Reward]) {
        for r in rewards {
            if let Reward::Packs { pack_id, count } = r {
                let n = self.packs.entry(pack_id.clone()).or_default();
                *n = n.saturating_add(*count);
            }
        }
    }
}

pub(crate) struct StorePurse<'a> {
    pub store: &'a mut CollectionStore,
    pub keys: &'a HashMap<String, String>,
}

impl Purse for StorePurse<'_> {
    fn pay(&mut self, state: &State, p: &Price, what: &str) -> CoreResult<()> {
        self.store
            .pay(&state.rules, &p.currency, p.amount as u64, what)
    }
    fn grant(&mut self, state: &State, rewards: &[Reward]) {
        progress::grant(state, self.store, self.keys, rewards);
        progress::happened(state, self.store, self.keys, &progress::Happening::Cards);
    }
    fn decks(&mut self, state: &State, all: &[decks::Deck], ids: &[String]) {
        for d in ids.iter().filter_map(|id| all.iter().find(|d| &d.id == id)) {
            let d = decks::with_pair(d, all);
            crate::player::own_deck_cards(state, self.store, self.keys, &d);
        }
        progress::happened(state, self.store, self.keys, &progress::Happening::Cards);
    }
}

/// What a player does at a stop. (A battle is won at the table.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Step {
    /// A conversation was read, a shop left, a reward taken. `picks`: which
    /// rewards, where the player chooses.
    Finish {
        stop: String,
        #[serde(default)]
        picks: Vec<usize>,
    },
    Choose {
        stop: String,
        option: String,
    },
    Buy {
        stop: String,
        item: String,
    },
    /// Keep the campaign's own deck; `auto` builds one.
    Deck {
        cards: Vec<DeckEntry>,
        #[serde(default)]
        leader: Option<String>,
        #[serde(default)]
        auto: bool,
    },
    /// Start over. What joined the collection stays.
    Restart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StopState {
    /// Not on the map yet.
    Hidden,
    Locked,
    Open,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopView {
    pub id: String,
    pub state: StopState,
    /// Lost before, and trying again costs something.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pay_again: bool,
    /// The option taken at a choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<String>,
    /// The format a battle is played in, unless it is the main one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CampaignView {
    pub id: String,
    pub started: bool,
    /// A stop that nothing follows was done, and no longer way is open.
    pub finished: bool,
    pub stops: Vec<StopView>,
    /// The battle left in the middle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fighting: Option<String>,
    /// "shop/item" -> times bought.
    pub bought: BTreeMap<String, u32>,
    /// The campaign's own deck, for the deck editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck: Option<LimitedView>,
    /// Every currency of the game, the shop's first.
    pub money: Vec<Money>,
    /// Packs the player was given and has not opened, by id.
    pub packs: BTreeMap<String, u32>,
}

/// A step's result: the campaign as it is now and what the player got.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stepped {
    pub view: CampaignView,
    pub got: Vec<Reward>,
}

pub fn find<'a>(state: &'a State, id: &str) -> CoreResult<&'a Campaign> {
    (state.rules.campaigns.list.iter())
        .find(|c| c.id == id)
        .ok_or_else(|| CoreError::NotFound("this game does not have that campaign".into()))
}

fn stop<'a>(c: &'a Campaign, id: &str) -> CoreResult<&'a Stop> {
    (c.stops.iter())
        .find(|s| s.id == id)
        .ok_or_else(|| refuse("that stop is no longer on the map"))
}

fn is_open(s: &Stop, j: &Journey) -> bool {
    let met = |a: &crate::setup::campaigns::After| {
        j.done.contains_key(&a.stop)
            && (a.option.as_ref()).is_none_or(|o| j.choices.get(&a.stop) == Some(o))
    };
    match (s.after.is_empty(), s.needs_all) {
        (true, _) => true,
        (_, true) => s.after.iter().all(met),
        (_, false) => s.after.iter().any(met),
    }
}

/// Whether the player came to an end of the campaign. The end of a short side
/// way, like a chest, does not count while a longer way can still be gone.
fn is_finished(c: &Campaign, j: &Journey) -> bool {
    // How many stops come before each one that can be reached from here. A
    // choice that was made closes its other ways.
    let mut before: HashMap<&str, usize> = HashMap::new();
    for _ in 0..c.stops.len() {
        for s in &c.stops {
            let ways = s.after.iter().map(|a| {
                let chosen = j.choices.get(&a.stop);
                let closed = a.option.is_some() && chosen.is_some() && chosen != a.option.as_ref();
                before.get(a.stop.as_str()).filter(|_| !closed).copied()
            });
            let n = match (s.after.is_empty(), s.needs_all) {
                (true, _) => Some(0),
                (_, true) => (ways.collect::<Option<Vec<_>>>())
                    .and_then(|w| w.into_iter().max())
                    .map(|n| n + 1),
                (_, false) => ways.flatten().min().map(|n| n + 1),
            };
            if let Some(n) = n {
                before.insert(&s.id, n);
            }
        }
    }
    let leads_on: HashSet<&str> = (c.stops.iter())
        .flat_map(|s| s.after.iter().map(|a| a.stop.as_str()))
        .collect();
    let (done, left): (Vec<_>, Vec<_>) = (c.stops.iter())
        .filter(|s| !leads_on.contains(s.id.as_str()))
        .partition(|s| j.done.contains_key(&s.id));
    // A stop done before the campaign was changed may not be reached any more.
    let far = |s: &&Stop| before.get(s.id.as_str()).copied();
    let longest = left.iter().filter_map(far).max();
    done.iter().any(|s| far(s) >= longest)
}

/// An open stop, or why the player cannot be there. `free`: the studio
/// tries a stop out on its own.
fn enter<'a>(c: &'a Campaign, j: &Journey, id: &str, free: bool) -> CoreResult<&'a Stop> {
    let s = stop(c, id)?;
    if !free && !is_open(s, j) && !j.done.contains_key(id) {
        return Err(refuse(format!("\"{}\" is not open yet", s.name)));
    }
    Ok(s)
}

/// The rules of the campaign's own deck take the place of the ones for
/// sealed and draft decks, which work the same way.
fn with_deck_rules(mut state: State, id: &str) -> State {
    if let Some(d) = (state.rules.campaigns.list.iter())
        .find(|c| c.id == id)
        .and_then(|c| c.own_deck.clone())
    {
        state.rules.packs.limited.deck = d.rules;
    }
    state
}

/// The campaign's own deck with every card the player has for it.
fn own_deck(state: &State, c: &Campaign, j: &Journey, all: &[decks::Deck]) -> Option<LimitedEvent> {
    let rules = c.own_deck.as_ref()?;
    let live: HashSet<&str> = (state.cards.iter())
        .filter(|c| c.deleted_at.is_none())
        .map(|c| c.id.as_str())
        .collect();
    let starter = all.iter().find(|d| d.id == rules.starter_deck);
    let mut pool: Vec<String> = vec![];
    if let Some(d) = starter {
        pool.extend(d.leader_id.clone());
        pool.extend(d.card_ids());
    }
    for x in &rules.cards {
        pool.extend(std::iter::repeat_n(x.card_id.clone(), x.count as usize));
    }
    let mut ev = match &j.deck {
        Some(ev) => {
            pool.extend(ev.pool.iter().cloned());
            ev.clone()
        }
        None => LimitedEvent {
            mode: LimitedMode::Sealed,
            seed: 0,
            pool: vec![],
            rivals: vec![],
            draft: None,
            deck: starter.map(|d| d.cards.clone()).unwrap_or_default(),
            leader_id: starter.and_then(|d| d.leader_id.clone()),
            started_at: j.started_at.clone(),
        },
    };
    pool.retain(|id| live.contains(id.as_str()));
    ev.pool = pool;
    ev.deck.retain(|e| live.contains(e.card_id.as_str()));
    Some(ev)
}

/// Remember the deck without the cards every player starts with.
fn keep_deck(j: &mut Journey, mut ev: LimitedEvent) {
    ev.pool = j.deck.take().map(|d| d.pool).unwrap_or_default();
    j.deck = Some(ev);
}

pub fn view(
    state: &State,
    c: &Campaign,
    j: &Journey,
    all: &[decks::Deck],
    money: Vec<Money>,
    packs: BTreeMap<String, u32>,
) -> CampaignView {
    CampaignView {
        id: c.id.clone(),
        started: !j.done.is_empty() || j.fight.is_some() || !j.lost.is_empty(),
        finished: is_finished(c, j),
        stops: (c.stops.iter())
            .map(|s| {
                let state = if j.done.contains_key(&s.id) {
                    StopState::Done
                } else if is_open(s, j) {
                    StopState::Open
                } else if s.secret {
                    StopState::Hidden
                } else {
                    StopState::Locked
                };
                StopView {
                    id: s.id.clone(),
                    state,
                    pay_again: j.lost.contains(&s.id)
                        && matches!(&s.does, StopKind::Battle { battle } if battle.retry.as_ref().is_some_and(|p| p.amount > 0)),
                    chosen: j.choices.get(&s.id).cloned(),
                    format: match &s.does {
                        StopKind::Battle { battle } => (all.iter())
                            .find(|d| d.id == battle.deck)
                            .and_then(|d| d.format_id.clone()),
                        _ => None,
                    },
                }
            })
            .collect(),
        fighting: j.fight.as_ref().map(|f| f.stop.clone()),
        bought: deals::counts(&state.rules.campaigns.shops, &j.bought, dates::today()),
        deck: own_deck(state, c, j, all).map(|ev| limited::view(state, &ev)),
        money,
        packs,
    }
}

/// Give things found in the campaign: cards also go to its own deck.
fn give(
    state: &State,
    c: &Campaign,
    j: &mut Journey,
    all: &[decks::Deck],
    list: &[(Reward, bool)],
    collection: bool,
    purse: &mut dyn Purse,
) {
    if c.own_deck.is_some() {
        let cards: Vec<String> = (list.iter())
            .filter_map(|(r, _)| match r {
                Reward::Card { card_id, count } => {
                    Some(std::iter::repeat_n(card_id.clone(), *count as usize))
                }
                _ => None,
            })
            .flatten()
            .collect();
        if !cards.is_empty() {
            if j.deck.is_none() {
                if let Some(ev) = own_deck(state, c, j, all) {
                    keep_deck(j, ev);
                }
            }
            if let Some(d) = &mut j.deck {
                d.pool.extend(cards);
            }
        }
    }
    if collection {
        let out: Vec<Reward> = (list.iter())
            .filter(|(_, stays)| !stays)
            .map(|(r, _)| r.clone())
            .collect();
        purse.grant(state, &out);
    }
}

/// Mark a stop done. The first time gives its rewards (`picks` of them).
fn finish(
    state: &State,
    c: &Campaign,
    j: &mut Journey,
    all: &[decks::Deck],
    s: &Stop,
    picks: Option<&[usize]>,
    purse: &mut dyn Purse,
) -> Vec<Reward> {
    let n = j.done.entry(s.id.clone()).or_default();
    *n += 1;
    if *n > 1 {
        return vec![];
    }
    let list: Vec<(Reward, bool)> = (s.rewards.iter().enumerate())
        .filter(|(i, _)| picks.is_none_or(|p| p.contains(i)))
        .map(|(_, r)| (r.reward.clone(), r.stays))
        .collect();
    let new = j.given.insert(s.id.clone());
    give(state, c, j, all, &list, new, purse);
    (list.into_iter())
        .filter(|(r, stays)| {
            new || *stays || (c.own_deck.is_some() && matches!(r, Reward::Card { .. }))
        })
        .map(|(r, _)| r)
        .collect()
}

/// Leaving a battle still counts after the last day; nothing else does.
fn open_now(c: &Campaign) -> CoreResult<()> {
    if c.dates.now() {
        Ok(())
    } else {
        Err(refuse(format!("\"{}\" is not open today", c.name)))
    }
}

fn shop_of<'a>(state: &'a State, s: &Stop) -> CoreResult<&'a Shop> {
    match &s.does {
        StopKind::Shop { shop } => state.rules.campaigns.shop(shop),
        _ => None,
    }
    .ok_or_else(|| refuse("there is no shop here"))
}

/// Buy from a shop. `bought` counts for the limits; `deal`: at the price of
/// one of today's deals. Gives the item, for its goods and decks.
pub fn buy<'a>(
    state: &State,
    shop: &'a Shop,
    item: &str,
    deal: bool,
    bought: &mut BTreeMap<String, u32>,
    purse: &mut dyn Purse,
) -> CoreResult<&'a ShopItem> {
    let i = (shop.items.iter())
        .find(|i| i.id == item)
        .ok_or_else(|| refuse("the shop does not sell that any more"))?;
    if !i.dates.now() {
        return Err(refuse("that is not on sale today"));
    }
    if i.paid.is_some() {
        return Err(refuse("that is sold for real money, with a code"));
    }
    let today = dates::today();
    let only = |d: &DailyDeals| d.picks.iter().any(|p| p.only && p.item == i.id);
    let mut price = i.price.clone();
    let once = format!("{}/{}#{}", shop.id, i.id, dates::day_text(today));
    if deal {
        price.amount = (deals::on(shop, today).into_iter())
            .find(|d| d.item == i.id)
            .ok_or_else(|| refuse("that is not one of today's deals"))?
            .price;
        if bought.contains_key(&once) {
            return Err(refuse("you already took this deal today"));
        }
    } else if shop.daily.as_ref().is_some_and(only) {
        return Err(refuse("that is only sold as a deal of the day"));
    }
    let key = deals::limit_key(shop, i, today);
    if (i.limit).is_some_and(|max| bought.get(&key).copied().unwrap_or(0) >= max) {
        return Err(refuse("you have bought all there is of this"));
    }
    purse.pay(state, &price, "this")?;
    deals::forget_old(bought, today);
    let n = bought.entry(key).or_default();
    *n = n.saturating_add(1);
    if deal {
        bought.insert(once, 1);
    }
    Ok(i)
}

pub fn step(
    state: &State,
    c: &Campaign,
    j: &mut Journey,
    all: &[decks::Deck],
    purse: &mut dyn Purse,
    step: &Step,
    free: bool,
) -> CoreResult<Vec<Reward>> {
    if j.started_at.is_empty() {
        j.started_at = now_iso();
    }
    match step {
        Step::Finish { stop, picks } => {
            let s = enter(c, j, stop, free)?;
            match &s.does {
                StopKind::Battle { .. } => Err(refuse("win the battle to go on")),
                StopKind::Choice { .. } => Err(refuse("choose one to go on")),
                StopKind::Reward { pick: Some(n) } if !j.done.contains_key(stop) => {
                    let different: BTreeSet<_> = picks.iter().collect();
                    let known = picks.iter().all(|p| *p < s.rewards.len());
                    if different.len() != *n as usize || different.len() != picks.len() || !known {
                        return Err(refuse(format!("choose {n}")));
                    }
                    Ok(finish(state, c, j, all, s, Some(picks), purse))
                }
                _ => Ok(finish(state, c, j, all, s, None, purse)),
            }
        }
        Step::Choose { stop, option } => {
            let s = enter(c, j, stop, free)?;
            let known = matches!(&s.does, StopKind::Choice { options } if options.iter().any(|o| &o.id == option));
            if !known {
                return Err(refuse("that is not one of the choices"));
            }
            if j.choices.contains_key(stop) && !free {
                return Err(refuse("you have already chosen here"));
            }
            j.choices.insert(stop.clone(), option.clone());
            Ok(finish(state, c, j, all, s, None, purse))
        }
        Step::Buy { stop, item } => {
            let s = enter(c, j, stop, free)?;
            let shop = shop_of(state, s)?;
            let i = buy(state, shop, item, false, &mut j.bought, purse)?;
            // Only a card can stay in the campaign.
            let got: Vec<(Reward, bool)> = (i.goods())
                .map(|r| (r.clone(), i.stays && matches!(r, Reward::Card { .. })))
                .collect();
            give(state, c, j, all, &got, true, purse);
            purse.decks(state, all, &i.decks);
            Ok(got.into_iter().map(|(r, _)| r).collect())
        }
        Step::Deck {
            cards,
            leader,
            auto,
        } => {
            let mut ev = own_deck(state, c, j, all)
                .ok_or_else(|| refuse("this campaign is played with your own decks"))?;
            let (cards, leader) = if *auto {
                limited::auto_deck(state, &ev.pool)
            } else {
                (cards.clone(), leader.clone())
            };
            limited::set_deck(state, &mut ev, cards, leader)?;
            keep_deck(j, ev);
            Ok(vec![])
        }
        Step::Restart => {
            // What was bought for good stays bought. A campaign with its own
            // deck starts without its cards, so its shops start again too.
            let bought = match c.own_deck {
                Some(_) => BTreeMap::new(),
                None => std::mem::take(&mut j.bought),
            };
            *j = Journey {
                started_at: now_iso(),
                bought,
                given: std::mem::take(&mut j.given),
                ..Journey::default()
            };
            Ok(vec![])
        }
    }
}

/// The deck a battle is played with, when the player does not bring one.
fn given_side(
    state: &State,
    c: &Campaign,
    j: &Journey,
    all: &[decks::Deck],
    b: &Battle,
) -> CoreResult<Option<Side>> {
    if let Some(id) = &b.player_deck {
        let d = (all.iter())
            .find(|d| &d.id == id)
            .ok_or_else(|| refuse("the deck for this battle is not in the game"))?;
        return Ok(Some(Side {
            format: None,
            ..Side::premade(state, d, all)
        }));
    }
    let Some(ev) = own_deck(state, c, j, all) else {
        return Ok(None);
    };
    let report = limited::check_deck(state, &ev.pool, &ev.deck, ev.leader_id.as_deref());
    if let Some(p) = report.problems.first() {
        return Err(refuse(format!("your campaign deck: {}", p.message)));
    }
    // The starting deck's secondary deck comes along, unless another leader
    // took over: it is built for the one it came with.
    let starter = (c.own_deck.as_ref())
        .and_then(|o| all.iter().find(|d| d.id == o.starter_deck))
        .filter(|d| d.leader_id == ev.leader_id)
        .map(|d| Side::premade(state, d, all))
        .unwrap_or_default();
    Ok(Some(Side {
        cards: (ev.deck.iter())
            .flat_map(|e| std::iter::repeat_n(e.card_id.clone(), e.count as usize))
            .collect(),
        leader: ev.leader_id,
        secondary: starter.secondary,
        secondary_prints: starter.secondary_prints,
        ..Side::default()
    }))
}

/// Start a battle: pay for another try if it costs something, and set the
/// table. A battle left in the middle is dealt again as it was. `bring`: the
/// player's own deck, asked for only where they use one.
#[allow(clippy::too_many_arguments)]
fn fight(
    state: &State,
    c: &Campaign,
    j: &mut Journey,
    all: &[decks::Deck],
    id: &str,
    player_name: &str,
    purse: &mut dyn Purse,
    free: bool,
    bring: &dyn Fn() -> CoreResult<Side>,
) -> CoreResult<BenchSetup> {
    let s = enter(c, j, id, free)?;
    let StopKind::Battle { battle: b } = &s.does else {
        return Err(refuse("there is no battle here"));
    };
    let mine = match given_side(state, c, j, all, b)? {
        Some(side) => side,
        None => bring()?,
    };
    if j.started_at.is_empty() {
        j.started_at = now_iso();
    }
    if let Some(f) = j.fight.take() {
        j.left.insert(f.stop, f.seed);
    }
    let again = j.left.get(id).and_then(|seed| seed.parse().ok());
    let seed = match again {
        Some(seed) => seed,
        None => {
            if j.lost.contains(id) {
                if let Some(p) = b.retry.as_ref().filter(|p| p.amount > 0) {
                    purse.pay(state, p, "another try")?;
                }
            }
            rng::seed(packs::random_seed())
        }
    };
    j.left.remove(id);
    j.lost.remove(id);
    j.fight = Some(Fight {
        stop: id.to_string(),
        seed: seed.to_string(),
    });
    let known = (state.ai_opponents.iter()).any(|(i, _)| i.id == b.opponent);
    let rival = Rival {
        name: if known { "" } else { &s.name },
        opponent: &b.opponent,
        easy: b.easy,
        deck: &b.deck,
        scenario: b.scenario.as_deref(),
        first: b.first,
    };
    let mut setup = against(state, mine, &rival, all, player_name, seed)?;
    setup.background = Backing::first(&[&b.table_background, &c.table_background]);
    Ok(setup)
}

/// Count a battle's result. `None`: it is not the one being fought.
pub fn fought(
    state: &State,
    c: &Campaign,
    j: &mut Journey,
    all: &[decks::Deck],
    seed: &str,
    outcome: Outcome,
    purse: &mut dyn Purse,
) -> Option<Vec<Reward>> {
    let f = j.fight.clone().filter(|f| f.seed == seed)?;
    j.fight = None;
    let s = stop(c, &f.stop).ok()?;
    let StopKind::Battle { battle } = &s.does else {
        return None;
    };
    match outcome {
        Outcome::Won => {
            let mut got = finish(state, c, j, all, s, None, purse);
            let pay: Vec<Reward> = (battle.every_win.iter())
                .filter(|p| p.amount > 0)
                .map(|p| Reward::Currency {
                    currency: p.currency.clone(),
                    amount: p.amount,
                })
                .collect();
            purse.grant(state, &pay);
            got.extend(pay);
            Some(got)
        }
        Outcome::Lost => {
            j.lost.insert(f.stop);
            Some(vec![])
        }
        // A draw is neither: the next try is free.
        Outcome::Drawn => Some(vec![]),
    }
}

// ------------------------------------------------------- the studio's test

/// A campaign tried out in the studio: the screen keeps the journey.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tested {
    pub journey: Journey,
    pub view: CampaignView,
    pub got: Vec<Reward>,
}

/// One step of a test, or none to look at it.
pub fn test_step(
    project: &Project,
    id: &str,
    mut j: Journey,
    s: Option<Step>,
) -> CoreResult<Tested> {
    let state = with_deck_rules(State::load(&project.db().conn())?, id);
    let all = decks::list(project.db())?;
    let c = find(&state, id)?;
    let mut purse = TestPurse {
        packs: std::mem::take(&mut j.packs),
    };
    let got = match s {
        Some(s) => step(&state, c, &mut j, &all, &mut purse, &s, true)?,
        None => vec![],
    };
    j.packs = purse.packs;
    Ok(Tested {
        view: view(&state, c, &j, &all, vec![], j.packs.clone()),
        journey: j,
        got,
    })
}

/// Set up a battle of a test; `deck`: a project deck, where players bring
/// their own.
pub fn test_fight(
    project: &Project,
    id: &str,
    mut j: Journey,
    stop: &str,
    deck: Option<&str>,
) -> CoreResult<(Journey, BenchSetup)> {
    let state = with_deck_rules(State::load(&project.db().conn())?, id);
    let all = decks::list(project.db())?;
    let c = find(&state, id)?;
    let setup = fight(
        &state,
        c,
        &mut j,
        &all,
        stop,
        "",
        &mut TestPurse::default(),
        true,
        &|| {
            (all.iter())
                .find(|d| Some(d.id.as_str()) == deck)
                .map(|d| Side::premade(&state, d, &all))
                .ok_or_else(|| refuse("choose the deck you play"))
        },
    )?;
    Ok((j, setup))
}

/// A match of a test is over; one that is not the test's battle changes
/// nothing.
pub fn test_fought(
    project: &Project,
    id: &str,
    mut j: Journey,
    game: &crate::engine::Game,
) -> CoreResult<Tested> {
    let state = with_deck_rules(State::load(&project.db().conn())?, id);
    let all = decks::list(project.db())?;
    let c = find(&state, id)?;
    let mut purse = TestPurse {
        packs: std::mem::take(&mut j.packs),
    };
    let got = crate::stats::facts(game)
        .and_then(|f| fought(&state, c, &mut j, &all, &f.key, f.outcome, &mut purse));
    j.packs = purse.packs;
    Ok(Tested {
        view: view(&state, c, &j, &all, vec![], j.packs.clone()),
        journey: j,
        got: got.unwrap_or_default(),
    })
}

/// Packs opened in a campaign, and the campaign as it is now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub opening: packs::PackOpening,
    pub view: CampaignView,
    /// The studio's test.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journey: Option<Journey>,
}

/// Cards pulled here also go to the campaign's own deck.
fn pulled(
    state: &State,
    c: &Campaign,
    j: &mut Journey,
    all: &[decks::Deck],
    opening: &packs::PackOpening,
) {
    let cards: Vec<(Reward, bool)> = (opening.cards.iter())
        .map(|p| {
            let card = Reward::Card {
                card_id: p.card_id.clone(),
                count: 1,
            };
            (card, false)
        })
        .collect();
    give(state, c, j, all, &cards, false, &mut TestPurse::default());
}

/// Open packs found in a test; the cards are only shown.
pub fn test_open(
    project: &Project,
    id: &str,
    mut j: Journey,
    pack: &str,
    count: u32,
) -> CoreResult<Opened> {
    let state = with_deck_rules(State::load(&project.db().conn())?, id);
    let all = decks::list(project.db())?;
    let c = find(&state, id)?;
    let have = j.packs.get(pack).copied().unwrap_or(0);
    if have < count {
        return Err(refuse("you do not have that many of these packs"));
    }
    let opening = packs::test_open(&state, &Default::default(), pack, count)?;
    if have == count {
        j.packs.remove(pack);
    } else {
        j.packs.insert(pack.to_string(), have - count);
    }
    pulled(&state, c, &mut j, &all, &opening);
    Ok(Opened {
        opening,
        view: view(&state, c, &j, &all, vec![], j.packs.clone()),
        journey: Some(j),
    })
}

// --------------------------------------------------------- Homebrew Player

/// `campaigns/<game id>.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CampaignStore {
    /// By campaign id.
    journeys: BTreeMap<String, Journey>,
    /// Purchases in shops outside campaigns.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    bought: BTreeMap<String, u32>,
}

/// A shop outside campaigns, as the player finds it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopView {
    pub bought: BTreeMap<String, u32>,
    pub money: Vec<Money>,
    pub got: Vec<Reward>,
    /// Decks that came with it, by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub got_decks: Vec<String>,
    /// Names of the decks its bundles hold, by id.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub decks: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deals: Vec<deals::Deal>,
}

impl Library {
    fn load_campaigns(&self, game: &str, project: &Project) -> CoreResult<CampaignStore> {
        let p = self.campaigns_file(game)?;
        if !p.exists() {
            return Ok(CampaignStore::default());
        }
        let mut s: CampaignStore = read_json(&p)?;
        self.rekey_campaigns(game, project, &mut s, true)?;
        Ok(s)
    }

    fn rekey_campaigns(
        &self,
        game: &str,
        project: &Project,
        s: &mut CampaignStore,
        to_ids: bool,
    ) -> CoreResult<()> {
        if s.journeys.values().any(|j| j.deck.is_some()) {
            let (by_key, by_id) = Self::card_maps(project, game)?;
            let map = if to_ids { &by_key } else { &by_id };
            for d in s.journeys.values_mut().filter_map(|j| j.deck.as_mut()) {
                limited::rekey(d, map);
            }
        }
        Ok(())
    }

    fn save_campaigns(&self, game: &str, project: &Project, s: &CampaignStore) -> CoreResult<()> {
        let mut s = s.clone();
        self.rekey_campaigns(game, project, &mut s, false)?;
        let p = self.campaigns_file(game)?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).at(dir)?;
        }
        write_json_atomic(&p, &s)
    }

    /// Change a journey, the player's money and collection together.
    fn on_journey<T>(
        &self,
        game: &str,
        project: &Project,
        id: &str,
        f: impl FnOnce(&State, &Campaign, &mut Journey, &[decks::Deck], &mut dyn Purse) -> CoreResult<T>,
    ) -> CoreResult<(T, CampaignView)> {
        let state = with_deck_rules(State::load(&project.db().conn())?, id);
        let all = decks::list(project.db())?;
        let c = find(&state, id)?;
        let mut s = self.load_campaigns(game, project)?;
        let mut store = self.load_collection(game)?;
        let before = store.clone();
        store.settle(&state.rules);
        let (_, keys) = Self::card_maps(project, game)?;
        let j = s.journeys.entry(id.to_string()).or_default();
        let untouched = j.clone();
        let mut purse = StorePurse {
            store: &mut store,
            keys: &keys,
        };
        let out = f(&state, c, j, &all, &mut purse)?;
        let v = view(
            &state,
            c,
            j,
            &all,
            store.all_money(&state.rules),
            store.progress.packs.clone(),
        );
        let moved = *j != untouched;
        if store != before {
            write_json_atomic(&self.collection_file(game)?, &store)?;
        }
        if moved {
            if let Err(e) = self.save_campaigns(game, project, &s) {
                // Neither or both: give the money back.
                let _ = write_json_atomic(&self.collection_file(game)?, &before);
                return Err(e);
            }
        }
        Ok((out, v))
    }

    /// Every campaign, in the game's order.
    pub fn campaigns(&self, game: &str, project: &Project) -> CoreResult<Vec<CampaignView>> {
        let state = State::load(&project.db().conn())?;
        let all = decks::list(project.db())?;
        let s = self.load_campaigns(game, project)?;
        let mut store = self.load_collection(game)?;
        store.settle(&state.rules);
        let money = store.all_money(&state.rules);
        let fresh = Journey::default();
        (state.rules.campaigns.list.iter())
            .filter(|c| c.dates.now())
            .map(|c| {
                let state = with_deck_rules(State::load(&project.db().conn())?, &c.id);
                let j = s.journeys.get(&c.id).unwrap_or(&fresh);
                Ok(view(
                    &state,
                    c,
                    j,
                    &all,
                    money.clone(),
                    store.progress.packs.clone(),
                ))
            })
            .collect()
    }

    pub fn campaign_step(
        &self,
        game: &str,
        project: &Project,
        id: &str,
        s: &Step,
    ) -> CoreResult<Stepped> {
        let (got, view) = self.on_journey(game, project, id, |state, c, j, all, purse| {
            open_now(c)?;
            step(state, c, j, all, purse, s, false)
        })?;
        Ok(Stepped { view, got })
    }

    /// Open packs the player was given, while in a campaign.
    pub fn campaign_open(
        &self,
        game: &str,
        project: &Project,
        id: &str,
        pack: &str,
        count: u32,
    ) -> CoreResult<Opened> {
        // Before the packs are gone: the campaign has to be there.
        find(&State::load(&project.db().conn())?, id)?;
        let opening = self.open_packs_paying(game, project, pack, count, PackPayment::Granted)?;
        let ((), view) = self.on_journey(game, project, id, |state, c, j, all, _| {
            pulled(state, c, j, all, &opening);
            Ok(())
        })?;
        Ok(Opened {
            opening,
            view,
            journey: None,
        })
    }

    /// Start a battle. `deck` and `secondary`: what the player brings, where
    /// the campaign or the battle does not decide.
    #[allow(clippy::too_many_arguments)]
    pub fn campaign_fight(
        &self,
        game: &str,
        project: &Project,
        id: &str,
        stop: &str,
        deck: Option<&str>,
        secondary: Option<&str>,
        player_name: &str,
    ) -> CoreResult<BenchSetup> {
        let (setup, _) = self.on_journey(game, project, id, |state, c, j, all, purse| {
            open_now(c)?;
            fight(state, c, j, all, stop, player_name, purse, false, &|| {
                let deck = deck.ok_or_else(|| refuse("choose the deck you play"))?;
                self.own_side(game, project, state, deck, secondary)
            })
        })?;
        Ok(setup)
    }

    /// Count a finished match if it was a campaign battle, and tell the
    /// player what it gave.
    pub(crate) fn campaign_match(
        &self,
        game: &str,
        project: &Project,
        f: &MatchFacts,
    ) -> CoreResult<()> {
        if !self.campaigns_file(game)?.exists() {
            return Ok(());
        }
        let s = self.load_campaigns(game, project)?;
        let Some(id) = (s.journeys.iter())
            .find(|(_, j)| j.fight.as_ref().is_some_and(|x| x.seed == f.key))
            .map(|(id, _)| id.clone())
        else {
            return Ok(());
        };
        let won = f.outcome == Outcome::Won;
        let ((name, got), _) = self.on_journey(game, project, &id, |state, c, j, all, purse| {
            let at = j.fight.as_ref().map(|x| x.stop.clone()).unwrap_or_default();
            let name = stop(c, &at).map(|s| s.name.clone()).unwrap_or_default();
            let got = fought(state, c, j, all, &f.key, f.outcome, purse);
            Ok((name, got.unwrap_or_default()))
        })?;
        if won {
            let mut store = self.load_collection(game)?;
            progress::tell(
                &mut store,
                progress::News {
                    kind: progress::NewsKind::Campaign,
                    name,
                    rewards: got,
                },
            );
            write_json_atomic(&self.collection_file(game)?, &store)?;
        }
        Ok(())
    }

    /// A shop outside campaigns; `item`: buy it.
    pub fn single_shop(
        &self,
        game: &str,
        project: &Project,
        shop: &str,
        item: Option<&str>,
        deal: bool,
    ) -> CoreResult<ShopView> {
        let state = State::load(&project.db().conn())?;
        let shop = (state.rules.campaigns.shop(shop))
            .filter(|s| s.campaign.is_none())
            .ok_or_else(|| refuse("this game does not have that shop"))?;
        let mut s = self.load_campaigns(game, project)?;
        let mut store = self.load_collection(game)?;
        let mut got = vec![];
        let mut got_decks = vec![];
        let bundled: Vec<&String> = shop.items.iter().flat_map(|i| &i.decks).collect();
        let every = if bundled.is_empty() {
            vec![]
        } else {
            decks::list(project.db())?
        };
        let all: Vec<&decks::Deck> = (every.iter())
            .filter(|d| bundled.contains(&&d.id))
            .collect();
        let before = store.clone();
        store.settle(&state.rules);
        if item.is_none() && store != before {
            write_json_atomic(&self.collection_file(game)?, &store)?;
        }
        if let Some(item) = item {
            let alone = (shop.items.iter())
                .find(|i| i.id == item && i.decks.is_empty() && i.with.is_empty());
            if alone.is_some_and(|i| store.wasted_on(&state, &i.sells)) {
                return Err(refuse("you already have everything in this"));
            }
            let (_, keys) = Self::card_maps(project, game)?;
            let mut purse = StorePurse {
                store: &mut store,
                keys: &keys,
            };
            let i = buy(&state, shop, item, deal, &mut s.bought, &mut purse)?;
            got = i.goods().cloned().collect();
            purse.grant(&state, &got);
            if !i.decks.is_empty() {
                purse.decks(&state, &every, &i.decks);
                got_decks = (all.iter().filter(|d| i.decks.contains(&d.id)))
                    .map(|d| d.name.clone())
                    .collect();
            }
            write_json_atomic(&self.collection_file(game)?, &store)?;
            if let Err(e) = self.save_campaigns(game, project, &s) {
                let _ = write_json_atomic(&self.collection_file(game)?, &before);
                return Err(e);
            }
        }
        Ok(ShopView {
            money: store.all_money(&state.rules),
            deals: deals::view(shop, &s.bought, dates::today()),
            bought: deals::counts(&state.rules.campaigns.shops, &s.bought, dates::today()),
            got,
            got_decks,
            decks: (all.into_iter().map(|d| (d.id.clone(), d.name.clone()))).collect(),
        })
    }
}
