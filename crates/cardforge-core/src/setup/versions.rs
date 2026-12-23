//! Alternate versions of a card: the same card with another picture,
//! template, name line, flavor text or rarity (a full-art printing, a
//! promo).
//!
//! Stored on the card in the reserved value key [`CARD_VERSIONS_KEY`], like
//! the back side, so versions travel with the card through duplication,
//! import, export, addons and published games without a schema change.
//!
//! A version changes only how a copy looks. The engine, deck rules and
//! searches always use the main card: a match knows a copy's *print* only to
//! show it. A print names a version, a foil kind, or both:
//!
//! * `""`: the card as it is
//! * `<foil kind id>`: a foil of the card
//! * `v:<version id>`: a version
//! * `v:<version id>+<foil kind id>`: a foil of a version

use super::model::{Card, FieldDef, FieldKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

/// The card value key that holds a card's versions (a list).
pub const CARD_VERSIONS_KEY: &str = "$versions";
pub const MAX_VERSIONS: usize = 20;
const MAX_NAME: usize = 60;
const VERSION_PREFIX: &str = "v:";

/// Copies by print, by card id. Copies not listed are plain.
pub type Prints = BTreeMap<String, BTreeMap<String, u32>>;

fn is_zero(n: &f64) -> bool {
    *n == 0.0
}

/// One alternate version of a card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CardVersion {
    /// Stays the same for good: what players own and put in decks names it.
    pub id: String,
    /// What the version is called ("Full art"), not the card's name.
    pub name: String,
    /// `None`: the template the main card uses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    /// Published template version it is drawn with (own template only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_version: Option<u32>,
    /// The version's own layout adjustments. Empty without a template of its
    /// own: the main card's are used.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub layout: Map<String, Value>,
    /// Field key -> value, for the fields that differ from the main card.
    #[serde(default)]
    pub values: Map<String, Value>,
    /// Percent of the copies pulled from packs that are this version.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pack_chance: f64,
}

/// Fields a version may have its own value for: pictures, texts and the
/// rarity. Everything a rule reads comes from the main card.
pub fn may_differ(f: &FieldDef) -> bool {
    matches!(
        f.kind,
        FieldKind::Image | FieldKind::Text | FieldKind::LongText | FieldKind::Rarity
    )
}

/// Read stored versions (structure only; values are checked by the card save).
pub fn parse(v: &Value) -> Result<Vec<CardVersion>, String> {
    let list: Vec<CardVersion> =
        serde_json::from_value(v.clone()).map_err(|e| format!("versions: {e}"))?;
    if list.len() > MAX_VERSIONS {
        return Err(format!("a card can have at most {MAX_VERSIONS} versions"));
    }
    let mut seen = HashSet::new();
    let mut chance = 0.0;
    for x in &list {
        let ok = !x.id.is_empty()
            && x.id.len() <= 40
            && x.id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !ok || !seen.insert(x.id.as_str()) {
            return Err("versions: every version needs an id of its own".into());
        }
        if x.name.trim().is_empty() || x.name.chars().count() > MAX_NAME {
            return Err(format!(
                "a card version needs a name of 1 to {MAX_NAME} characters"
            ));
        }
        if !x.pack_chance.is_finite() || !(0.0..=100.0).contains(&x.pack_chance) {
            return Err(format!(
                "version \"{}\": the chance must be 0 to 100",
                x.name
            ));
        }
        chance += x.pack_chance;
    }
    if chance > 100.0 + 1e-6 {
        return Err("the versions' pack chances add up to more than 100%".into());
    }
    Ok(list)
}

/// A card's versions (unchecked read; saving already checked them).
pub fn of_values(values: &Map<String, Value>) -> Vec<CardVersion> {
    values
        .get(CARD_VERSIONS_KEY)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// The id of a version as a drawn side of its card (template updates).
pub fn side_id(card_id: &str, version: &str) -> String {
    format!("{card_id}#{VERSION_PREFIX}{version}")
}

/// Card id and version id of a [`side_id`].
pub fn of_side(id: &str) -> Option<(&str, &str)> {
    id.split_once("#v:")
}

/// The print of a copy; `None` when it is plain.
pub fn print_key(version: Option<&str>, foil: Option<&str>) -> Option<String> {
    match (version, foil) {
        (None, None) => None,
        (None, Some(f)) => Some(f.to_string()),
        (Some(v), None) => Some(format!("{VERSION_PREFIX}{v}")),
        (Some(v), Some(f)) => Some(format!("{VERSION_PREFIX}{v}+{f}")),
    }
}

/// Version id and foil kind id of a print.
pub fn split_print(print: &str) -> (Option<&str>, Option<&str>) {
    let some = |s| Some(s).filter(|s: &&str| !s.is_empty());
    match print.strip_prefix(VERSION_PREFIX) {
        Some(rest) => match rest.split_once('+') {
            Some((v, f)) => (some(v), some(f)),
            None => (some(rest), None),
        },
        None => (None, some(print)),
    }
}

/// Whether `print` is something this card and game have.
pub fn print_exists(card: &Card, foils: &[super::model::FoilKind], print: &str) -> bool {
    let (version, foil) = split_print(print);
    (version.is_some() || foil.is_some())
        && version.is_none_or(|v| of_values(&card.values).iter().any(|x| x.id == v))
        && foil.is_none_or(|f| foils.iter().any(|x| x.id == f))
}

/// Keep at most `count` copies of `prints`, in order.
pub fn cap(prints: &BTreeMap<String, u32>, count: u32) -> BTreeMap<String, u32> {
    let mut left = count;
    let mut out = BTreeMap::new();
    for (p, n) in prints {
        let n = (*n).min(left);
        if n > 0 && !p.is_empty() {
            out.insert(p.clone(), n);
            left -= n;
        }
    }
    out
}

/// Which prints `count` copies in a player's deck are, from what the player
/// owns. Their own choice first, as far as they own it. Without a choice
/// every special copy they own is shown: versions, then foils, and plain
/// copies for the rest.
pub fn owned_prints(
    count: u32,
    owned: &BTreeMap<String, u32>,
    chosen: Option<&BTreeMap<String, u32>>,
) -> BTreeMap<String, u32> {
    let have = |p: &str| owned.get(p).copied().unwrap_or(0);
    if let Some(c) = chosen {
        let mine = c
            .iter()
            .map(|(p, n)| (p.clone(), (*n).min(have(p))))
            .collect();
        return cap(&mine, count);
    }
    let mut order: Vec<&String> = owned.keys().collect();
    order.sort_by_key(|p| (split_print(p).0.is_none(), p.as_str()));
    // One of each first, so a deck shows as many different ones as it can.
    let mut out: BTreeMap<String, u32> = BTreeMap::new();
    let mut left = count;
    let mut more = true;
    while left > 0 && more {
        more = false;
        for p in &order {
            let n = out.get(*p).copied().unwrap_or(0);
            if left > 0 && n < have(p) {
                out.insert((*p).clone(), n + 1);
                left -= 1;
                more = true;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(l: &[(&str, u32)]) -> BTreeMap<String, u32> {
        l.iter().map(|(k, n)| (k.to_string(), *n)).collect()
    }

    #[test]
    fn prints_name_versions_and_foils() {
        for (v, f) in [
            (None, Some("holo")),
            (Some("full"), None),
            (Some("full"), Some("holo")),
        ] {
            let k = print_key(v, f).unwrap();
            assert_eq!(split_print(&k), (v, f), "{k}");
        }
        assert_eq!(print_key(None, None), None);
        assert_eq!(split_print(""), (None, None));
        assert_eq!(of_side(&side_id("c", "full")), Some(("c", "full")));
        assert_eq!(of_side("c#back"), None);
    }

    #[test]
    fn versions_are_checked() {
        let v = |x: Value| parse(&x);
        assert!(v(json!([{"id": "a", "name": "Full art", "packChance": 5}])).is_ok());
        assert!(v(json!([{"id": "a", "name": " "}])).is_err());
        assert!(v(json!([{"id": "a+b", "name": "x"}])).is_err());
        assert!(v(json!([{"id": "a", "name": "x"}, {"id": "a", "name": "y"}])).is_err());
        assert!(
            v(json!([{"id": "a", "name": "x", "packChance": 60}, {"id": "b", "name": "y", "packChance": 60}]))
                .is_err()
        );
    }

    #[test]
    fn a_deck_shows_every_kind_of_copy_the_player_owns() {
        // The owner's example: one plain, one foil and one full art copy.
        let owned = map(&[("holo", 1), ("v:full", 1)]);
        assert_eq!(owned_prints(3, &owned, None), owned, "and one plain copy");
        assert_eq!(owned_prints(1, &owned, None), map(&[("v:full", 1)]));
        let many = map(&[("holo", 4), ("v:full", 1), ("v:full+holo", 1)]);
        assert_eq!(
            owned_prints(4, &many, None),
            map(&[("holo", 2), ("v:full", 1), ("v:full+holo", 1)])
        );
        // A choice wins, but never shows more than is owned.
        let none = BTreeMap::new();
        assert_eq!(owned_prints(3, &owned, Some(&none)), none);
        assert_eq!(
            owned_prints(3, &owned, Some(&map(&[("holo", 3), ("v:gone", 1)]))),
            map(&[("holo", 1)])
        );
        assert_eq!(
            cap(&map(&[("a", 2), ("b", 2)]), 3),
            map(&[("a", 2), ("b", 1)])
        );
    }
}
