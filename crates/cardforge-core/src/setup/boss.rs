//! Boss battles: what makes a computer opponent a boss that one to three
//! players fight together. The boss's phases begin when one of its numbers
//! falls far enough; `crate::engine::boss` runs them.

use super::ability::Ability;
use super::opponents::{PlayStyle, MAX_LINE_CHARS};
use super::teams::TeamTurns;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const MAX_BOSS_PHASES: usize = 10;
/// Most kinds of cards a phase brings into play, and copies of each.
const MAX_SUMMONS: usize = 10;
const MAX_COPIES: u32 = 20;
const MAX_AMOUNT: i64 = 1_000_000;

/// The boss part of a computer opponent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct BossData {
    /// The resource that says how much of the boss is left ("Health").
    pub resource: String,
    /// What the boss starts with of it. None: what every player has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    /// Added for each player it fights beyond the first.
    #[serde(skip_serializing_if = "PerPlayer::is_empty")]
    pub per_player: PerPlayer,
    /// How several players who fight it take turns. None: as the game's
    /// teams do, else together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turns: Option<TeamTurns>,
    /// Abilities it has all match long. "You" is the boss.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<Ability>,
    /// In the order they begin.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<BossPhase>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PerPlayer {
    /// More of the boss's resource.
    #[serde(skip_serializing_if = "is_zero_i")]
    pub amount: i64,
    /// More cards in its opening hand.
    #[serde(skip_serializing_if = "is_zero")]
    pub start_cards: u32,
    /// More cards drawn at the start of each of its turns.
    #[serde(skip_serializing_if = "is_zero")]
    pub cards_per_turn: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_i(n: &i64) -> bool {
    *n == 0
}

impl PerPlayer {
    pub fn is_empty(&self) -> bool {
        self == &PerPlayer::default()
    }
}

/// A part of the fight. It begins once and lasts until the next one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BossPhase {
    /// Stable key; never changes, so renaming keeps saved matches working.
    pub id: String,
    pub name: String,
    pub at: PhaseAt,
    /// Said when it begins.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line: String,
    /// Play style from here on; a setting left out stays as it was.
    #[serde(default, skip_serializing_if = "is_default_style")]
    pub style: PlayStyle,
    /// Cards drawn when it begins.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub draw: u32,
    /// Cards made for the boss, straight into play.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summon: Vec<Summon>,
    /// Abilities the boss gains and keeps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<Ability>,
}

fn is_default_style(s: &PlayStyle) -> bool {
    *s == PlayStyle::default()
}

/// When a phase begins.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum PhaseAt {
    /// At this much of what it started with, or less.
    Percent { percent: u32 },
    /// At this amount or less.
    Amount { amount: i64 },
}

impl PhaseAt {
    pub fn threshold(self, full: i64) -> i64 {
        match self {
            PhaseAt::Percent { percent } => full.saturating_mul(i64::from(percent)).div_euclid(100),
            PhaseAt::Amount { amount } => amount,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Summon {
    pub card_id: String,
    #[serde(default = "one")]
    pub count: u32,
    /// None: the first zone the card can be played to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
}

fn one() -> u32 {
    1
}

impl BossData {
    /// Every list of abilities, with where it is in words.
    pub fn ability_lists(&self) -> impl Iterator<Item = (String, &Vec<Ability>)> {
        std::iter::once(("boss abilities".to_string(), &self.abilities)).chain(
            self.phases
                .iter()
                .map(|p| (format!("boss phase \"{}\"", p.name), &p.abilities)),
        )
    }

    /// The opponent's play style once `phases` phases have begun.
    pub fn style_after(&self, base: &PlayStyle, phases: usize) -> PlayStyle {
        let mut s = base.clone();
        for p in self.phases.iter().take(phases) {
            let n = &p.style;
            for (have, new) in [
                (&mut s.aggression, n.aggression),
                (&mut s.caution, n.caution),
                (&mut s.card_hoarding, n.card_hoarding),
                (&mut s.life_value, n.life_value),
                (&mut s.board_value, n.board_value),
                (&mut s.pressure, n.pressure),
                (&mut s.risk, n.risk),
                (&mut s.focus, n.focus),
            ] {
                *have = new.or(*have);
            }
        }
        s
    }
}

/// Check the parts that do not depend on the project. Play styles are
/// checked with the opponent's own.
pub fn validate(b: &BossData) -> Result<(), String> {
    if b.resource.is_empty() {
        return Err("a boss needs a resource that says how much of it is left".into());
    }
    if b.amount.is_some_and(|n| !(1..=MAX_AMOUNT).contains(&n)) {
        return Err(format!("a boss starts with 1 to {MAX_AMOUNT}"));
    }
    let more = &b.per_player;
    if !(0..=MAX_AMOUNT).contains(&more.amount) || more.start_cards > 20 || more.cards_per_turn > 5
    {
        return Err(
            "each extra player can give a boss at most 20 starting cards and 5 cards a turn".into(),
        );
    }
    if b.phases.len() > MAX_BOSS_PHASES {
        return Err(format!("a boss can have at most {MAX_BOSS_PHASES} phases"));
    }
    let mut ids = HashSet::new();
    for p in &b.phases {
        let what = format!("boss phase \"{}\"", p.name);
        if !crate::setup::validate::is_slug(&p.id) || !ids.insert(&p.id) {
            return Err(format!("{what} needs a key of its own"));
        }
        let n = p.name.trim().chars().count();
        if n == 0 || n > 40 {
            return Err("a boss phase needs a name of 1 to 40 characters".into());
        }
        match p.at {
            PhaseAt::Percent { percent } if !(1..=99).contains(&percent) => {
                return Err(format!("{what} begins at 1 to 99 percent"));
            }
            PhaseAt::Amount { amount } if amount.abs() > MAX_AMOUNT => {
                return Err(format!("{what} begins at a number that is too large"));
            }
            _ => {}
        }
        if p.line.chars().count() > MAX_LINE_CHARS {
            return Err(format!(
                "{what}: a line can be at most {MAX_LINE_CHARS} characters"
            ));
        }
        if p.draw > 20 {
            return Err(format!("{what} can draw at most 20 cards"));
        }
        if p.summon.len() > MAX_SUMMONS
            || p.summon
                .iter()
                .any(|s| !(1..=MAX_COPIES).contains(&s.count))
        {
            return Err(format!(
                "{what} can bring at most {MAX_SUMMONS} kinds of cards, 1 to {MAX_COPIES} copies each"
            ));
        }
        if p.summon.iter().any(|s| s.card_id.is_empty()) {
            return Err(format!("{what}: pick the card it brings into play"));
        }
    }
    // Phases begin in this order, so each needs to come later than the one
    // before. A percentage and an amount can only be compared in a match.
    for w in b.phases.windows(2) {
        let later = match (w[0].at, w[1].at) {
            (PhaseAt::Percent { percent: a }, PhaseAt::Percent { percent: b }) => b < a,
            (PhaseAt::Amount { amount: a }, PhaseAt::Amount { amount: b }) => b < a,
            _ => true,
        };
        if !later {
            return Err(format!(
                "boss phase \"{}\" must begin lower than \"{}\"",
                w[1].name, w[0].name
            ));
        }
    }
    for (place, list) in b.ability_lists() {
        crate::effects::validate_abilities(list, crate::effects::AbilityHome::Boss)
            .map_err(|e| format!("{place}: {e}"))?;
    }
    Ok(())
}

/// How a match stands for a boss.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossState {
    /// What it started with of its resource; also the most it can have.
    pub full: i64,
    /// Phases that have begun.
    pub phase: usize,
}

/// The bosses of a match, by seat.
pub type Bosses = BTreeMap<usize, BossState>;
