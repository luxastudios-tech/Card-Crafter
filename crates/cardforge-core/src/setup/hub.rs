//! The ready-drawn front end ("Realms"): a set of screens that draw
//! themselves from the game's own cards, packs, shops, events, campaigns and
//! opponents, and the pop-ups that take turns on its Home screen. Stored as
//! `rules.frontEnd.hub` and `rules.frontEnd.popups`; presentation only.
//!
//! Nothing here knows any game: every picture, name and price comes from the
//! rules. Pictures Homebrew brings itself are named by `scene`; a name a
//! later version does not know falls back to the usual one.

use super::dates::Dates;
use super::frontend::Action;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Pop-ups that take turns on Home.
pub const MAX_POPUPS: usize = 5;
/// The style that goes with the game's most used element. The screens work it
/// out (`ui/src/hub/styles.ts`), so it follows the game as it grows.
pub const AUTO_STYLE: &str = "auto";
/// Cards one pop-up shows.
pub const MAX_POPUP_CARDS: usize = 5;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Hub {
    /// These screens are the front end; the designed ones are kept but only
    /// open from buttons that name them.
    pub enabled: bool,
    /// The colors, letters and emblem of the screens, by name. Missing: the
    /// first look of these screens; a name a later version does not know
    /// falls back like a scene.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub style: String,
    /// What lies behind each screen; missing: the usual picture.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub backgrounds: BTreeMap<HubTab, Backing>,
    /// Tabs players do not see. Tabs with nothing in them hide by themselves.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<HubTab>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HubTab {
    Home,
    Play,
    Shop,
    Decks,
    Packs,
    Events,
    Profile,
}

/// A picture behind something: the creator's own, or one Homebrew brings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Backing {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scene: String,
    /// Used instead of the scene.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_asset_id: Option<String>,
}

impl Backing {
    pub fn is_default(&self) -> bool {
        *self == Backing::default()
    }

    /// The first of these that says anything.
    pub fn first(list: &[&Backing]) -> Backing {
        (list.iter().find(|b| !b.is_default()))
            .map(|b| (*b).clone())
            .unwrap_or_default()
    }
}

/// The banners that take turns on Home, in this order.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Popups {
    /// How long each one stays; 0: the usual 7 seconds.
    #[serde(skip_serializing_if = "is_zero")]
    pub seconds: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<Popup>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Popup {
    pub id: String,
    /// Kept, but players do not see it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// What it is about: the editor's starting point, nothing more.
    pub kind: PopupKind,
    /// The small line above the title.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The button's words; empty: no button.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub button: String,
    /// What the button opens in the game.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub go: Option<Action>,
    /// A web page the button opens instead. Players see the address first.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// Shown only on these days.
    #[serde(skip_serializing_if = "no_dates")]
    pub dates: Dates,
    #[serde(skip_serializing_if = "Backing::is_default")]
    pub background: Backing,
    pub shows: PopupShows,
    /// Five places; an empty id leaves one free.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<String>,
    /// The card pack in the middle of the cards, by id.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pack: String,
    /// The character beside the words (`shows: picture`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture_asset_id: Option<String>,
}

fn no_dates(d: &Dates) -> bool {
    *d == Dates::default()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PopupKind {
    Set,
    Video,
    Campaign,
    Event,
    #[default]
    Custom,
}

/// What stands beside the words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PopupShows {
    /// Up to five cards and a pack.
    #[default]
    Cards,
    Picture,
    Nothing,
}

impl Hub {
    pub fn is_default(&self) -> bool {
        *self == Hub::default()
    }

    /// Nobody has chosen anything about these screens yet.
    pub fn is_first_look(&self) -> bool {
        self.style.is_empty() && self.backgrounds.is_empty()
    }

    pub(super) fn assets(&self) -> impl Iterator<Item = (String, &str)> {
        self.backgrounds.values().filter_map(|b| {
            Some((
                "front end background".to_string(),
                b.image_asset_id.as_deref()?,
            ))
        })
    }

    pub(super) fn check(&self) -> Result<(), String> {
        for b in self.backgrounds.values() {
            check_backing(b, "a front end background")?;
        }
        check_scene(&self.style, "the front end's style")?;
        if self.hidden.contains(&HubTab::Home) {
            return Err("the Home screen cannot be hidden: the game opens on it".into());
        }
        Ok(())
    }
}

impl Popups {
    pub fn is_default(&self) -> bool {
        *self == Popups::default()
    }

    /// The web page one pop-up opens, checked again: the only addresses the
    /// Player ever opens are the ones its game was published with.
    pub fn link_of(&self, id: &str) -> Result<&str, String> {
        let p = (self.list.iter().find(|p| p.id == id && !p.off))
            .filter(|p| !p.link.is_empty())
            .ok_or("this pop-up has no web page")?;
        check_link(&p.link).map(|()| p.link.as_str())
    }

    pub(super) fn assets(&self) -> impl Iterator<Item = (String, &str)> {
        self.list.iter().flat_map(|p| {
            [&p.background.image_asset_id, &p.picture_asset_id]
                .into_iter()
                .filter_map(|a| Some((format!("pop-up \"{}\"", p.title), a.as_deref()?)))
        })
    }

    pub(super) fn cards(&self) -> impl Iterator<Item = (String, &str)> {
        self.list.iter().flat_map(|p| {
            (p.cards.iter())
                .filter(|c| !c.is_empty())
                .map(|c| (format!("pop-up \"{}\"", p.title), c.as_str()))
        })
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if self.seconds != 0 && !(3..=60).contains(&self.seconds) {
            return Err("a pop-up stays for 3 to 60 seconds".into());
        }
        if self.list.len() > MAX_POPUPS {
            return Err(format!("a game can have at most {MAX_POPUPS} pop-ups"));
        }
        let mut ids = HashSet::new();
        for p in &self.list {
            if !super::goals::id_ok(&p.id) || !ids.insert(p.id.as_str()) {
                return Err("each pop-up needs its own id of 1 to 64 characters".into());
            }
            let title = p.title.trim();
            if title.is_empty() {
                return Err("every pop-up needs a heading".into());
            }
            let what = format!("pop-up \"{title}\"");
            for (s, max, part) in [
                (&p.title, 40, "the heading"),
                (&p.label, 24, "the small line"),
                (&p.text, 160, "the text"),
                (&p.button, 24, "the button"),
            ] {
                if s.chars().count() > max {
                    return Err(format!("{what}: {part} can be at most {max} characters"));
                }
                if s.chars().any(|c| c.is_control() && c != '\n') {
                    return Err(format!("{what}: {part} cannot contain control characters"));
                }
            }
            if !p.link.is_empty() {
                check_link(&p.link).map_err(|e| format!("{what}: {e}"))?;
            }
            p.dates.check(&what)?;
            check_backing(&p.background, &what)?;
            if p.cards.len() > MAX_POPUP_CARDS {
                return Err(format!(
                    "{what}: it can show at most {MAX_POPUP_CARDS} cards"
                ));
            }
            if p.cards.iter().any(|c| c.len() > 100) || p.pack.len() > 100 {
                return Err(format!("{what}: names a card or pack that is not valid"));
            }
        }
        Ok(())
    }
}

/// Web pages only, over https, and nothing an address could hide in: players
/// decide from what they read.
pub fn check_link(link: &str) -> Result<(), String> {
    let rest = link
        .strip_prefix("https://")
        .ok_or("a web link starts with https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let plain = |c: char| c.is_ascii_graphic() && !matches!(c, '"' | '<' | '>' | '\\' | '`' | '\'');
    if link.len() > 500 || !link.chars().all(plain) {
        return Err("the web link is not a plain address of up to 500 characters".into());
    }
    let named = host
        .split('.')
        .all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    if !named || !host.contains('.') {
        return Err("the web link needs a site, such as https://www.example.com/video".into());
    }
    Ok(())
}

pub(super) fn check_backing(b: &Backing, what: &str) -> Result<(), String> {
    check_scene(&b.scene, what)
}

pub(super) fn check_scene(scene: &str, what: &str) -> Result<(), String> {
    let ok = scene.len() <= 40 && scene.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!("{what}: the picture's name is not valid"))
    }
}
