//! Match-wide states: something about the whole match that stays as it is
//! until it changes, such as the weather, day and night or a rising threat
//! level. A state is one of a list of values or a number, and can have
//! abilities that work for everyone. The engine side is `engine::states`.

use super::ability::{Ability, SourceWho, Trigger};
use super::validate::is_slug;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_STATES: usize = 20;
const MAX_VALUES: usize = 50;
const MAX_NUMBER: i64 = 1_000_000;

/// One match-wide state.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct MatchStateDef {
    /// Key (a-z, 0-9, _) that abilities name it by.
    pub id: String,
    pub name: String,
    /// What it does, for the players.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The values it can have. Empty: it is a number.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<StateValue>,
    /// What it starts as: the position of a value, or the number.
    #[serde(skip_serializing_if = "is_zero")]
    pub start: i64,
    /// Smallest and largest number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    /// Changes by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advance: Option<StateAdvance>,
    /// Work all the time, whatever the state is now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<Ability>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// One value a state can have ("Rain").
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct StateValue {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Work only while the state has this value.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<Ability>,
}

/// A state that moves on by itself when a turn or a round starts.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StateAdvance {
    pub every: StateEvery,
    /// How many values to move on (after the last comes the first), or what
    /// is added to the number.
    #[serde(default = "one")]
    pub by: i64,
}

fn one() -> i64 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StateEvery {
    Turn,
    /// When the turn comes back around to the first player.
    Round,
}

impl MatchStateDef {
    pub fn is_number(&self) -> bool {
        self.values.is_empty()
    }

    /// The nearest thing to `n` the state can be: a position in the list
    /// (counting around the end) or a number within the limits.
    pub fn fit(&self, n: i64) -> i64 {
        if self.is_number() {
            n.min(self.max.unwrap_or(MAX_NUMBER))
                .max(self.min.unwrap_or(-MAX_NUMBER))
        } else {
            n.rem_euclid(self.values.len() as i64)
        }
    }

    pub fn position(&self, value: &str) -> Option<i64> {
        self.values
            .iter()
            .position(|v| v.id == value)
            .map(|i| i as i64)
    }

    /// The value at a position.
    pub fn at(&self, n: i64) -> Option<&StateValue> {
        usize::try_from(n).ok().and_then(|n| self.values.get(n))
    }

    /// Every list of abilities, with where it is in words.
    pub fn ability_lists(&self) -> impl Iterator<Item = (String, &Vec<Ability>)> {
        std::iter::once((format!("state \"{}\"", self.name), &self.abilities)).chain(
            self.values
                .iter()
                .map(|v| (format!("state \"{}\", {}", self.name, v.name), &v.abilities)),
        )
    }
}

fn named(what: &str, id: &str, name: &str, description: &str) -> Result<(), String> {
    if !is_slug(id) {
        return Err(format!(
            "{what}: the key \"{id}\" must start with a letter and use a-z, 0-9 and _"
        ));
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(format!("{what}: a name needs 1 to 40 characters"));
    }
    if description.chars().count() > 500 {
        return Err(format!(
            "{what}: a description can be at most 500 characters"
        ));
    }
    Ok(())
}

/// Check the states of a game.
pub fn validate(list: &[MatchStateDef]) -> Result<(), String> {
    if list.len() > MAX_STATES {
        return Err(format!("a game can have at most {MAX_STATES} states"));
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for s in list {
        let what = format!("state \"{}\"", s.name);
        named(&what, &s.id, &s.name, &s.description)?;
        if !ids.insert(&s.id) || !names.insert(s.name.trim().to_lowercase()) {
            return Err(format!("two states are called \"{}\"", s.name));
        }
        let mut value_ids = HashSet::new();
        let mut value_names = HashSet::new();
        if s.values.len() > MAX_VALUES {
            return Err(format!("{what} can have at most {MAX_VALUES} values"));
        }
        for v in &s.values {
            named(
                &format!("{what}, value \"{}\"", v.name),
                &v.id,
                &v.name,
                &v.description,
            )?;
            if !value_ids.insert(&v.id) || !value_names.insert(v.name.trim().to_lowercase()) {
                return Err(format!("{what} has two values called \"{}\"", v.name));
            }
        }
        let numbers = [Some(s.start), s.min, s.max, s.advance.map(|a| a.by)];
        if numbers.iter().flatten().any(|n| n.abs() > MAX_NUMBER) {
            return Err(format!("{what} uses a number that is too large"));
        }
        if s.is_number() {
            if let (Some(a), Some(b)) = (s.min, s.max) {
                if a > b {
                    return Err(format!("{what}: the smallest number is above the largest"));
                }
            }
        } else if s.min.is_some() || s.max.is_some() {
            return Err(format!("{what}: only a number has a smallest and largest"));
        }
        if s.fit(s.start) != s.start {
            return Err(format!("{what} starts as something it cannot be"));
        }
        for (place, abilities) in s.ability_lists() {
            crate::effects::validate_abilities(abilities, crate::effects::AbilityHome::State)
                .map_err(|e| format!("{place}: {e}"))?;
        }
    }
    Ok(())
}

/// What the abilities of a state or a boss cannot do: there is no card behind them.
pub(crate) fn ability_fits(a: &Ability, what: &str) -> Result<(), String> {
    if matches!(a.trigger, Trigger::Activated { .. }) {
        return Err(format!(
            "{what}'s abilities cannot be used by a player; pick a trigger"
        ));
    }
    if a.trigger
        .source()
        .is_some_and(|s| s.who == SourceWho::This || s.memory.is_some())
    {
        return Err(format!(
            "{what} is not a card, so its triggers are about any card"
        ));
    }
    if a.works_in.is_some() || matches!(a.trigger, Trigger::Ongoing { zone: Some(_) }) {
        return Err(format!("{what}'s abilities are not in a zone"));
    }
    if a.link.is_some() {
        return Err(format!("{what} cannot use a shared ability"));
    }
    Ok(())
}
