//! Runs: a line of fights with a deck that grows on the way (see
//! `setup::runs`). Between fights the player takes a card, removes one or
//! takes an upgrade; one loss ends the run and pays its prizes. Homebrew
//! Player keeps one run a game (`runs/<game id>.json`, cards by card key);
//! the studio's test keeps it on the screen.
//!
//! Who comes next and what is offered are drawn once and written down, so
//! leaving the game does not draw them again.

use crate::campaign::{Purse, StorePurse, TestPurse};
use crate::decks;
use crate::engine::bench::BenchSetup;
use crate::engine::{rng, Game};
use crate::error::{CoreResult, IoContext};
use crate::fsutil::{now_iso, write_json_atomic};
use crate::packs;
use crate::player::{refuse, Library};
use crate::progress::{self, Money};
use crate::project::Project;
use crate::setup::campaigns::CardCount;
use crate::setup::goals::{DeckStyle, Reward};
use crate::setup::opponents::Handicap;
use crate::setup::refs::State;
use crate::setup::runs::{Carry, Run, Upgrade};
use crate::stats::Outcome;
use crate::versus::{against, Rival, Side};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_RESULTS: usize = 50;

/// What the player chooses from after a win.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Offer {
    pub cards: Vec<String>,
    pub upgrades: Vec<String>,
    /// What was given back of the carried resource, and at a rest stop.
    #[serde(skip_serializing_if = "is_zero")]
    pub healed: i64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rested: bool,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// A run being played.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Current {
    /// The run's id.
    pub run: String,
    pub started_at: String,
    /// The random numbers still to come, in decimal, as screens cannot hold
    /// every number.
    pub rng: String,
    pub wins: u32,
    pub deck: Vec<CardCount>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub secondary: Vec<CardCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    #[serde(skip_serializing_if = "DeckStyle::is_empty")]
    pub style: DeckStyle,
    /// Upgrade ids, one entry for each time taken.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub upgrades: Vec<String>,
    /// What is left of the carried resource. Missing before the first win.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<i64>,
    /// The next opponent, and the ones met: places in the run's list.
    pub foe: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub met: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer: Option<Offer>,
    /// The seed of a fight that was started and is not over.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fight: Option<String>,
}

/// How a run ended.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunResult {
    pub run: String,
    /// Kept, in case the run is gone from the game.
    pub name: String,
    pub wins: u32,
    pub fights: u32,
    pub at: String,
}

/// What a player does between fights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RunStep {
    /// Set out with one of the starting decks (its place in the list).
    Start {
        starter: usize,
    },
    TakeCard {
        card_id: String,
    },
    TakeUpgrade {
        upgrade: String,
    },
    RemoveCard {
        card_id: String,
    },
    Skip,
    GiveUp,
}

/// What is left of the carried resource, out of what.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub resource: String,
    /// Missing before the first win: all of it.
    pub left: Option<i64>,
    pub full: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentView {
    pub run: String,
    pub wins: u32,
    pub deck: Vec<CardCount>,
    pub leader: Option<String>,
    pub upgrades: Vec<String>,
    pub kept: Option<Kept>,
    /// Who comes next.
    pub foe: String,
    pub boss: bool,
    pub offer: Option<Offer>,
    pub can_remove: bool,
    /// A fight was started and is not over.
    pub fighting: bool,
}

/// A step's result: the run as it is now, or how it ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    pub current: Option<CurrentView>,
    pub ended: Option<RunResult>,
    /// What the player got for it.
    pub got: Vec<Reward>,
}

pub fn find<'a>(state: &'a State, id: &str) -> CoreResult<&'a Run> {
    (state.rules.campaigns.runs.iter())
        .find(|r| r.id == id)
        .ok_or_else(|| refuse("this game does not have that run"))
}

fn draw(c: &mut Current, n: u64) -> usize {
    let mut state: u64 = c.rng.parse().unwrap_or_else(|_| packs::random_seed());
    let got = rng::below(&mut state, n.max(1)) as usize;
    c.rng = state.to_string();
    got
}

/// Pick up to `n` different things, each as often as its weight says.
fn draw_weighted(c: &mut Current, mut from: Vec<(String, u32)>, n: u32) -> Vec<String> {
    let mut out = vec![];
    while out.len() < n as usize && !from.is_empty() {
        let total: u64 = from.iter().map(|(_, w)| u64::from(*w)).sum();
        let mut at = draw(c, total) as u64;
        let i = (from.iter())
            .position(|(_, w)| {
                let hit = at < u64::from(*w);
                at = at.saturating_sub(u64::from(*w));
                hit
            })
            .unwrap_or(0);
        out.push(from.remove(i).0);
    }
    out
}

/// Choose who comes next: a boss if one can, and nobody twice before
/// everyone had a turn.
fn next_foe(run: &Run, c: &mut Current) {
    let fight = c.wins + 1;
    let here = |boss: bool| -> Vec<usize> {
        (run.foes.iter().enumerate())
            .filter(|(_, f)| f.comes_in(fight) && f.boss == boss)
            .map(|(i, _)| i)
            .collect()
    };
    let mut all = here(true);
    if all.is_empty() {
        all = here(false);
    }
    let fresh: Vec<usize> = all.iter().filter(|i| !c.met.contains(i)).copied().collect();
    let from = if fresh.is_empty() { all } else { fresh };
    if !from.is_empty() {
        c.foe = from[draw(c, from.len() as u64)];
    }
}

fn counts(ids: impl IntoIterator<Item = String>) -> Vec<CardCount> {
    let mut out: Vec<CardCount> = vec![];
    for id in ids {
        match out.iter_mut().find(|e| e.card_id == id) {
            Some(e) => e.count += 1,
            None => out.push(CardCount {
                card_id: id,
                count: 1,
            }),
        }
    }
    out
}

fn flat(list: &[CardCount]) -> Vec<String> {
    (list.iter())
        .flat_map(|e| std::iter::repeat_n(e.card_id.clone(), e.count as usize))
        .collect()
}

fn size(list: &[CardCount]) -> u32 {
    list.iter().map(|e| e.count).sum()
}

fn taken<'a>(run: &'a Run, c: &'a Current) -> impl Iterator<Item = &'a Upgrade> {
    (c.upgrades.iter()).filter_map(|id| run.upgrades.iter().find(|u| &u.id == id))
}

/// Set out with a starting deck.
pub fn start(
    state: &State,
    run: &Run,
    all: &[decks::Deck],
    starter: usize,
    seed: u64,
) -> CoreResult<Current> {
    let deck = (run.starters.get(starter))
        .and_then(|id| all.iter().find(|d| &d.id == id))
        .ok_or_else(|| refuse("choose a deck to start with"))?;
    if run.foes.is_empty() {
        return Err(refuse("there is nobody to fight in this run"));
    }
    let side = Side::premade(state, deck, all);
    let mut c = Current {
        run: run.id.clone(),
        started_at: now_iso(),
        rng: rng::seed(seed).to_string(),
        deck: counts(side.cards),
        secondary: counts(side.secondary),
        leader: side.leader,
        style: side.style,
        ..Current::default()
    };
    next_foe(run, &mut c);
    Ok(c)
}

/// What a match starts with of the carried resource, without upgrades: the
/// leader's own amount or the game's.
fn usual_start(state: &State, c: &Current, resource: &str) -> i64 {
    let of_leader = (c.leader.as_ref())
        .filter(|_| {
            state
                .rules
                .deck
                .leader
                .as_ref()
                .is_some_and(|l| l.leader_stats)
        })
        .and_then(|id| state.cards.iter().find(|x| &x.id == id))
        .and_then(|x| crate::setup::leader::of_values(&x.values))
        .and_then(|l| l.resources.get(resource).and_then(|r| r.starting));
    of_leader.unwrap_or_else(|| {
        (state.resources.iter())
            .find(|(i, _)| i.id == resource)
            .map_or(0, |(_, d)| d.starting_value)
    })
}

/// How much of the carried resource a player at full strength has.
fn full(state: &State, run: &Run, c: &Current, carry: &Carry) -> i64 {
    let more: i64 = taken(run, c)
        .filter_map(|u| u.bonus.start.get(&carry.resource))
        .sum();
    usual_start(state, c, &carry.resource) + more
}

/// The part of `percent` of what is missing. Works for Health that runs
/// out and for damage that adds up; having more than usual loses nothing.
fn regain(left: i64, full: i64, percent: u32) -> i64 {
    let gap = full - left;
    let gap = if full > 0 { gap.max(0) } else { gap.min(0) };
    let part = gap * i64::from(percent);
    // Rounded in the player's favor.
    (part + 99 * part.signum()) / 100
}

fn offer(state: &State, run: &Run, c: &mut Current) -> Offer {
    let live: HashSet<&str> = (state.cards.iter())
        .filter(|x| x.deleted_at.is_none())
        .map(|x| x.id.as_str())
        .collect();
    let wins = c.wins;
    let now = |from: Option<u32>| from.is_none_or(|n| wins >= n);
    let cards = (run.cards.iter())
        .filter(|x| now(x.from) && live.contains(x.card_id.as_str()))
        .map(|x| (x.card_id.clone(), x.weight))
        .collect();
    let upgrades = (run.upgrades.iter())
        .filter(|u| now(u.from))
        .filter(|u| c.upgrades.iter().filter(|id| **id == u.id).count() < u.limit as usize)
        .map(|u| (u.id.clone(), u.weight))
        .collect();
    Offer {
        cards: draw_weighted(c, cards, run.card_offers),
        upgrades: draw_weighted(c, upgrades, run.upgrade_offers),
        ..Offer::default()
    }
}

fn can_remove(run: &Run, c: &Current) -> bool {
    run.can_remove && size(&c.deck) > run.min_cards.max(1)
}

fn finish(run: &Run, c: &Current) -> (RunResult, Vec<Reward>) {
    let got = (run.prizes.iter())
        .filter(|p| p.wins <= c.wins)
        .flat_map(|p| p.rewards.iter().cloned())
        .collect();
    let end = RunResult {
        run: run.id.clone(),
        name: run.name.clone(),
        wins: c.wins,
        fights: run.fights,
        at: now_iso(),
    };
    (end, got)
}

/// Do something between fights. `Some`: that ended the run.
fn step(run: &Run, c: &mut Current, s: &RunStep) -> CoreResult<Option<(RunResult, Vec<Reward>)>> {
    if *s == RunStep::GiveUp {
        return Ok(Some(finish(run, c)));
    }
    let offer = (c.offer.clone()).ok_or_else(|| refuse("win a fight first"))?;
    match s {
        RunStep::TakeCard { card_id } => {
            if !offer.cards.contains(card_id) {
                return Err(refuse("that card is not offered"));
            }
            match c.deck.iter_mut().find(|e| &e.card_id == card_id) {
                Some(e) => e.count += 1,
                None => c.deck.push(CardCount {
                    card_id: card_id.clone(),
                    count: 1,
                }),
            }
        }
        RunStep::TakeUpgrade { upgrade } => {
            if !offer.upgrades.contains(upgrade) {
                return Err(refuse("that upgrade is not offered"));
            }
            let gives = (run.carry.as_ref())
                .zip(run.upgrades.iter().find(|u| &u.id == upgrade))
                .and_then(|(k, u)| u.bonus.start.get(&k.resource));
            if let (Some(left), Some(n)) = (c.left.as_mut(), gives) {
                *left += n;
            }
            c.upgrades.push(upgrade.clone());
        }
        RunStep::RemoveCard { card_id } => {
            if !can_remove(run, c) {
                return Err(refuse("this deck cannot get smaller"));
            }
            let e = (c.deck.iter_mut())
                .find(|e| &e.card_id == card_id)
                .ok_or_else(|| refuse("that card is not in the deck"))?;
            e.count -= 1;
            c.deck.retain(|e| e.count > 0);
        }
        RunStep::Skip => {}
        RunStep::Start { .. } | RunStep::GiveUp => {
            return Err(refuse("finish or give up the run you are on first"))
        }
    }
    c.offer = None;
    next_foe(run, c);
    Ok(None)
}

/// Everything the upgrades add up to.
fn bonus(run: &Run, c: &Current) -> Handicap {
    let mut out = Handicap::default();
    let add = |to: &mut BTreeMap<String, i64>, from: &BTreeMap<String, i64>| {
        for (k, n) in from {
            *to.entry(k.clone()).or_default() += n;
        }
    };
    for b in taken(run, c).map(|u| &u.bonus) {
        add(&mut out.start, &b.start);
        add(&mut out.per_turn, &b.per_turn);
        add(&mut out.start_pools, &b.start_pools);
        add(&mut out.per_turn_pools, &b.per_turn_pools);
        out.start_cards += b.start_cards;
        out.cards_per_turn += b.cards_per_turn;
    }
    out
}

/// Set the table for the next fight. One left in the middle is dealt again
/// as it was.
fn fight(
    state: &State,
    run: &Run,
    c: &mut Current,
    all: &[decks::Deck],
    player_name: &str,
) -> CoreResult<BenchSetup> {
    if c.offer.is_some() {
        return Err(refuse("choose what to take first"));
    }
    // An update of the game may have changed who is there.
    if !(run.foes.get(c.foe)).is_some_and(|f| f.comes_in(c.wins + 1)) {
        next_foe(run, c);
    }
    let foe = (run.foes.get(c.foe)).ok_or_else(|| refuse("there is nobody to fight here"))?;
    let seed = match c.fight.as_ref().and_then(|s| s.parse().ok()) {
        Some(seed) => seed,
        None => rng::seed(packs::random_seed()),
    };
    let live: HashSet<&str> = state.cards.iter().map(|x| x.id.as_str()).collect();
    let there = |list: &[CardCount]| -> Vec<String> {
        let mut v = flat(list);
        v.retain(|id| live.contains(id.as_str()));
        v
    };
    let mine = Side {
        cards: there(&c.deck),
        leader: c.leader.clone(),
        secondary: there(&c.secondary),
        style: c.style.clone(),
        ..Side::default()
    };
    let rival = Rival {
        name: &foe.name,
        opponent: &foe.opponent,
        easy: foe.easy,
        deck: &foe.deck,
        scenario: foe.scenario.as_deref(),
        first: run.first,
    };
    let mut setup = against(state, mine, &rival, all, player_name, seed)?;
    setup.background = run.table_background.clone();
    let seat = &mut setup.seats[0];
    let mut bonus = bonus(run, c);
    if let Some((k, left)) = run.carry.as_ref().zip(c.left) {
        // What is left already has the upgrades in it.
        bonus.start.remove(&k.resource);
        seat.start.insert(k.resource.clone(), left);
    }
    seat.handicap = (!bonus.is_empty()).then_some(bonus);
    seat.upgraded = !c.upgrades.is_empty();
    seat.boons = taken(run, c)
        .filter(|u| live.contains(u.card_id.as_str()))
        .map(|u| u.card_id.clone())
        .collect();
    c.fight = Some(seed.to_string());
    Ok(setup)
}

/// Count a finished match. `None`: it is not this run's fight.
/// `Some(Some(_))`: it ended the run.
#[allow(clippy::type_complexity)]
fn fought(
    state: &State,
    run: &Run,
    c: &mut Current,
    game: &Game,
) -> Option<Option<(RunResult, Vec<Reward>)>> {
    let f = crate::stats::facts(game).filter(|f| c.fight.as_deref() == Some(&f.key))?;
    c.fight = None;
    match f.outcome {
        // Fought again, with new cards.
        Outcome::Drawn => return Some(None),
        Outcome::Lost => return Some(Some(finish(run, c))),
        Outcome::Won => {}
    }
    let left = (run.carry.as_ref()).and_then(|k| {
        (game.state().players.first())?
            .resources
            .get(&k.resource)
            .copied()
    });
    Some(won(state, run, c, left))
}

/// A fight is won, with so much `left` of what carries over. `Some`: it was
/// the last one.
fn won(
    state: &State,
    run: &Run,
    c: &mut Current,
    left: Option<i64>,
) -> Option<(RunResult, Vec<Reward>)> {
    c.wins += 1;
    c.met.push(c.foe);
    if c.wins >= run.fights {
        return Some(finish(run, c));
    }
    let (mut healed, mut rested) = (0, false);
    if let Some(k) = &run.carry {
        let full = full(state, run, c, k);
        let end = left.unwrap_or(full);
        // Whoever wins goes on, even with nothing left.
        let end = if full > 0 { end.max(1) } else { end };
        healed = regain(end, full, k.after_win);
        rested = k.rest_every > 0 && c.wins.is_multiple_of(k.rest_every);
        if rested {
            healed += regain(end + healed, full, k.rest);
        }
        c.left = Some(end + healed);
    }
    let o = Offer {
        healed,
        rested,
        ..offer(state, run, c)
    };
    if o.cards.is_empty() && o.upgrades.is_empty() && !can_remove(run, c) && !rested {
        next_foe(run, c);
    } else {
        c.offer = Some(o);
    }
    None
}

fn view(state: &State, run: &Run, c: &Current, all: &[decks::Deck]) -> CurrentView {
    let foe = run.foes.get(c.foe);
    CurrentView {
        run: c.run.clone(),
        wins: c.wins,
        deck: c.deck.clone(),
        leader: c.leader.clone(),
        upgrades: c.upgrades.clone(),
        kept: run.carry.as_ref().map(|k| Kept {
            resource: k.resource.clone(),
            left: c.left,
            full: full(state, run, c, k),
        }),
        foe: foe
            .map(|f| {
                let r = Rival {
                    name: &f.name,
                    opponent: &f.opponent,
                    easy: f.easy,
                    deck: &f.deck,
                    scenario: None,
                    first: None,
                };
                r.shown(state, all)
            })
            .unwrap_or_default(),
        boss: foe.is_some_and(|f| f.boss),
        offer: c.offer.clone(),
        can_remove: can_remove(run, c),
        fighting: c.fight.is_some(),
    }
}

// ------------------------------------------------------------------ studio

/// A run tried out in the studio: the screen keeps it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestedRun {
    /// Missing once the run is over.
    pub run: Option<Current>,
    #[serde(flatten)]
    pub state: RunState,
}

fn tested(
    state: &State,
    run: &Run,
    all: &[decks::Deck],
    c: Current,
    end: Option<(RunResult, Vec<Reward>)>,
) -> TestedRun {
    let going = end.is_none();
    let (ended, got) = end.unzip();
    TestedRun {
        state: RunState {
            current: going.then(|| view(state, run, &c, all)),
            ended,
            got: got.unwrap_or_default(),
        },
        run: going.then_some(c),
    }
}

/// One step of a test, or none to look at it. `wins`: set out as if so many
/// fights were won already.
pub fn test_step(
    project: &Project,
    id: &str,
    current: Option<Current>,
    s: Option<&RunStep>,
    wins: u32,
) -> CoreResult<TestedRun> {
    let state = State::load(&project.db().conn())?;
    let all = decks::list(project.db())?;
    let run = find(&state, id)?;
    if let Some(RunStep::Start { starter }) = s {
        let mut c = start(&state, run, &all, *starter, packs::random_seed())?;
        if wins > 0 {
            c.wins = wins.min(run.fights.saturating_sub(1));
            next_foe(run, &mut c);
        }
        return Ok(tested(&state, run, &all, c, None));
    }
    let mut c = current.ok_or_else(|| refuse("start the run first"))?;
    let end = match s {
        Some(s) => step(run, &mut c, s)?,
        None => None,
    };
    if let Some((_, got)) = &end {
        TestPurse::default().grant(&state, got);
    }
    Ok(tested(&state, run, &all, c, end))
}

pub fn test_fight(
    project: &Project,
    id: &str,
    mut c: Current,
) -> CoreResult<(Current, BenchSetup)> {
    let state = State::load(&project.db().conn())?;
    let all = decks::list(project.db())?;
    let setup = fight(&state, find(&state, id)?, &mut c, &all, "")?;
    Ok((c, setup))
}

/// A match of a test is over; one that is not the test's fight changes
/// nothing.
pub fn test_fought(
    project: &Project,
    id: &str,
    mut c: Current,
    game: &Game,
) -> CoreResult<TestedRun> {
    let state = State::load(&project.db().conn())?;
    let all = decks::list(project.db())?;
    let run = find(&state, id)?;
    let end = fought(&state, run, &mut c, game).flatten();
    Ok(tested(&state, run, &all, c, end))
}

/// Count the fight a test is at as won, without playing it.
pub fn test_win(project: &Project, id: &str, mut c: Current) -> CoreResult<TestedRun> {
    let state = State::load(&project.db().conn())?;
    let all = decks::list(project.db())?;
    let run = find(&state, id)?;
    if c.offer.is_some() {
        return Err(refuse("choose what to take first"));
    }
    c.fight = None;
    let left = c.left;
    let end = won(&state, run, &mut c, left);
    Ok(tested(&state, run, &all, c, end))
}

// --------------------------------------------------------- Homebrew Player

/// `runs/<game id>.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RunStore {
    #[serde(skip_serializing_if = "Option::is_none")]
    current: Option<Current>,
    /// Newest first.
    results: Vec<RunResult>,
    /// Run id -> most fights won.
    best: BTreeMap<String, u32>,
}

/// The game's runs, as the player finds them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunsView {
    #[serde(flatten)]
    pub state: RunState,
    pub results: Vec<RunResult>,
    pub best: BTreeMap<String, u32>,
    pub money: Vec<Money>,
    /// The decks runs start with. Players may not find them elsewhere.
    pub starters: Vec<Starter>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Starter {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cards: Vec<CardCount>,
}

impl Library {
    fn load_runs(&self, game: &str, project: &Project) -> CoreResult<RunStore> {
        let p = self.runs_file(game)?;
        if !p.exists() {
            return Ok(RunStore::default());
        }
        let text = std::fs::read_to_string(&p).at(&p)?;
        let mut s: RunStore = serde_json::from_str(&text)
            .map_err(|e| refuse(format!("the saved run cannot be read: {e}")))?;
        if let Some(c) = &mut s.current {
            let (by_key, _) = Self::card_maps(project, game)?;
            rekey(c, &by_key);
        }
        Ok(s)
    }

    fn save_runs(&self, game: &str, project: &Project, s: &RunStore) -> CoreResult<()> {
        let mut s = s.clone();
        if let Some(c) = &mut s.current {
            let (_, by_id) = Self::card_maps(project, game)?;
            rekey(c, &by_id);
        }
        let p = self.runs_file(game)?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).at(dir)?;
        }
        write_json_atomic(&p, &s)
    }

    /// Write the run down, and what its end pays.
    fn keep_run(
        &self,
        game: &str,
        project: &Project,
        state: &State,
        s: &mut RunStore,
        end: Option<(RunResult, Vec<Reward>)>,
        tell: bool,
    ) -> CoreResult<(Option<RunResult>, Vec<Reward>)> {
        let Some((end, got)) = end else {
            self.save_runs(game, project, s)?;
            return Ok((None, vec![]));
        };
        s.current = None;
        let best = s.best.entry(end.run.clone()).or_default();
        *best = (*best).max(end.wins);
        s.results.insert(0, end.clone());
        s.results.truncate(MAX_RESULTS);
        let mut store = self.load_collection(game)?;
        let before = store.clone();
        let (_, keys) = Self::card_maps(project, game)?;
        StorePurse {
            store: &mut store,
            keys: &keys,
        }
        .grant(state, &got);
        if tell {
            let news = progress::News {
                kind: progress::NewsKind::Run,
                name: format!("{}: {} of {} won", end.name, end.wins, end.fights),
                rewards: got.clone(),
            };
            progress::tell(&mut store, news);
        }
        write_json_atomic(&self.collection_file(game)?, &store)?;
        if let Err(e) = self.save_runs(game, project, s) {
            // Neither or both.
            let _ = write_json_atomic(&self.collection_file(game)?, &before);
            return Err(e);
        }
        Ok((Some(end), got))
    }

    fn runs_view(
        &self,
        game: &str,
        project: &Project,
        state: &State,
        s: RunStore,
        (ended, got): (Option<RunResult>, Vec<Reward>),
    ) -> CoreResult<RunsView> {
        let all = decks::list(project.db())?;
        let first: HashSet<&str> = (state.rules.campaigns.runs.iter())
            .flat_map(|r| r.starters.iter().map(String::as_str))
            .collect();
        let starters = (all.iter())
            .filter(|d| first.contains(d.id.as_str()))
            .map(|d| Starter {
                id: d.id.clone(),
                name: d.name.clone(),
                description: d.description.clone(),
                cards: counts(d.card_ids()),
            })
            .collect();
        // A run an update took away cannot go on.
        let current = (s.current.as_ref())
            .and_then(|c| Some((find(state, &c.run).ok()?, c)))
            .map(|(run, c)| view(state, run, c, &all));
        Ok(RunsView {
            state: RunState {
                current,
                ended,
                got,
            },
            results: s.results,
            best: s.best,
            starters,
            money: self.load_collection(game)?.all_money(&state.rules),
        })
    }

    pub fn runs(&self, game: &str, project: &Project) -> CoreResult<RunsView> {
        let state = State::load(&project.db().conn())?;
        let s = self.load_runs(game, project)?;
        self.runs_view(game, project, &state, s, (None, vec![]))
    }

    /// `run`: which one, to start it.
    pub fn run_step(
        &self,
        game: &str,
        project: &Project,
        run: &str,
        what: &RunStep,
    ) -> CoreResult<RunsView> {
        let state = State::load(&project.db().conn())?;
        let mut s = self.load_runs(game, project)?;
        let going = (s.current.as_ref()).is_some_and(|c| find(&state, &c.run).is_ok());
        let end = match (what, s.current.as_mut()) {
            (RunStep::Start { starter }, _) if !going => {
                let all = decks::list(project.db())?;
                let run = find(&state, run)?;
                s.current = Some(start(&state, run, &all, *starter, packs::random_seed())?);
                None
            }
            (_, Some(c)) if going => {
                let run = find(&state, &c.run)?;
                step(run, c, what)?
            }
            _ => return Err(refuse("start a run first")),
        };
        let end = self.keep_run(game, project, &state, &mut s, end, false)?;
        self.runs_view(game, project, &state, s, end)
    }

    pub fn run_fight(
        &self,
        game: &str,
        project: &Project,
        player_name: &str,
    ) -> CoreResult<BenchSetup> {
        let state = State::load(&project.db().conn())?;
        let all = decks::list(project.db())?;
        let mut s = self.load_runs(game, project)?;
        let c = (s.current.as_mut()).ok_or_else(|| refuse("start a run first"))?;
        let setup = fight(&state, find(&state, &c.run)?, c, &all, player_name)?;
        self.save_runs(game, project, &s)?;
        Ok(setup)
    }

    /// Count a finished match if it was the run's fight.
    pub(crate) fn run_match(&self, id: &str, project: &Project, game: &Game) -> CoreResult<()> {
        if !self.runs_file(id)?.exists() {
            return Ok(());
        }
        let mut s = self.load_runs(id, project)?;
        let Some(c) = s.current.as_mut().filter(|c| c.fight.is_some()) else {
            return Ok(());
        };
        let state = State::load(&project.db().conn())?;
        let Some(end) = fought(&state, find(&state, &c.run)?, c, game) else {
            return Ok(());
        };
        self.keep_run(id, project, &state, &mut s, end, true)?;
        Ok(())
    }
}

/// Between card ids and card keys, which survive an update.
fn rekey(c: &mut Current, map: &HashMap<String, String>) {
    for list in [&mut c.deck, &mut c.secondary] {
        *list = (list.iter())
            .filter_map(|e| {
                Some(CardCount {
                    card_id: map.get(&e.card_id)?.clone(),
                    count: e.count,
                })
            })
            .collect();
    }
    if let Some(o) = &mut c.offer {
        o.cards = o.cards.iter().filter_map(|x| map.get(x).cloned()).collect();
    }
    c.leader = c.leader.as_ref().and_then(|l| map.get(l).cloned());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::runs::Foe;

    #[test]
    fn what_was_lost_comes_back_in_parts() {
        assert_eq!(regain(10, 20, 50), 5);
        assert_eq!(regain(1, 20, 30), 6);
        assert_eq!(regain(25, 20, 50), 0);
        // Damage that adds up from nothing.
        assert_eq!(regain(8, 0, 50), -4);
        assert_eq!(regain(20, 20, 100), 0);
    }

    #[test]
    fn bosses_come_in_their_fight_and_nobody_twice_in_a_row() {
        let foe = |from, to, boss| Foe {
            from,
            to,
            boss,
            ..Foe::default()
        };
        let run = Run {
            foes: vec![
                foe(None, Some(4), false),
                foe(None, Some(4), false),
                foe(Some(3), None, false),
                foe(Some(4), Some(4), true),
            ],
            ..Run::default()
        };
        for seed in 0..40u64 {
            let mut c = Current {
                rng: rng::seed(seed).to_string(),
                ..Current::default()
            };
            let mut met = vec![];
            for wins in 0..5 {
                c.wins = wins;
                next_foe(&run, &mut c);
                met.push(c.foe);
                c.met.push(c.foe);
            }
            assert_ne!(met[0], met[1]);
            assert!(met[0] < 2 && met[1] < 2);
            assert_eq!(&met[2..], [2, 3, 2]);
        }
    }

    #[test]
    fn heavier_cards_are_offered_more_often() {
        let mut c = Current {
            rng: rng::seed(5).to_string(),
            ..Current::default()
        };
        let from = || vec![("common".to_string(), 9), ("rare".to_string(), 1)];
        let first = (0..1000)
            .filter(|_| draw_weighted(&mut c, from(), 1) == ["common"])
            .count();
        assert!((850..950).contains(&first), "{first}");
        let both = draw_weighted(&mut c, from(), 5);
        assert_eq!(both.len(), 2);
    }
}
