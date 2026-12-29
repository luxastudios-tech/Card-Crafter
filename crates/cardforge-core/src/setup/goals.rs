//! What a published game gives its players to reach for: more currencies,
//! looks to unlock, achievements, daily and weekly quests. Definitions only,
//! part of the game rules (`rules.progression`); `crate::progress` keeps
//! what each player has. Everything is off until a game uses it.

use super::dates::Dates;
use super::model::{Currency, GameRules, SetupKind, MAX_PRICE};
use super::tournaments::{self, TournamentRules};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const MAX_CURRENCIES: usize = 20;
pub const MAX_LOOKS: usize = 300;
pub const MAX_GOALS: usize = 300;
/// Most rewards one goal, prize or stop gives.
pub const MAX_REWARDS: usize = 10;
/// Most quests a day or a week can bring.
pub const MAX_ACTIVE_QUESTS: u32 = 10;
const MAX_NAME: usize = 60;
const MAX_TEXT: usize = 300;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ProgressionRules {
    /// Currencies besides the shop's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub currencies: Vec<GameCurrency>,
    /// Avatars and their outlines, deck boxes, sleeves, card backs, playmats and table designs
    /// players have, earn or buy.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<Look>,
    /// Deck id -> how that premade deck looks.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub deck_styles: BTreeMap<String, DeckStyle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub achievements: Vec<Goal>,
    #[serde(skip_serializing_if = "QuestRules::is_default")]
    pub quests: QuestRules,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tournaments: Vec<TournamentRules>,
}

/// A currency of its own, next to the shop's.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct GameCurrency {
    /// Stable, so players keep what they have when it is renamed.
    pub id: String,
    pub currency: Currency,
    /// An event's currency: the days on which matches pay it.
    #[serde(skip_serializing_if = "Dates::is_default")]
    pub dates: Dates,
    /// What is left is gone after the last day, and rewards of it give
    /// nothing outside the event.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub expires: bool,
    /// What is left after the last day turns into another currency. Only for
    /// one that `expires`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub converts: Option<Exchange>,
}

/// Every `per` of a currency give `gives` of the currency `to`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Exchange {
    /// As in [`Price`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    pub per: u32,
    pub gives: u32,
}

/// An amount of a currency: `currency` is a [`GameCurrency`] id, or empty
/// for the shop's currency.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Price {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub currency: String,
    pub amount: u32,
}

/// Something a player is given.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Reward {
    /// `currency` as in [`Price`].
    Currency {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        currency: String,
        amount: u32,
    },
    /// Pack points (games that earn them).
    Points {
        amount: u32,
    },
    /// Packs to open at no cost.
    Packs {
        pack_id: String,
        count: u32,
    },
    Card {
        card_id: String,
        count: u32,
    },
    /// A title for the player's profile.
    Title {
        title: String,
    },
    Look {
        look_id: String,
    },
    /// A premade deck with everything in it. `name` and `cover_card_id` are
    /// written whenever rules are saved.
    Deck {
        deck_id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        cover_card_id: String,
    },
    /// Unlock Packs to open (`rules.live.unlockPacks`).
    UnlockPack {
        pack_id: String,
        count: u32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LookKind {
    #[default]
    Avatar,
    /// Drawn around the player's avatar.
    Outline,
    DeckBox,
    Sleeve,
    CardBack,
    /// Drawn under the player's half of the table.
    Playmat,
    /// One of the front end's table designs.
    Table,
}

/// How an outline without a picture of its own is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutlineShape {
    #[default]
    Metal,
    Solid,
    Double,
    Beads,
    Rope,
    Rays,
    Flames,
    Laurel,
    Gems,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutlineMotion {
    #[default]
    None,
    Spin,
    Pulse,
}

pub const OUTLINE_WIDTH: std::ops::RangeInclusive<u32> = 2..=16;
pub const OUTLINE_SCALE: std::ops::RangeInclusive<u32> = 100..=200;

/// The line around an avatar. Sizes are percent of the avatar's width.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Outline {
    pub shape: OutlineShape,
    /// Second color (`#rrggbb`).
    pub color2: String,
    pub width: u32,
    /// With a picture: how large it is drawn over the avatar.
    pub scale: u32,
    pub glow: bool,
    pub motion: OutlineMotion,
}

impl Default for Outline {
    fn default() -> Self {
        Self {
            shape: OutlineShape::Metal,
            color2: "#ffe9b0".into(),
            width: 8,
            scale: 130,
            glow: false,
            motion: OutlineMotion::None,
        }
    }
}

/// Something that changes only how the game looks to its owner.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Look {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub kind: LookKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    /// Main color (`#rrggbb`): the box, the outline, or the sleeve's edge.
    pub color: String,
    /// `Outline`: how it is drawn. Missing: the standard one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    /// `Table`: the table design it unlocks (a table look's id).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub table_look_id: String,
    /// Every player has it from the start.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub free: bool,
    /// Players can buy it. Missing: only rewards give it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<Price>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            kind: LookKind::Avatar,
            asset_id: None,
            color: "#3b6fd4".into(),
            outline: None,
            table_look_id: String::new(),
            free: false,
            price: None,
        }
    }
}

/// How a deck looks at the table, by look id. Empty: the game's own look.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct DeckStyle {
    #[serde(rename = "box", skip_serializing_if = "String::is_empty")]
    pub deck_box: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sleeve: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub back: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mat: String,
}

impl DeckStyle {
    pub fn is_empty(&self) -> bool {
        *self == DeckStyle::default()
    }

    /// Each choice with the kind of look it must be.
    pub fn slots(&self) -> [(LookKind, &str); 4] {
        [
            (LookKind::DeckBox, &self.deck_box),
            (LookKind::Sleeve, &self.sleeve),
            (LookKind::CardBack, &self.back),
            (LookKind::Playmat, &self.mat),
        ]
    }

    /// Clear every choice `keep` turns down.
    pub fn retain(&mut self, keep: impl Fn(LookKind, &str) -> bool) {
        for (kind, slot) in [
            (LookKind::DeckBox, &mut self.deck_box),
            (LookKind::Sleeve, &mut self.sleeve),
            (LookKind::CardBack, &mut self.back),
            (LookKind::Playmat, &mut self.mat),
        ] {
            if !slot.is_empty() && !keep(kind, slot) {
                slot.clear();
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GoalKind {
    /// Win matches.
    #[default]
    Win,
    /// Finish matches, won or not.
    Play,
    /// Win matches in a row.
    Streak,
    /// Play cards that fit `cards`.
    PlayCards,
    /// Damage other players.
    Damage,
    OpenPacks,
    /// Have different cards that fit `cards` from packs, rewards or crafting.
    Collect,
    /// Make cards by crafting.
    Craft,
}

impl GoalKind {
    /// Counted from finished matches.
    pub fn from_matches(self) -> bool {
        !matches!(self, Self::OpenPacks | Self::Collect | Self::Craft)
    }
}

/// Which cards count: each list that is not empty must have a match.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CardPick {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub element_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_type_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rarity_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub set_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_ids: Vec<String>,
}

impl CardPick {
    pub fn is_empty(&self) -> bool {
        *self == CardPick::default()
    }
}

/// Something to reach, once (an achievement) or while it is on the board (a
/// quest).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Goal {
    /// Stable, so players keep their progress when it is renamed.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_asset_id: Option<String>,
    pub kind: GoalKind,
    /// How many: wins, cards, damage. 0 (`Collect` only): every card that fits.
    pub count: u32,
    /// `PlayCards` and `Collect`: the cards that count.
    #[serde(skip_serializing_if = "CardPick::is_empty")]
    pub cards: CardPick,
    /// Only matches where every card of the player's deck fits.
    #[serde(skip_serializing_if = "CardPick::is_empty")]
    pub deck: CardPick,
    /// Only matches against this computer opponent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opponent_id: Option<String>,
    /// Only matches against the computer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub computer_only: bool,
    /// Only matches that ended by this turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_turns: Option<u32>,
    /// `PlayCards` and `Damage`: all in one match.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub one_match: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rewards: Vec<Reward>,
    /// Players see it only once they reach it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
}

impl Default for Goal {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            icon_asset_id: None,
            kind: GoalKind::Win,
            count: 1,
            cards: CardPick::default(),
            deck: CardPick::default(),
            opponent_id: None,
            computer_only: false,
            max_turns: None,
            one_match: false,
            rewards: vec![],
            secret: false,
        }
    }
}

impl Goal {
    /// The setup items it names.
    pub fn setup_ids(&self) -> Vec<(SetupKind, &str)> {
        let mut out: Vec<(SetupKind, &str)> = vec![];
        for p in [&self.cards, &self.deck] {
            for (kind, ids) in [
                (SetupKind::Element, &p.element_ids),
                (SetupKind::CardType, &p.card_type_ids),
                (SetupKind::Rarity, &p.rarity_ids),
                (SetupKind::CardSet, &p.set_ids),
            ] {
                out.extend(ids.iter().map(|i| (kind, i.as_str())));
            }
        }
        out.extend(
            self.opponent_id
                .iter()
                .map(|o| (SetupKind::AiOpponent, o.as_str())),
        );
        out
    }
}

/// Goals that come and go: some of each list are on the board at a time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct QuestRules {
    pub enabled: bool,
    /// Quests a new day brings, and a new week (from Monday).
    pub per_day: u32,
    pub per_week: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub daily: Vec<Goal>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weekly: Vec<Goal>,
}

impl Default for QuestRules {
    fn default() -> Self {
        Self {
            enabled: false,
            per_day: 3,
            per_week: 2,
            daily: vec![],
            weekly: vec![],
        }
    }
}

impl QuestRules {
    pub fn is_default(&self) -> bool {
        *self == QuestRules::default()
    }
}

impl ProgressionRules {
    pub fn is_default(&self) -> bool {
        *self == ProgressionRules::default()
    }

    pub fn look(&self, id: &str) -> Option<&Look> {
        self.looks.iter().find(|l| l.id == id)
    }

    pub fn goals(&self) -> impl Iterator<Item = &Goal> {
        self.achievements
            .iter()
            .chain(&self.quests.daily)
            .chain(&self.quests.weekly)
    }

    /// Every asset used, with what it is used for.
    pub fn assets(&self) -> Vec<(String, &str)> {
        let looks = self
            .looks
            .iter()
            .filter_map(|l| Some((format!("look \"{}\"", l.name), l.asset_id.as_deref()?)));
        let goals = self
            .goals()
            .filter_map(|g| Some((format!("goal \"{}\"", g.name), g.icon_asset_id.as_deref()?)));
        let tournaments = self.tournaments.iter().flat_map(|t| {
            [&t.image_asset_id, &t.table_background.image_asset_id]
                .into_iter()
                .filter_map(|a| Some((format!("tournament \"{}\"", t.name), a.as_deref()?)))
        });
        let currencies = self.currencies.iter().filter_map(|c| {
            Some((
                format!("currency \"{}\"", c.currency.name),
                c.currency.icon_asset_id.as_deref()?,
            ))
        });
        (looks.chain(goals))
            .chain(tournaments)
            .chain(currencies)
            .collect()
    }
}

pub(super) fn id_ok(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= 64
}

pub(super) fn color_ok(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

pub(super) fn check_name(name: &str, what: &str) -> Result<(), String> {
    let n = name.trim().chars().count();
    if n == 0 || n > MAX_NAME {
        return Err(format!("{what} needs a name of 1 to {MAX_NAME} characters"));
    }
    Ok(())
}

/// Whether a currency id names one of the game's currencies ("" is the
/// shop's).
fn check_currency(rules: &GameRules, id: &str, what: &str) -> Result<(), String> {
    if id.is_empty() || rules.progression.currencies.iter().any(|c| c.id == id) {
        Ok(())
    } else {
        Err(format!(
            "{what}: it uses a currency that is not in the game"
        ))
    }
}

pub fn check_price(rules: &GameRules, p: &Price, what: &str) -> Result<(), String> {
    if p.amount > MAX_PRICE {
        return Err(format!("{what}: a price is 0 to {MAX_PRICE}"));
    }
    check_currency(rules, &p.currency, what)
}

pub fn check_rewards(rules: &GameRules, list: &[Reward], what: &str) -> Result<(), String> {
    if list.len() > MAX_REWARDS {
        return Err(format!("{what}: at most {MAX_REWARDS} rewards"));
    }
    for r in list {
        match r {
            Reward::Currency { currency, amount } => {
                check_currency(rules, currency, what)?;
                if !(1..=MAX_PRICE).contains(amount) {
                    return Err(format!("{what}: a reward is 1 to {MAX_PRICE}"));
                }
            }
            Reward::Points { amount } => {
                if !(1..=MAX_PRICE).contains(amount) {
                    return Err(format!("{what}: a reward is 1 to {MAX_PRICE}"));
                }
            }
            Reward::Packs { pack_id, count } => {
                if !rules.packs.packs.iter().any(|p| &p.id == pack_id) {
                    return Err(format!("{what}: choose which pack it gives"));
                }
                if !(1..=100).contains(count) {
                    return Err(format!("{what}: a reward is 1 to 100 packs"));
                }
            }
            Reward::Card { card_id, count } => {
                if card_id.is_empty() {
                    return Err(format!("{what}: choose which card it gives"));
                }
                if !(1..=99).contains(count) {
                    return Err(format!("{what}: a reward is 1 to 99 copies of a card"));
                }
            }
            Reward::Title { title } => check_name(title, &format!("{what}: a title"))?,
            Reward::Look { look_id } => {
                if rules.progression.look(look_id).is_none() {
                    return Err(format!("{what}: choose which look it gives"));
                }
            }
            Reward::Deck { deck_id, .. } => {
                if deck_id.is_empty() {
                    return Err(format!("{what}: choose which deck it gives"));
                }
            }
            Reward::UnlockPack { pack_id, count } => {
                if !rules.live.unlock_packs.iter().any(|p| &p.id == pack_id) {
                    return Err(format!("{what}: choose which Unlock Pack it gives"));
                }
                if !(1..=100).contains(count) {
                    return Err(format!("{what}: a reward is 1 to 100 packs"));
                }
            }
        }
    }
    Ok(())
}

/// Things a campaign alone may give cannot be had anywhere else.
pub fn check_outside_campaigns(
    rules: &GameRules,
    list: &[Reward],
    what: &str,
) -> Result<(), String> {
    for r in list {
        let Reward::Packs { pack_id, .. } = r else {
            continue;
        };
        if let Some(p) = (rules.packs.packs.iter()).find(|p| &p.id == pack_id && p.campaign_only) {
            return Err(format!(
                "{what}: the pack \"{}\" is only for campaigns",
                p.name
            ));
        }
    }
    Ok(())
}

pub(super) fn check_goal(rules: &GameRules, g: &Goal) -> Result<(), String> {
    check_name(&g.name, "each achievement and quest")?;
    let what = format!("\"{}\"", g.name.trim());
    if g.description.chars().count() > MAX_TEXT {
        return Err(format!(
            "{what}: the description is at most {MAX_TEXT} characters"
        ));
    }
    if g.count > MAX_PRICE || (g.count == 0 && g.kind != GoalKind::Collect) {
        return Err(format!("{what}: the number to reach is 1 to {MAX_PRICE}"));
    }
    if g.max_turns.is_some_and(|n| n == 0 || n > 1000) {
        return Err(format!("{what}: the last turn is 1 to 1000"));
    }
    check_rewards(rules, &g.rewards, &what)?;
    check_outside_campaigns(rules, &g.rewards, &what)
}

/// Structural checks; errors are plain sentences.
pub fn check(rules: &GameRules) -> Result<(), String> {
    let p = &rules.progression;
    if p.currencies.len() > MAX_CURRENCIES {
        return Err(format!(
            "a game can have at most {MAX_CURRENCIES} more currencies"
        ));
    }
    let mut ids = HashSet::new();
    for c in &p.currencies {
        if !id_ok(&c.id) || !ids.insert(c.id.as_str()) {
            return Err("each currency needs its own id of 1 to 64 characters".into());
        }
        check_name(&c.currency.name, "each currency")?;
        let m = &c.currency;
        if m.icon.chars().count() > 4 {
            return Err(format!("\"{}\": a symbol is at most 4 characters", m.name));
        }
        if [m.starting, m.per_win, m.per_loss, m.per_match]
            .iter()
            .any(|n| *n > MAX_PRICE)
            || m.min_turns > 1000
        {
            return Err(format!("\"{}\": amounts are 0 to {MAX_PRICE}", m.name));
        }
        c.dates.check(&format!("\"{}\"", m.name))?;
        if c.expires && c.dates.until.is_empty() {
            return Err(format!(
                "\"{}\": a currency that runs out needs a last day",
                m.name
            ));
        }
    }
    if p.looks.len() > MAX_LOOKS {
        return Err(format!("a game can have at most {MAX_LOOKS} looks"));
    }
    let mut ids = HashSet::new();
    for l in &p.looks {
        if !id_ok(&l.id) || !ids.insert(l.id.as_str()) {
            return Err("each look needs its own id of 1 to 64 characters".into());
        }
        check_name(&l.name, "each look")?;
        let what = format!("look \"{}\"", l.name.trim());
        if l.description.chars().count() > MAX_TEXT {
            return Err(format!(
                "{what}: the description is at most {MAX_TEXT} characters"
            ));
        }
        if !color_ok(&l.color) {
            return Err(format!("{what}: the color must look like #3b6fd4"));
        }
        if let Some(o) = &l.outline {
            if !color_ok(&o.color2) {
                return Err(format!("{what}: the second color must look like #3b6fd4"));
            }
            if !OUTLINE_WIDTH.contains(&o.width) || !OUTLINE_SCALE.contains(&o.scale) {
                return Err(format!(
                    "{what}: an outline is {} to {} wide, and its picture {} to {} percent",
                    OUTLINE_WIDTH.start(),
                    OUTLINE_WIDTH.end(),
                    OUTLINE_SCALE.start(),
                    OUTLINE_SCALE.end()
                ));
            }
        }
        if let Some(price) = &l.price {
            check_price(rules, price, &what)?;
        }
    }
    for s in p.deck_styles.values() {
        for (kind, id) in s.slots() {
            if !id.is_empty() && !p.look(id).is_some_and(|l| l.kind == kind) {
                return Err("a deck's look is no longer in the game; choose another".into());
            }
        }
    }
    if p.achievements.len() > MAX_GOALS
        || p.quests.daily.len() > MAX_GOALS
        || p.quests.weekly.len() > MAX_GOALS
    {
        return Err(format!("at most {MAX_GOALS} goals of each kind"));
    }
    if p.quests.per_day > MAX_ACTIVE_QUESTS || p.quests.per_week > MAX_ACTIVE_QUESTS {
        return Err(format!(
            "a day or week brings at most {MAX_ACTIVE_QUESTS} quests"
        ));
    }
    let mut ids = HashSet::new();
    for g in p.goals() {
        if !id_ok(&g.id) || !ids.insert(g.id.as_str()) {
            return Err("each achievement and quest needs its own id".into());
        }
        check_goal(rules, g)?;
    }
    tournaments::check(rules, &p.tournaments)
}
