//! Runs: a line of fights with a deck that grows on the way. After each win
//! the player takes a card, removes one or takes an upgrade; one loss ends
//! the run. Definitions only (`rules.campaigns.runs`); `crate::run` plays
//! them.

use super::campaigns::GoesFirst;
use super::frontend::Screen;
use super::goals::{check_rewards, Reward};
use super::hub::{check_backing, Backing};
use super::model::{GameRules, SetupKind};
use super::opponents::Handicap;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_RUNS: usize = 20;
pub const MAX_FIGHTS: u32 = 50;
const MAX_LISTED: usize = 200;
const MAX_CARDS: usize = 5000;
const MAX_WEIGHT: u32 = 1000;

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}
fn one() -> u32 {
    1
}
fn is_one(n: &u32) -> bool {
    *n == 1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Run {
    /// Stable, so a run being played survives a rename.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// What lies behind the run's own panels: background, scenery, pictures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
    /// Decks to start with, by id; the player picks one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub starters: Vec<String>,
    /// Wins it takes to finish.
    pub fights: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub foes: Vec<Foe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<GoesFirst>,
    /// Cards that can be offered after a win.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<OfferCard>,
    /// How many cards to choose from (0: none).
    pub card_offers: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub upgrades: Vec<Upgrade>,
    /// How many upgrades to choose from (0: none).
    pub upgrade_offers: u32,
    /// The player may remove a card from the deck instead.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub can_remove: bool,
    /// The deck cannot get smaller than this by removing cards.
    pub min_cards: u32,
    /// A resource that goes on from fight to fight, such as Health.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carry: Option<Carry>,
    /// Given when the run ends, by how many fights were won.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prizes: Vec<RunPrize>,
    /// What the table looks like in its matches; empty: the game's own table.
    #[serde(skip_serializing_if = "Backing::is_default")]
    pub table_background: Backing,
}

impl Default for Run {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            image_asset_id: None,
            table_background: Backing::default(),
            screen: None,
            starters: vec![],
            fights: 8,
            foes: vec![],
            first: None,
            cards: vec![],
            card_offers: 3,
            upgrades: vec![],
            upgrade_offers: 1,
            can_remove: true,
            min_cards: 10,
            carry: None,
            prizes: vec![],
        }
    }
}

/// Someone to fight, and when.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Foe {
    /// Shown to the player; empty: the opponent's or the deck's name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A saved scenario whose board the fight starts from, by id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    /// A creator-made computer opponent, by id; empty: a plain one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub opponent: String,
    /// A plain opponent plays at the easy level.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub easy: bool,
    /// Its deck, by id.
    pub deck: String,
    /// The fights it can turn up in, counted from 1. Missing: from the
    /// first, to the last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<u32>,
    /// Comes before everyone who is not a boss in the fights it can turn up in.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub boss: bool,
}

impl Foe {
    pub fn comes_in(&self, fight: u32) -> bool {
        self.from.is_none_or(|n| fight >= n) && self.to.is_none_or(|n| fight <= n)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OfferCard {
    pub card_id: String,
    /// How often it is offered compared to the others.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub weight: u32,
    /// Offered only after this many wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u32>,
}

/// Something that helps the player in every fight until the run ends.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Upgrade {
    /// Stable, so a run being played keeps it.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
    /// A card whose abilities work all match long, without being played.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub card_id: String,
    /// Extra resources and cards.
    #[serde(skip_serializing_if = "Handicap::is_empty")]
    pub bonus: Handicap,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub weight: u32,
    /// How often one run can have it.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub limit: u32,
    /// Offered only after this many wins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<u32>,
}

impl Default for Upgrade {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            text: String::new(),
            icon_asset_id: None,
            card_id: String::new(),
            bonus: Handicap::default(),
            weight: 1,
            limit: 1,
            from: None,
        }
    }
}

/// What is left of a resource after a fight is what the next one starts
/// with. Winning and resting give back a part of what was lost.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Carry {
    /// Resource id.
    pub resource: String,
    /// Percent of what is missing, after every win.
    pub after_win: u32,
    /// A rest stop after every so many fights (0: none).
    pub rest_every: u32,
    /// Percent of what is missing that a rest stop gives back.
    pub rest: u32,
}

/// A player gets every prize they have won enough fights for.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RunPrize {
    pub wins: u32,
    pub rewards: Vec<Reward>,
}

impl Run {
    /// The fights nobody turns up for.
    pub fn empty_fights(&self) -> Vec<u32> {
        (1..=self.fights)
            .filter(|n| !self.foes.iter().any(|f| f.comes_in(*n)))
            .collect()
    }

    /// Pictures outside its screen.
    pub fn assets(&self) -> Vec<(String, &str)> {
        let what = format!("run \"{}\"", self.name);
        (self.image_asset_id.as_deref())
            .into_iter()
            .chain(self.table_background.image_asset_id.as_deref())
            .chain(
                self.upgrades
                    .iter()
                    .filter_map(|u| u.icon_asset_id.as_deref()),
            )
            .map(|a| (what.clone(), a))
            .collect()
    }

    pub fn setup_ids(&self) -> impl Iterator<Item = (String, SetupKind, &str)> {
        self.foes.iter().flat_map(|f| {
            super::campaigns::named(&f.opponent, f.scenario.as_deref())
                .map(|(kind, id)| (format!("run \"{}\"", self.name), kind, id))
        })
    }

    pub fn decks(&self) -> impl Iterator<Item = &str> {
        (self.starters.iter())
            .chain(self.foes.iter().map(|f| &f.deck))
            .map(String::as_str)
    }

    pub(super) fn rename_decks(&mut self, ids: &HashMap<String, String>) {
        let all = (self.starters.iter_mut()).chain(self.foes.iter_mut().map(|f| &mut f.deck));
        for d in all {
            *d = ids.get(d.as_str()).cloned().unwrap_or_default();
        }
    }

    /// What would keep a player from finishing the run.
    pub fn problems(&self, decks: &HashSet<&str>) -> Vec<String> {
        let what = format!("run \"{}\"", self.name);
        let mut out = vec![];
        if self.starters.is_empty() {
            out.push(format!("{what}: choose a deck to start with"));
        }
        if self.starters.iter().any(|d| !decks.contains(d.as_str())) {
            out.push(format!("{what}: a deck to start with is gone"));
        }
        for (i, f) in self.foes.iter().enumerate() {
            let who = match f.name.trim() {
                "" => format!("opponent {}", i + 1),
                n => format!("\"{n}\""),
            };
            if f.deck.is_empty() {
                out.push(format!("{what}: choose a deck for {who}"));
            } else if !decks.contains(f.deck.as_str()) {
                out.push(format!("{what}: the deck of {who} is gone"));
            }
        }
        let empty = self.empty_fights();
        match empty.as_slice() {
            [] => {}
            [n] => out.push(format!("{what}: fight {n} has no opponent")),
            [first, .., last] => out.push(format!(
                "{what}: {} of the fights {first} to {last} have no opponent",
                empty.len()
            )),
        }
        out
    }
}

/// Structural checks; errors are plain sentences.
pub(super) fn check(r: &GameRules, list: &[Run]) -> Result<(), String> {
    if list.len() > MAX_RUNS {
        return Err(format!("a game can have at most {MAX_RUNS} runs"));
    }
    let id_ok = |id: &str| !id.trim().is_empty() && id.len() <= 64;
    let name_ok = |n: &str| (1..=60).contains(&n.trim().chars().count());
    let mut ids = HashSet::new();
    for run in list {
        if !id_ok(&run.id) || !name_ok(&run.name) {
            return Err("each run needs an id and a name of 1 to 60 characters".into());
        }
        check_backing(
            &run.table_background,
            &format!("run \"{}\"", run.name.trim()),
        )?;
        if !ids.insert(run.id.as_str()) {
            return Err(format!("two runs have the id \"{}\"", run.id));
        }
        let what = format!("run \"{}\"", run.name.trim());
        if run.description.chars().count() > 600 {
            return Err(format!("{what}: a text is at most 600 characters"));
        }
        if !(1..=MAX_FIGHTS).contains(&run.fights) {
            return Err(format!("{what}: a run has 1 to {MAX_FIGHTS} fights"));
        }
        if run.starters.len() > 20 || run.foes.len() > MAX_LISTED || run.cards.len() > MAX_CARDS {
            return Err(format!(
                "{what}: at most 20 decks to start with, {MAX_LISTED} opponents and {MAX_CARDS} cards"
            ));
        }
        if run.card_offers > 6 || run.upgrade_offers > 6 {
            return Err(format!("{what}: at most 6 things of a kind are offered"));
        }
        if run.min_cards > 500 {
            return Err(format!("{what}: the smallest deck is at most 500 cards"));
        }
        let when = |n: Option<u32>| n.is_none_or(|n| n <= MAX_FIGHTS);
        for f in &run.foes {
            if f.name.chars().count() > 60 || !when(f.from) || !when(f.to) {
                return Err(format!("{what}: an opponent has a wrong name or fight"));
            }
            if matches!((f.from, f.to), (Some(a), Some(b)) if a > b) {
                return Err(format!(
                    "{what}: an opponent's first fight comes after its last"
                ));
            }
        }
        let weight = |w: u32| (1..=MAX_WEIGHT).contains(&w);
        let mut cards = HashSet::new();
        for c in &run.cards {
            if !weight(c.weight) || !when(c.from) || !cards.insert(c.card_id.as_str()) {
                return Err(format!(
                    "{what}: a card is offered twice, or its odds are not 1 to {MAX_WEIGHT}"
                ));
            }
        }
        if run.upgrades.len() > MAX_LISTED {
            return Err(format!("{what}: at most {MAX_LISTED} upgrades"));
        }
        let mut upgrades = HashSet::new();
        for u in &run.upgrades {
            if !id_ok(&u.id) || !name_ok(&u.name) || !upgrades.insert(u.id.as_str()) {
                return Err(format!(
                    "{what}: each upgrade needs its own id and a name of 1 to 60 characters"
                ));
            }
            if u.text.chars().count() > 300 {
                return Err(format!(
                    "{what}: an upgrade's text is at most 300 characters"
                ));
            }
            if !weight(u.weight) || !(1..=20).contains(&u.limit) || !when(u.from) {
                return Err(format!(
                    "{what}: upgrade \"{}\": odds are 1 to {MAX_WEIGHT}, and a run can have it 1 to 20 times",
                    u.name
                ));
            }
            let big = |m: &std::collections::BTreeMap<String, i64>| {
                m.values().any(|n| n.abs() > 1_000_000)
            };
            let b = &u.bonus;
            if [&b.start, &b.per_turn, &b.start_pools, &b.per_turn_pools]
                .iter()
                .any(|m| big(m))
                || b.start_cards > 20
                || b.cards_per_turn > 20
            {
                return Err(format!("{what}: upgrade \"{}\" adds too much", u.name));
            }
        }
        if let Some(c) = &run.carry {
            if c.after_win > 100 || c.rest > 100 || c.rest_every > MAX_FIGHTS {
                return Err(format!("{what}: rest gives back 0 to 100 percent"));
            }
        }
        if run.prizes.len() > 50 {
            return Err(format!("{what}: at most 50 prizes"));
        }
        for p in &run.prizes {
            // A prize for no wins could be had by starting and giving up.
            if !(1..=run.fights).contains(&p.wins) {
                return Err(format!(
                    "{what}: a prize is for 1 win up to as many as there are fights"
                ));
            }
            check_rewards(r, &p.rewards, &what)?;
            super::goals::check_outside_campaigns(r, &p.rewards, &what)?;
        }
    }
    Ok(())
}
