//! Campaigns: a map of connected stops a player travels through in a
//! published game. A stop is a battle, a conversation, a reward, a shop or a
//! choice, and each has a screen of its own made with the front end's blocks
//! ([`Screen`]). Definitions only (`rules.campaigns`); `crate::campaign`
//! runs them.

use super::dates::Dates;
use super::frontend::{BlockKind, CampaignPart, FrontEnd, Screen};
use super::goals::{check_outside_campaigns, check_price, check_rewards, Price, Reward};
use super::hub::{check_backing, Backing};
use super::model::{GameRules, LimitedDeckRules, SetupKind};
use super::runs::Run;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

pub const MAX_CAMPAIGNS: usize = 20;
pub const MAX_STOPS: usize = 200;
pub const MAX_SHOPS: usize = 60;
const MAX_LINES: usize = 200;
const MAX_OPTIONS: usize = 6;
const MAX_FEATURED: usize = 10;
const MAX_ITEMS: usize = 300;
const MAX_TABS: usize = 12;
const MAX_STARTERS: usize = 400;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CampaignRules {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<Campaign>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shops: Vec<Shop>,
    /// Cards found only in campaigns: never in packs, never crafted, and
    /// locked in the collection until a campaign gives one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only_cards: Vec<String>,
    /// Decks only campaign battles use, so a player does not find them among
    /// the premade decks. Filled in when a published game is installed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub battle_decks: Vec<String>,
    /// Lines of fights with a deck that grows on the way.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Campaign {
    /// Stable, so progress survives a rename.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Shown in the list of campaigns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// What lies under the stops: background, scenery, texts.
    pub map: Screen,
    #[serde(skip_serializing_if = "PathLook::is_default")]
    pub paths: PathLook,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<Stop>,
    /// Players use a deck that exists only in this campaign, built from the
    /// cards they unlock in it. Missing: their own decks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_deck: Option<CampaignDeck>,
    /// Open only on these days; how far a player got is kept.
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
    /// What the table looks like in its matches; empty: the game's own table.
    #[serde(skip_serializing_if = "Backing::is_default")]
    pub table_background: Backing,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CampaignDeck {
    /// A premade deck the player starts with, by id.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub starter_deck: String,
    /// More cards unlocked from the start.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<CardCount>,
    /// Deck size, cards free to add, and whether copy limits stay.
    #[serde(skip_serializing_if = "LimitedDeckRules::is_default")]
    pub rules: LimitedDeckRules,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardCount {
    pub card_id: String,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PathStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    Hidden,
}

/// The lines between stops.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PathLook {
    pub style: PathStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Percent of the map's height; `None`: the usual width.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
}

impl PathLook {
    pub fn is_default(&self) -> bool {
        *self == PathLook::default()
    }
}

/// A stop another one waits for.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct After {
    pub stop: String,
    /// Of a choice: only when this option was taken.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Stop {
    pub id: String,
    pub name: String,
    /// The middle of the stop, percent of the map.
    pub x: f64,
    pub y: f64,
    /// Percent of the map's height.
    pub size: f64,
    /// Instead of the kind's own symbol.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Open once one of these is done. Empty: open from the start.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<After>,
    /// All of `after` must be done, not just one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub needs_all: bool,
    /// Not on the map until it opens.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    pub does: StopKind,
    /// Given the first time the stop is done.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rewards: Vec<StopReward>,
    /// What the player sees there; a battle shows it before the match.
    /// Missing: a plain screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
}

impl Default for Stop {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            x: 50.0,
            y: 50.0,
            size: 9.0,
            icon_asset_id: None,
            color: None,
            after: vec![],
            needs_all: false,
            secret: false,
            does: StopKind::default(),
            rewards: vec![],
            screen: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StopKind {
    Battle {
        #[serde(flatten)]
        battle: Battle,
    },
    Conversation {
        #[serde(default)]
        lines: Vec<Line>,
    },
    /// Gives the stop's rewards; `pick`: the player chooses so many of them.
    Reward {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick: Option<u32>,
    },
    /// One of `rules.campaigns.shops`.
    Shop { shop: String },
    Choice {
        #[serde(default)]
        options: Vec<ChoiceOption>,
    },
}

impl Default for StopKind {
    fn default() -> Self {
        StopKind::Battle {
            battle: Battle::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Battle {
    /// A creator-made computer opponent, by id; empty: a plain one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub opponent: String,
    /// A plain opponent plays at the easy level.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub easy: bool,
    /// The opponent's deck, by id.
    pub deck: String,
    /// A saved scenario whose board the battle starts from, by id. The decks
    /// stay the ones chosen here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<String>,
    /// The deck the player has to use here, by id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_deck: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<GoesFirst>,
    /// What trying again costs after a loss. Missing: nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<Price>,
    /// Paid for every win here, the first one included.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub every_win: Vec<Price>,
    /// What the table looks like in this battle; empty: the campaign's.
    #[serde(skip_serializing_if = "Backing::is_default")]
    pub table_background: Backing,
}

/// The setup items a fight names: its computer opponent and its scenario.
pub(super) fn named<'a>(
    opponent: &'a str,
    scenario: Option<&'a str>,
) -> impl Iterator<Item = (SetupKind, &'a str)> {
    let opponent = (!opponent.is_empty()).then_some((SetupKind::AiOpponent, opponent));
    (opponent.into_iter()).chain(scenario.map(|id| (SetupKind::Scenario, id)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GoesFirst {
    Player,
    Opponent,
}

/// One thing said in a conversation.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Line {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub speaker: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portrait_asset_id: Option<String>,
    /// The speaker stands on the right.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub right: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ChoiceOption {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StopReward {
    pub reward: Reward,
    /// A card that stays in the campaign (one with its own deck) instead of
    /// also joining the collection.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stays: bool,
}

/// A shop for single things, next to the pack shop. With `campaign` it is a
/// campaign shop, open only at that campaign's shop stops.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Shop {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ShopItem>,
    /// Pages of the shop, in order. Empty: one page with every item.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<ShopTab>,
    /// Things next to each other, 2 to 8. Missing: as many as fit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
    /// Large pictures at the top, one after the other (the game's own shops).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub featured: Vec<Feature>,
    /// A few of the items at a lower price, others each day (the game's own
    /// shops).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily: Option<DailyDeals>,
}

/// A banner at the top of a shop.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Feature {
    pub id: String,
    pub banner: Banner,
    /// Shown only on these days, counting down to the last one.
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
    /// One of the shop's items, to buy right there.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub item: String,
    /// Or the tab a click opens.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tab: String,
}

/// Words on a picture or a color.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Banner {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// `#rrggbb`; empty: the theme's highlight.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
}

impl Banner {
    pub(super) fn check(&self, what: &str) -> Result<(), String> {
        if self.title.chars().count() > 80 || self.text.chars().count() > 300 {
            return Err(format!(
                "{what}: a banner's title is at most 80 characters and its text 300"
            ));
        }
        if !self.color.is_empty() && !super::goals::color_ok(&self.color) {
            return Err(format!("{what}: the color must look like #3b6fd4"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DailyDeals {
    /// Shown above them; empty: "Today's deals".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// How many a day.
    pub slots: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<DailyPick>,
}

impl Default for DailyDeals {
    fn default() -> Self {
        Self {
            title: String::new(),
            slots: 3,
            picks: vec![],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DailyPick {
    /// One of the shop's items. One that is gone is passed over.
    pub item: String,
    /// Percent off its price.
    pub off: u32,
    /// Sold only as a deal, never on the shop's own pages.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only: bool,
}

/// When a buy limit starts again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitEvery {
    #[default]
    Never,
    Day,
    /// From Monday.
    Week,
}

impl LimitEvery {
    fn is_never(&self) -> bool {
        *self == Self::Never
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ShopTab {
    pub id: String,
    pub label: String,
    pub shows: TabShows,
}

/// What lies on a shop's tab.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TabShows {
    /// The shop's items that name this tab.
    #[default]
    Items,
    /// The game's card packs, to buy and open; empty: all of them.
    Packs {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        packs: Vec<String>,
    },
    /// The decks for sale (`rules.packs.shop.decks`); empty: all of them.
    Decks {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        decks: Vec<String>,
    },
    /// The player's own cards.
    Collection,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShopItem {
    pub id: String,
    pub sells: Reward,
    pub price: Price,
    /// How often one player can buy it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// As [`StopReward::stays`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stays: bool,
    /// The tab it lies on. One that is gone: the first tab with items.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tab: String,
    /// A few words on its corner, such as "New".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub badge: String,
    /// On sale only on these days.
    #[serde(default, skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
    /// A bundle: more of what the price buys, besides `sells`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<Reward>,
    /// Premade decks that come with it, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decks: Vec<String>,
    /// Its own name and picture; empty: those of what it sells.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
    /// `limit` counts anew each day or week.
    #[serde(default, skip_serializing_if = "LimitEvery::is_never")]
    pub limit_every: LimitEvery,
    /// Sold for real money instead of `price` (see [`crate::purchases`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid: Option<Paid>,
}

/// A price in real money, to show. What is really paid is up to the place
/// that sells the codes.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Paid {
    /// In the currency's smallest unit: 499 is $4.99, or 499 yen.
    pub amount: u32,
    /// Its three letters, such as `USD`.
    pub currency: String,
    /// The web page where just this is sold; empty: the store's page.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page: String,
}

impl Paid {
    fn check(&self, what: &str) -> Result<(), String> {
        if self.currency.len() != 3 || !self.currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(format!(
                "{what}: a currency for real money has three letters, such as USD"
            ));
        }
        if !(1..=100_000_000).contains(&self.amount) {
            return Err(format!("{what}: a price in real money can't be zero"));
        }
        crate::purchases::check_page(&self.page).map_err(|e| format!("{what}: {e}"))?;
        Ok(())
    }
}

impl ShopItem {
    /// Everything the price buys, except decks.
    pub fn goods(&self) -> impl Iterator<Item = &Reward> {
        std::iter::once(&self.sells).chain(&self.with)
    }

    /// The look it sells, when it sells nothing else.
    pub fn only_look(&self) -> Option<&str> {
        match &self.sells {
            Reward::Look { look_id } if self.with.is_empty() && self.decks.is_empty() => {
                Some(look_id)
            }
            _ => None,
        }
    }
}

impl CampaignRules {
    pub fn is_default(&self) -> bool {
        *self == CampaignRules::default()
    }

    pub fn shop(&self, id: &str) -> Option<&Shop> {
        self.shops.iter().find(|s| s.id == id)
    }

    /// Every screen, with what it is.
    pub fn screens(&self) -> Vec<(String, &Screen)> {
        let mut out = vec![];
        for c in &self.list {
            out.push((format!("campaign \"{}\", its map", c.name), &c.map));
            for s in &c.stops {
                if let Some(x) = &s.screen {
                    out.push((format!("campaign \"{}\", stop \"{}\"", c.name, s.name), x));
                }
            }
        }
        for s in &self.shops {
            if let Some(x) = &s.screen {
                out.push((format!("shop \"{}\"", s.name), x));
            }
        }
        for r in &self.runs {
            if let Some(x) = &r.screen {
                out.push((format!("run \"{}\"", r.name), x));
            }
        }
        out
    }

    pub fn assets(&self) -> Vec<(String, &str)> {
        let mut out = vec![];
        for (what, s) in self.screens() {
            out.extend(
                s.assets()
                    .into_iter()
                    .map(|(w, a)| (format!("{what}: {w}"), a)),
            );
        }
        for c in &self.list {
            if let Some(a) = &c.image_asset_id {
                out.push((format!("campaign \"{}\"", c.name), a));
            }
            if let Some(a) = &c.table_background.image_asset_id {
                out.push((format!("campaign \"{}\", table background", c.name), a));
            }
            for s in &c.stops {
                let what = format!("campaign \"{}\", stop \"{}\"", c.name, s.name);
                if let Some(a) = &s.icon_asset_id {
                    out.push((what.clone(), a));
                }
                if let StopKind::Battle { battle } = &s.does {
                    if let Some(a) = &battle.table_background.image_asset_id {
                        out.push((format!("{what}, table background"), a));
                    }
                }
                if let StopKind::Conversation { lines } = &s.does {
                    out.extend(
                        (lines.iter())
                            .filter_map(|l| Some((what.clone(), l.portrait_asset_id.as_deref()?))),
                    );
                }
            }
        }
        for s in &self.shops {
            let what = format!("shop \"{}\"", s.name);
            let pictures = (s.featured.iter().map(|f| &f.banner.image_asset_id))
                .chain(s.items.iter().map(|i| &i.image_asset_id));
            out.extend(pictures.filter_map(|a| Some((what.clone(), a.as_deref()?))));
        }
        for r in &self.runs {
            out.extend(r.assets());
        }
        out
    }

    pub fn battles(&self) -> impl Iterator<Item = (&Campaign, &Stop, &Battle)> {
        self.list.iter().flat_map(|c| {
            c.stops.iter().filter_map(move |s| match &s.does {
                StopKind::Battle { battle } => Some((c, s, battle)),
                _ => None,
            })
        })
    }

    /// Setup items named, with where.
    pub fn setup_ids(&self) -> Vec<(String, SetupKind, &str)> {
        self.battles()
            .flat_map(|(c, s, b)| {
                let what = format!("campaign \"{}\", stop \"{}\"", c.name, s.name);
                named(&b.opponent, b.scenario.as_deref())
                    .map(move |(kind, id)| (what.clone(), kind, id))
            })
            .chain(self.runs.iter().flat_map(Run::setup_ids))
            .collect()
    }

    /// Every saved deck a campaign or a run uses.
    pub fn decks(&self) -> BTreeSet<&str> {
        let battles = self
            .battles()
            .flat_map(|(_, _, b)| std::iter::once(b.deck.as_str()).chain(b.player_deck.as_deref()));
        let starters = (self.list.iter())
            .filter_map(|c| c.own_deck.as_ref())
            .map(|d| d.starter_deck.as_str());
        (battles.chain(starters))
            .chain(self.runs.iter().flat_map(Run::decks))
            .chain(self.bundled_decks())
            .filter(|d| !d.is_empty())
            .collect()
    }

    /// Decks that come with something a shop sells.
    pub fn bundled_decks(&self) -> impl Iterator<Item = &str> {
        (self.shops.iter())
            .flat_map(|s| &s.items)
            .flat_map(|i| &i.decks)
            .map(String::as_str)
    }

    /// Point every deck at its installed copy.
    pub fn rename_decks(&mut self, ids: &HashMap<String, String>) {
        let fix = |d: &mut String| *d = ids.get(d.as_str()).cloned().unwrap_or_default();
        for r in &mut self.runs {
            r.rename_decks(ids);
        }
        for t in self.shops.iter_mut().flat_map(|s| &mut s.tabs) {
            if let TabShows::Decks { decks } = &mut t.shows {
                // One that was not published stays unknown: an empty list
                // would show every deck.
                for d in decks {
                    if let Some(new) = ids.get(d.as_str()) {
                        d.clone_from(new);
                    }
                }
            }
        }
        for i in self.shops.iter_mut().flat_map(|s| &mut s.items) {
            i.decks = (i.decks.iter())
                .filter_map(|d| ids.get(d).cloned())
                .collect();
        }
        for c in &mut self.list {
            if let Some(o) = &mut c.own_deck {
                fix(&mut o.starter_deck);
            }
            for s in &mut c.stops {
                if let StopKind::Battle { battle } = &mut s.does {
                    fix(&mut battle.deck);
                    if let Some(d) = &mut battle.player_deck {
                        fix(d);
                    }
                }
            }
        }
    }

    /// What would keep a player from finishing a campaign: shown while
    /// editing, and stops a game from being published. `decks`: ids of the
    /// project's decks.
    pub fn problems(&self, decks: &HashSet<&str>) -> Vec<String> {
        let mut out = vec![];
        for c in &self.list {
            let of = |s: &Stop| format!("campaign \"{}\", stop \"{}\"", c.name, s.name);
            if c.stops.is_empty() {
                out.push(format!("campaign \"{}\" has no stops", c.name));
            } else if c.stops.iter().all(|s| !s.after.is_empty()) {
                out.push(format!(
                    "campaign \"{}\": no stop is open from the start",
                    c.name
                ));
            }
            if let Some(d) = c.own_deck.as_ref().filter(|d| !d.starter_deck.is_empty()) {
                if !decks.contains(d.starter_deck.as_str()) {
                    out.push(format!(
                        "campaign \"{}\": the deck players start with is gone",
                        c.name
                    ));
                }
            }
            for s in &c.stops {
                match &s.does {
                    StopKind::Battle { battle: b } => {
                        if b.deck.is_empty() {
                            out.push(format!("{}: choose the opponent's deck", of(s)));
                        } else if !decks.contains(b.deck.as_str()) {
                            out.push(format!("{}: the opponent's deck is gone", of(s)));
                        }
                        if b.player_deck.as_deref().is_some_and(|d| !decks.contains(d)) {
                            out.push(format!("{}: the player's deck is gone", of(s)));
                        }
                    }
                    StopKind::Conversation { lines } if lines.is_empty() => {
                        out.push(format!("{}: nobody says anything", of(s)));
                    }
                    StopKind::Reward { .. } if s.rewards.is_empty() => {
                        out.push(format!("{}: it gives nothing", of(s)));
                    }
                    StopKind::Shop { shop } if self.shop(shop).is_none() => {
                        out.push(format!("{}: choose its shop", of(s)));
                    }
                    StopKind::Choice { options } if options.is_empty() => {
                        out.push(format!("{}: there is nothing to choose", of(s)));
                    }
                    _ => {}
                }
            }
            for s in unreachable(c) {
                out.push(format!("{}: no path leads there", of(s)));
            }
        }
        for s in &self.shops {
            let other = (s.tabs.iter()).any(|t| t.shows != TabShows::Items);
            if s.items.is_empty() && !other {
                out.push(format!("shop \"{}\" sells nothing", s.name));
            }
        }
        out.extend(self.runs.iter().flat_map(|r| r.problems(decks)));
        out
    }
}

/// Stops nobody can get to, because what they wait for waits for them.
fn unreachable(c: &Campaign) -> Vec<&Stop> {
    let mut open: HashSet<&str> = HashSet::new();
    loop {
        let before = open.len();
        for s in &c.stops {
            let met = |a: &After| open.contains(a.stop.as_str());
            if s.after.is_empty()
                || (s.needs_all && s.after.iter().all(met))
                || (!s.needs_all && s.after.iter().any(met))
            {
                open.insert(&s.id);
            }
        }
        if open.len() == before {
            break;
        }
    }
    let stuck = |s: &&Stop| !open.contains(s.id.as_str());
    c.stops.iter().filter(stuck).collect()
}

/// Structural checks; errors are plain sentences. `screens` checks screens
/// as the front end's.
pub fn check(
    r: &GameRules,
    screens: &dyn Fn(&FrontEnd) -> Result<(), String>,
    color: &dyn Fn(&str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let rules = &r.campaigns;
    if rules.list.len() > MAX_CAMPAIGNS {
        return Err(format!("a game can have at most {MAX_CAMPAIGNS} campaigns"));
    }
    if rules.shops.len() > MAX_SHOPS {
        return Err(format!("a game can have at most {MAX_SHOPS} shops"));
    }
    let named = |id: &str, name: &str, what: &str| -> Result<(), String> {
        if id.trim().is_empty() || id.len() > 64 {
            return Err(format!(
                "{what} \"{name}\" needs an id of 1 to 64 characters"
            ));
        }
        if !(1..=60).contains(&name.trim().chars().count()) {
            return Err(format!("each {what} needs a name of 1 to 60 characters"));
        }
        Ok(())
    };
    let words = |s: &str, max: usize, what: &str| -> Result<(), String> {
        if s.chars().count() > max {
            return Err(format!("{what}: a text is at most {max} characters"));
        }
        Ok(())
    };
    let given = |list: &[StopReward], own: bool, what: &str| -> Result<(), String> {
        let rewards: Vec<Reward> = list.iter().map(|r| r.reward.clone()).collect();
        check_rewards(r, &rewards, what)?;
        for g in list {
            stays(g.stays, &g.reward, own, what)?;
        }
        Ok(())
    };
    let mut ids = HashSet::new();
    for c in &rules.list {
        named(&c.id, &c.name, "campaign")?;
        if !ids.insert(c.id.as_str()) {
            return Err(format!("two campaigns have the id \"{}\"", c.id));
        }
        let what = format!("campaign \"{}\"", c.name.trim());
        words(&c.description, 600, &what)?;
        check_backing(&c.table_background, &what)?;
        c.dates.check(&what)?;
        if let Some(x) = &c.paths.color {
            color(x, &format!("{what}: path color"))?;
        }
        if c.paths.width.is_some_and(|w| !(0.1..=10.0).contains(&w)) {
            return Err(format!("{what}: paths are 0.1 to 10 wide"));
        }
        if let Some(d) = &c.own_deck {
            if d.cards.len() > MAX_STARTERS || d.cards.iter().any(|x| !(1..=99).contains(&x.count))
            {
                return Err(format!(
                    "{what}: at most {MAX_STARTERS} cards to start with, 1 to 99 copies each"
                ));
            }
            if matches!((d.rules.min_cards, d.rules.max_cards), (Some(a), Some(b)) if a > b) {
                return Err(format!(
                    "{what}: the smallest deck is larger than the largest"
                ));
            }
        }
        if c.stops.len() > MAX_STOPS {
            return Err(format!("{what}: at most {MAX_STOPS} stops"));
        }
        let mut stops: HashMap<&str, &Stop> = HashMap::new();
        for s in &c.stops {
            named(&s.id, &s.name, "stop")?;
            if stops.insert(s.id.as_str(), s).is_some() {
                return Err(format!("{what}: two stops have the id \"{}\"", s.id));
            }
        }
        for s in &c.stops {
            let what = format!("{what}, stop \"{}\"", s.name.trim());
            let on_map = |v: f64| (0.0..=100.0).contains(&v);
            if !on_map(s.x) || !on_map(s.y) || !(2.0..=40.0).contains(&s.size) {
                return Err(format!("{what}: it is outside the map or has no size"));
            }
            if let Some(x) = &s.color {
                color(x, &what)?;
            }
            for a in &s.after {
                let Some(before) = stops.get(a.stop.as_str()).filter(|x| x.id != s.id) else {
                    return Err(format!("{what}: it waits for a stop that is gone"));
                };
                if let Some(o) = &a.option {
                    let known = matches!(&before.does, StopKind::Choice { options } if options.iter().any(|x| &x.id == o));
                    if !known {
                        return Err(format!("{what}: it waits for a choice that is gone"));
                    }
                }
            }
            given(&s.rewards, c.own_deck.is_some(), &what)?;
            match &s.does {
                StopKind::Battle { battle: b } => {
                    check_backing(&b.table_background, &what)?;
                    if let Some(p) = &b.retry {
                        check_price(r, p, &what)?;
                    }
                    if b.every_win.len() > 10 {
                        return Err(format!("{what}: a win pays at most 10 currencies"));
                    }
                    for p in &b.every_win {
                        check_price(r, p, &what)?;
                    }
                }
                StopKind::Conversation { lines } => {
                    if lines.len() > MAX_LINES {
                        return Err(format!("{what}: at most {MAX_LINES} lines"));
                    }
                    for l in lines {
                        words(&l.speaker, 60, &what)?;
                        words(&l.text, 1000, &what)?;
                    }
                }
                StopKind::Reward { pick } => {
                    if pick.is_some_and(|n| n == 0 || n as usize > s.rewards.len().max(1)) {
                        return Err(format!("{what}: players pick from 1 to all of its rewards"));
                    }
                }
                StopKind::Shop { shop } => {
                    if let Some(x) = rules.shop(shop) {
                        if x.campaign.as_deref() != Some(c.id.as_str()) {
                            return Err(format!(
                                "{what}: the shop \"{}\" does not belong to this campaign",
                                x.name
                            ));
                        }
                    }
                }
                StopKind::Choice { options } => {
                    if options.len() > MAX_OPTIONS {
                        return Err(format!("{what}: at most {MAX_OPTIONS} options"));
                    }
                    let mut seen = HashSet::new();
                    for o in options {
                        named(&o.id, &o.label, "option")?;
                        words(&o.text, 300, &what)?;
                        if !seen.insert(o.id.as_str()) {
                            return Err(format!("{what}: two options have the same id"));
                        }
                    }
                }
            }
        }
    }
    let mut shops = HashSet::new();
    for s in &rules.shops {
        named(&s.id, &s.name, "shop")?;
        if !shops.insert(s.id.as_str()) {
            return Err(format!("two shops have the id \"{}\"", s.id));
        }
        let what = format!("shop \"{}\"", s.name.trim());
        let own = match &s.campaign {
            None => false,
            Some(id) => (rules.list.iter())
                .find(|c| &c.id == id)
                .ok_or_else(|| format!("{what}: its campaign is gone"))?
                .own_deck
                .is_some(),
        };
        if s.items.len() > MAX_ITEMS {
            return Err(format!("{what}: it sells at most {MAX_ITEMS} things"));
        }
        if s.columns.is_some_and(|n| !(2..=8).contains(&n)) {
            return Err(format!("{what}: it shows 2 to 8 things next to each other"));
        }
        if s.tabs.len() > MAX_TABS {
            return Err(format!("{what}: at most {MAX_TABS} tabs"));
        }
        let mut tabs = HashSet::new();
        for t in &s.tabs {
            named(&t.id, &t.label, "shop tab")?;
            if !tabs.insert(t.id.as_str()) {
                return Err(format!("{what}: two tabs have the id \"{}\"", t.id));
            }
            if s.campaign.is_some() && t.shows != TabShows::Items {
                return Err(format!(
                    "{what}: the tab \"{}\" is only for the game's own shops",
                    t.label.trim()
                ));
            }
        }
        if s.campaign.is_some() && (s.daily.is_some() || !s.featured.is_empty()) {
            return Err(format!(
                "{what}: banners and daily deals are only for the game's own shops"
            ));
        }
        if s.featured.len() > MAX_FEATURED {
            return Err(format!("{what}: at most {MAX_FEATURED} banners"));
        }
        let mut banners = HashSet::new();
        for f in &s.featured {
            if f.id.is_empty() || f.id.len() > 64 || !banners.insert(f.id.as_str()) {
                return Err(format!("{what}: every banner needs its own id"));
            }
            f.banner.check(&what)?;
            f.dates.check(&format!("{what}, a banner"))?;
        }
        if let Some(d) = &s.daily {
            words(&d.title, 60, &what)?;
            if !(1..=8).contains(&d.slots) {
                return Err(format!("{what}: a day has 1 to 8 deals"));
            }
            let mut seen = HashSet::new();
            for p in &d.picks {
                if p.off > 100 {
                    return Err(format!("{what}: a deal takes 0 to 100 percent off"));
                }
                if !seen.insert(p.item.as_str()) {
                    return Err(format!("{what}: the same thing is a deal twice"));
                }
            }
        }
        let mut items = HashSet::new();
        for i in &s.items {
            if i.id.is_empty() || i.id.len() > 64 || !items.insert(i.id.as_str()) {
                return Err(format!("{what}: everything it sells needs its own id"));
            }
            let goods: Vec<Reward> = i.goods().cloned().collect();
            check_rewards(r, &goods, &what)?;
            words(&i.name, 60, &what)?;
            if i.decks.len() > 5 {
                return Err(format!("{what}: a bundle has at most 5 decks"));
            }
            match &i.paid {
                Some(_) if s.campaign.is_some() => {
                    return Err(format!(
                        "{what}: only the game's own shops sell for real money"
                    ))
                }
                Some(p) => p.check(&what)?,
                None => check_price(r, &i.price, &what)?,
            }
            stays(i.stays, &i.sells, own, &what)?;
            if s.campaign.is_none() {
                check_outside_campaigns(r, &goods, &what)?;
            }
            words(&i.badge, 20, &what)?;
            i.dates.check(&what)?;
            if i.limit.is_some_and(|n| !(1..=9999).contains(&n)) {
                return Err(format!("{what}: a limit is 1 to 9999"));
            }
        }
    }
    super::runs::check(r, &rules.runs)?;
    for (what, s) in rules.screens() {
        // Buttons may open the front end's own screens.
        let mut all = r.front_end.screens.clone();
        all.retain(|x| x.id != s.id);
        for x in &mut all {
            x.blocks.clear();
        }
        all.truncate(super::frontend::MAX_SCREENS - 1);
        all.push(s.clone());
        screens(&FrontEnd {
            screens: all,
            ..FrontEnd::default()
        })
        .map_err(|e| format!("{what}: {e}"))?;
    }
    Ok(())
}

fn stays(stays: bool, r: &Reward, own_deck: bool, what: &str) -> Result<(), String> {
    if stays && !(own_deck && matches!(r, Reward::Card { .. })) {
        return Err(format!(
            "{what}: only a card can stay in the campaign, and the campaign needs a deck of its own"
        ));
    }
    Ok(())
}

/// Parts of a stop only campaign screens can show.
pub fn has_campaign_parts(s: &Screen) -> bool {
    (s.blocks.iter()).any(|b| matches!(b.kind, BlockKind::Campaign { .. }))
}

/// The part a stop cannot do without on a screen of its own.
pub fn needed_part(k: &StopKind) -> CampaignPart {
    match k {
        StopKind::Battle { .. } | StopKind::Reward { .. } => CampaignPart::Continue,
        StopKind::Conversation { .. } => CampaignPart::Conversation,
        StopKind::Shop { .. } => CampaignPart::Continue,
        StopKind::Choice { .. } => CampaignPart::Choices,
    }
}
