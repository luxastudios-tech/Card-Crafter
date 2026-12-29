//! Bonus codes players type in, and Unlock Packs: packs that give currency,
//! decks, looks or anything else a reward can be. Definitions only, part of
//! `rules.live`; `crate::codes` redeems and opens them.

use super::dates::Dates;
use super::goals::{check_name, check_outside_campaigns, check_rewards, id_ok, Reward};
use super::model::{GameRules, PackLook};
use crate::decks::Deck;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub const MAX_CODES: usize = 500;
pub const MAX_UNLOCK_PACKS: usize = 100;
/// Most different things an Unlock Pack can draw from.
pub const MAX_CHANCES: usize = 100;
pub const MAX_DRAWS: u32 = 10;
const MIN_CODE: usize = 3;
const MAX_CODE: usize = 40;
const MAX_TEXT: usize = 300;

/// A word that gives something, once for each player.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct BonusCode {
    /// Stable, so nobody uses it twice after the word changes.
    pub id: String,
    /// What players type. Capitals, spaces and dashes make no difference.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// In a published game, in place of `code`: its fingerprint, so the words
    /// cannot be read in the game's file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub digest: String,
    /// Shown to the player who used it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
    /// Switched off for now.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rewards: Vec<Reward>,
}

/// A pack of rewards: what is always in it, and what may be.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UnlockPack {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub look: PackLook,
    /// In every one of these packs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rewards: Vec<Reward>,
    /// How many of `chances` come on top, each at most once a pack.
    #[serde(skip_serializing_if = "is_zero")]
    pub draws: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chances: Vec<Chance>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Chance {
    /// How likely it is, next to the others.
    pub weight: u32,
    pub reward: Reward,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A code without what makes no difference.
pub fn plain_code(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_'))
        .flat_map(char::to_uppercase)
        .collect()
}

impl BonusCode {
    fn fingerprint(&self, plain: &str) -> String {
        hex::encode(Sha256::digest(format!("{}:{plain}", self.id).as_bytes()))
    }

    pub fn fits(&self, typed: &str) -> bool {
        let plain = plain_code(typed);
        if self.digest.is_empty() {
            !plain.is_empty() && plain_code(&self.code) == plain
        } else {
            self.digest == self.fingerprint(&plain)
        }
    }

    /// Keep only the fingerprint, for the published game.
    pub fn seal(&mut self) {
        if !self.code.is_empty() {
            self.digest = self.fingerprint(&plain_code(&self.code));
            self.code.clear();
        }
    }
}

/// Every reward in the rules, by reference; `$iter` is `iter` or `iter_mut`.
macro_rules! all_rewards {
    ($r:expr, $iter:ident, $($m:tt)?) => {{
        let r = $r;
        let mut out = vec![];
        for c in r.campaigns.list.$iter() {
            for s in c.stops.$iter() {
                out.extend(s.rewards.$iter().map(|x| &$($m)? x.reward));
            }
        }
        for i in r.campaigns.shops.$iter().flat_map(|s| s.items.$iter()) {
            out.push(&$($m)? i.sells);
            out.extend(i.with.$iter());
        }
        for p in r.campaigns.runs.$iter().flat_map(|x| x.prizes.$iter()) {
            out.extend(p.rewards.$iter());
        }
        let p = &$($m)? r.progression;
        for g in (p.achievements.$iter())
            .chain(p.quests.daily.$iter())
            .chain(p.quests.weekly.$iter())
            .chain(r.live.events.$iter().flat_map(|e| e.quests.$iter()))
        {
            out.extend(g.rewards.$iter());
        }
        for z in p.tournaments.$iter().flat_map(|t| t.prizes.$iter()) {
            out.extend(z.rewards.$iter());
        }
        out.extend(r.live.login.days.$iter().flat_map(|d| d.rewards.$iter()));
        for s in r.live.tracks.$iter().flat_map(|t| t.steps.$iter()) {
            out.extend(s.rewards.$iter());
        }
        out.extend(r.live.codes.$iter().flat_map(|c| c.rewards.$iter()));
        for p in r.live.unlock_packs.$iter() {
            out.extend(p.rewards.$iter());
            out.extend(p.chances.$iter().map(|c| &$($m)? c.reward));
        }
        out
    }};
}

impl GameRules {
    /// Everything the game gives or sells as a reward.
    pub fn rewards(&self) -> Vec<&Reward> {
        all_rewards!(self, iter,)
    }

    pub fn rewards_mut(&mut self) -> Vec<&mut Reward> {
        all_rewards!(self, iter_mut, mut)
    }

    /// Decks that are given as rewards, by id. Players do not have them until
    /// they are.
    pub fn given_decks(&self) -> HashSet<&str> {
        (self.rewards().into_iter())
            .filter_map(|r| match r {
                Reward::Deck { deck_id, .. } => Some(deck_id.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Write down what the given decks are called and look like, since a
    /// player who does not have them yet cannot look them up.
    pub(crate) fn name_given_decks(&mut self, all: &[Deck]) {
        for r in self.rewards_mut() {
            if let Reward::Deck {
                deck_id,
                name,
                cover_card_id,
            } = r
            {
                let Some(d) = all.iter().find(|d| &d.id == deck_id) else {
                    continue;
                };
                name.clone_from(&d.name);
                *cover_card_id = (d.leader_id.clone())
                    .or_else(|| d.cards.first().map(|e| e.card_id.clone()))
                    .unwrap_or_default();
            }
        }
    }

    /// Point given decks at their installed copies.
    pub(crate) fn rename_given_decks(&mut self, ids: &HashMap<String, String>) {
        for r in self.rewards_mut() {
            if let Reward::Deck { deck_id, .. } = r {
                if let Some(id) = ids.get(deck_id) {
                    deck_id.clone_from(id);
                }
            }
        }
    }
}

pub(super) fn check(rules: &GameRules) -> Result<(), String> {
    let l = &rules.live;
    if l.codes.len() > MAX_CODES {
        return Err(format!("a game can have at most {MAX_CODES} bonus codes"));
    }
    let mut ids = HashSet::new();
    let mut words = HashSet::new();
    for c in &l.codes {
        if !id_ok(&c.id) || !ids.insert(c.id.as_str()) {
            return Err("each bonus code needs its own id of 1 to 64 characters".into());
        }
        let what = format!("bonus code \"{}\"", c.code.trim());
        if c.digest.is_empty() {
            let plain = plain_code(&c.code);
            if !(MIN_CODE..=MAX_CODE).contains(&plain.chars().count())
                || !plain.chars().all(char::is_alphanumeric)
            {
                return Err(format!(
                    "{what}: a code is {MIN_CODE} to {MAX_CODE} letters and digits, with dashes if you like"
                ));
            }
            if !words.insert(plain) {
                return Err(format!(
                    "{what}: two codes are the same; capitals, spaces and dashes make no difference"
                ));
            }
        }
        if c.message.chars().count() > MAX_TEXT {
            return Err(format!(
                "{what}: the message is at most {MAX_TEXT} characters"
            ));
        }
        c.dates.check(&what)?;
        check_rewards(rules, &c.rewards, &what)?;
        check_outside_campaigns(rules, &c.rewards, &what)?;
    }
    if l.unlock_packs.len() > MAX_UNLOCK_PACKS {
        return Err(format!(
            "a game can have at most {MAX_UNLOCK_PACKS} Unlock Packs"
        ));
    }
    let mut ids = HashSet::new();
    for p in &l.unlock_packs {
        if !id_ok(&p.id) || !ids.insert(p.id.as_str()) {
            return Err("each Unlock Pack needs its own id of 1 to 64 characters".into());
        }
        check_name(&p.name, "each Unlock Pack")?;
        let what = format!("Unlock Pack \"{}\"", p.name.trim());
        if p.description.chars().count() > MAX_TEXT {
            return Err(format!(
                "{what}: the description is at most {MAX_TEXT} characters"
            ));
        }
        super::validate::pack_look(&p.look, &what)?;
        if p.chances.len() > MAX_CHANCES {
            return Err(format!("{what}: at most {MAX_CHANCES} things to draw from"));
        }
        if p.draws > MAX_DRAWS {
            return Err(format!("{what}: at most {MAX_DRAWS} things are drawn"));
        }
        if p.chances.iter().any(|c| !(1..=1000).contains(&c.weight)) {
            return Err(format!("{what}: a chance is 1 to 1000"));
        }
        check_rewards(rules, &p.rewards, &what)?;
        check_outside_campaigns(rules, &p.rewards, &what)?;
        for r in p.chances.iter().map(|c| std::slice::from_ref(&c.reward)) {
            check_rewards(rules, r, &what)?;
            check_outside_campaigns(rules, r, &what)?;
        }
        let inside = p.rewards.iter().chain(p.chances.iter().map(|c| &c.reward));
        if inside
            .into_iter()
            .any(|r| matches!(r, Reward::UnlockPack { .. }))
        {
            return Err(format!(
                "{what}: an Unlock Pack cannot hold another Unlock Pack"
            ));
        }
    }
    Ok(())
}
