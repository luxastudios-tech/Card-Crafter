//! What brings players back to a published game: events that switch their
//! currency, goods, quests and campaigns on and off together, a calendar of
//! login gifts, and reward tracks. Definitions only, part of the game rules
//! (`rules.live`); `crate::live` keeps where each player is. Everything
//! follows the player's own clock and works offline.

use super::campaigns::Banner;
use super::dates::Dates;
use super::goals::{
    check_goal, check_name, check_outside_campaigns, check_rewards, id_ok, Exchange, Goal, Reward,
};
use super::hub::{check_backing, Backing};
use super::model::{GameRules, SetupKind, MAX_PRICE};
use super::unlocks::{self, BonusCode, UnlockPack};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_EVENTS: usize = 60;
pub const MAX_TRACKS: usize = 20;
pub const MAX_TRACK_STEPS: usize = 100;
pub const MAX_LOGIN_DAYS: usize = 62;
const MAX_EVENT_QUESTS: usize = 20;
const MAX_TEXT: usize = 600;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LiveRules {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<LiveEvent>,
    #[serde(skip_serializing_if = "LoginRules::is_default")]
    pub login: LoginRules,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    /// Words that give something when players type them in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<BonusCode>,
    /// Packs of rewards.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unlock_packs: Vec<UnlockPack>,
}

/// A stretch of days with things of its own. What it lists gets its days
/// ([`stamp`]), so everything else only ever looks at those.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LiveEvent {
    /// Stable, so players keep their progress when it is renamed.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub dates: Dates,
    /// Players are told so many days ahead; 0: only when it begins.
    #[serde(skip_serializing_if = "is_zero")]
    pub announce: u32,
    /// Shown on the events page and at the top of `shops`.
    pub banner: Banner,
    /// Shops with the banner, by id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shops: Vec<String>,
    /// Its currencies, by id, and what becomes of what is left at the end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub currencies: Vec<String>,
    #[serde(skip_serializing_if = "Leftover::is_default")]
    pub leftover: Leftover,
    /// Shop items, as `shop id/item id`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// Card packs, decks in the shop, campaigns and reward tracks, by id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decks: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub campaigns: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<String>,
    /// Quests that are on for the whole event, each done once.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub quests: Vec<Goal>,
    /// What the table looks like in ordinary matches while it is on, for
    /// players who picked no table of their own; empty: unchanged.
    #[serde(skip_serializing_if = "Backing::is_default")]
    pub table_background: Backing,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What happens to an event's currency when the event is over.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Leftover {
    /// It is gone.
    #[default]
    Expire,
    /// Players keep it for the next time.
    Keep,
    /// It turns into another currency.
    Convert { into: Exchange },
}

impl Leftover {
    fn is_default(&self) -> bool {
        *self == Leftover::default()
    }
}

/// A calendar of gifts, one for each day the player opens the game.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LoginRules {
    pub enabled: bool,
    /// Empty: "Daily gifts".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<LoginDay>,
    /// Begins anew after the last gift.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    /// Missing a day goes back to the first gift.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub in_a_row: bool,
}

impl LoginRules {
    pub fn is_default(&self) -> bool {
        *self == LoginRules::default()
    }

    pub fn on(&self) -> bool {
        self.enabled && !self.days.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct LoginDay {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rewards: Vec<Reward>,
}

/// A path of prizes that points earned by playing unlock one by one.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Track {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// A season: points count on these days, and the next one starts at 0.
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
    pub per_win: u32,
    pub per_loss: u32,
    /// For every finished match, on top.
    pub per_match: u32,
    /// For every quest done.
    pub per_quest: u32,
    /// Matches count from this turn on.
    pub min_turns: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<TrackStep>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct TrackStep {
    /// Stable, so nobody is given it twice.
    pub id: String,
    /// Points from the start of the track.
    pub points: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rewards: Vec<Reward>,
}

impl LiveRules {
    pub fn is_default(&self) -> bool {
        *self == LiveRules::default()
    }

    pub fn assets(&self) -> Vec<(String, &str)> {
        let mut out = vec![];
        for e in &self.events {
            let what = format!("event \"{}\"", e.name);
            let quests = e.quests.iter().map(|q| &q.icon_asset_id);
            out.extend(
                [&e.banner.image_asset_id, &e.table_background.image_asset_id]
                    .into_iter()
                    .chain(quests)
                    .filter_map(|a| Some((what.clone(), a.as_deref()?))),
            );
        }
        for p in &self.unlock_packs {
            if let Some(a) = &p.look.image_asset_id {
                out.push((format!("Unlock Pack \"{}\"", p.name), a));
            }
        }
        out
    }

    pub fn setup_ids(&self) -> Vec<(String, SetupKind, &str)> {
        (self.events.iter())
            .flat_map(|e| e.quests.iter().map(move |q| (e, q)))
            .flat_map(|(e, q)| {
                let what = format!("event \"{}\", quest \"{}\"", e.name, q.name);
                (q.setup_ids().into_iter()).map(move |(kind, id)| (what.clone(), kind, id))
            })
            .collect()
    }

    /// Point the decks at their installed copies; the others are left out.
    pub fn rename_decks(&mut self, ids: &HashMap<String, String>) {
        for e in &mut self.events {
            e.decks = (e.decks.iter())
                .filter_map(|d| ids.get(d).cloned())
                .collect();
        }
    }
}

/// Give everything an event lists the event's days, and forget what is no
/// longer in the game. Done whenever rules are saved.
pub fn stamp(rules: &mut GameRules) {
    let mut events = std::mem::take(&mut rules.live.events);
    let (p, packs, camp) = (
        &mut rules.progression,
        &mut rules.packs,
        &mut rules.campaigns,
    );
    for e in &mut events {
        let days = &e.dates;
        e.shops.retain(|id| camp.shops.iter().any(|s| &s.id == id));
        e.currencies.retain(|id| {
            let Some(c) = p.currencies.iter_mut().find(|c| &c.id == id) else {
                return false;
            };
            c.dates = days.clone();
            // An event without a last day never has leftovers.
            let ends = !days.until.is_empty();
            c.expires = ends && e.leftover != Leftover::Keep;
            c.converts = match &e.leftover {
                Leftover::Convert { into } if ends => Some(into.clone()),
                _ => None,
            };
            true
        });
        e.items.retain(|id| {
            let item = id.split_once('/').and_then(|(shop, item)| {
                let shop = camp.shops.iter_mut().find(|s| s.id == shop)?;
                shop.items.iter_mut().find(|i| i.id == item)
            });
            item.map(|i| i.dates = days.clone()).is_some()
        });
        e.packs.retain(|id| {
            let pack = packs.packs.iter_mut().find(|x| &x.id == id);
            pack.map(|x| x.dates = days.clone()).is_some()
        });
        e.decks.retain(|id| {
            let deck = packs.shop.decks.iter_mut().find(|x| &x.deck_id == id);
            deck.map(|x| x.dates = days.clone()).is_some()
        });
        e.campaigns.retain(|id| {
            let c = camp.list.iter_mut().find(|x| &x.id == id);
            c.map(|x| x.dates = days.clone()).is_some()
        });
        e.tracks.retain(|id| {
            let t = rules.live.tracks.iter_mut().find(|x| &x.id == id);
            t.map(|x| x.dates = days.clone()).is_some()
        });
    }
    rules.live.events = events;
}

/// Structural checks; errors are plain sentences.
pub fn check(rules: &GameRules) -> Result<(), String> {
    let l = &rules.live;
    let text = |s: &str, what: &str| {
        if s.chars().count() > MAX_TEXT {
            return Err(format!("{what}: a text is at most {MAX_TEXT} characters"));
        }
        Ok(())
    };
    if l.events.len() > MAX_EVENTS {
        return Err(format!("a game can have at most {MAX_EVENTS} events"));
    }
    let mut ids = HashSet::new();
    let mut taken: HashMap<(&str, &str), &str> = HashMap::new();
    for e in &l.events {
        if !id_ok(&e.id) || !ids.insert(e.id.as_str()) {
            return Err("each event needs its own id of 1 to 64 characters".into());
        }
        check_name(&e.name, "each event")?;
        let what = format!("event \"{}\"", e.name.trim());
        text(&e.description, &what)?;
        e.dates.check(&what)?;
        e.banner.check(&what)?;
        check_backing(&e.table_background, &what)?;
        if e.announce > 60 {
            return Err(format!("{what}: it is announced at most 60 days ahead"));
        }
        for (kind, list) in [
            ("currency", &e.currencies),
            ("shop item", &e.items),
            ("card pack", &e.packs),
            ("deck", &e.decks),
            ("campaign", &e.campaigns),
            ("reward track", &e.tracks),
        ] {
            for id in list {
                if let Some(other) = taken.insert((kind, id), &e.name) {
                    return Err(format!(
                        "{what}: a {kind} belongs to it and to \"{other}\"; it can only follow one event's days"
                    ));
                }
            }
        }
        if e.quests.len() > MAX_EVENT_QUESTS {
            return Err(format!("{what}: at most {MAX_EVENT_QUESTS} quests"));
        }
        let mut quests = HashSet::new();
        for q in &e.quests {
            if !id_ok(&q.id) || !quests.insert(q.id.as_str()) {
                return Err(format!("{what}: each quest needs its own id"));
            }
            check_goal(rules, q)?;
        }
    }
    for c in &rules.progression.currencies {
        let Some(x) = &c.converts else { continue };
        let what = format!("\"{}\"", c.currency.name.trim());
        let known = x.to.is_empty()
            || (rules.progression.currencies.iter()).any(|o| o.id == x.to && !o.expires);
        if !known || x.to == c.id {
            return Err(format!(
                "{what}: what is left has to turn into a currency that stays"
            ));
        }
        if !(1..=MAX_PRICE).contains(&x.per) || !(1..=MAX_PRICE).contains(&x.gives) {
            return Err(format!("{what}: an exchange is 1 to {MAX_PRICE}"));
        }
    }
    let g = &l.login;
    if g.name.chars().count() > 60 {
        return Err("the login gifts' name is at most 60 characters".into());
    }
    if g.days.len() > MAX_LOGIN_DAYS {
        return Err(format!("login gifts: at most {MAX_LOGIN_DAYS} days"));
    }
    for (i, d) in g.days.iter().enumerate() {
        let what = format!("login gift {}", i + 1);
        check_rewards(rules, &d.rewards, &what)?;
        check_outside_campaigns(rules, &d.rewards, &what)?;
    }
    if l.tracks.len() > MAX_TRACKS {
        return Err(format!(
            "a game can have at most {MAX_TRACKS} reward tracks"
        ));
    }
    let mut ids = HashSet::new();
    for t in &l.tracks {
        if !id_ok(&t.id) || !ids.insert(t.id.as_str()) {
            return Err("each reward track needs its own id of 1 to 64 characters".into());
        }
        check_name(&t.name, "each reward track")?;
        let what = format!("reward track \"{}\"", t.name.trim());
        text(&t.description, &what)?;
        t.dates.check(&what)?;
        if [t.per_win, t.per_loss, t.per_match, t.per_quest]
            .iter()
            .any(|n| *n > MAX_PRICE)
            || t.min_turns > 1000
        {
            return Err(format!("{what}: points are 0 to {MAX_PRICE}"));
        }
        if t.steps.len() > MAX_TRACK_STEPS {
            return Err(format!("{what}: at most {MAX_TRACK_STEPS} prizes"));
        }
        let mut steps = HashSet::new();
        for s in &t.steps {
            if !id_ok(&s.id) || !steps.insert(s.id.as_str()) {
                return Err(format!("{what}: each prize needs its own id"));
            }
            if !(1..=MAX_PRICE).contains(&s.points) {
                return Err(format!("{what}: a prize needs 1 to {MAX_PRICE} points"));
            }
            check_rewards(rules, &s.rewards, &what)?;
            check_outside_campaigns(rules, &s.rewards, &what)?;
        }
    }
    unlocks::check(rules)
}
