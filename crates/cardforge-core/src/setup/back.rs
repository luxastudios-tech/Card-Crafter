//! Back sides: a card may have a second face with its own template and its
//! own field values (double-sided cards).
//!
//! Stored on the card in the reserved value key [`CARD_BACK_KEY`], like
//! leader stats and visual effect settings, so it travels with the card
//! through duplication, type changes, import, export, rule sets, addons and
//! published games without a schema change. A card without the key is
//! single-sided.
//!
//! Two modes:
//! * [`BackMode::Info`] ("More information"): display only. The back uses the
//!   front's card type, and empty back values show the front's values. The
//!   engine never reads it.
//! * [`BackMode::Face`] ("Its other side"): a real second face. In a match the
//!   back is a card of its own (id `<card id>#back`, see [`back_card`]) that a
//!   flipped card is played as.
//!
//! The game-wide "card back" image (Rules > Table) is a different thing: the
//! picture drawn for cards a player may not see.

use super::auto_text::CARD_AUTO_TEXT_KEY;
use super::living::CARD_LIVING_KEY;
use super::model::{Card, CardTypeData};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The card value key that holds a card's [`CardBack`].
pub const CARD_BACK_KEY: &str = "$back";
/// Suffix of the id of a card's back side as a card of its own in a match.
pub const BACK_ID_SUFFIX: &str = "#back";

const MAX_NAME: usize = 200;

/// What the back side is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackMode {
    /// More information about the same card; display only.
    #[default]
    Info,
    /// The card's other side, played when the card is flipped.
    Face,
}

/// What small cards show where the back side faces the viewer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SmallView {
    /// The back side, drawn with its template.
    #[default]
    BackSide,
    /// The game's card back image until the card is enlarged.
    CardBack,
}

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}

/// A card's back side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CardBack {
    /// Off keeps the back's work stored while the card is single-sided.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default)]
    pub mode: BackMode,
    /// Card type of the back side (other side only); `None` = the front's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_type_id: Option<String>,
    /// Name on the back; empty uses the front's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The back's own template; `None` = the card type's default back
    /// template, then the template a card of the back's type would use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    /// Published template version the back is drawn with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_version: Option<u32>,
    /// Per-card adjustments for the back template.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub layout: Map<String, Value>,
    /// Field key -> value, for the back's card type.
    #[serde(default)]
    pub values: Map<String, Value>,
    #[serde(default)]
    pub small_view: SmallView,
    /// A flipped card stays flipped when it changes zone (other side only).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stays_flipped: bool,
}

impl Default for CardBack {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: BackMode::Info,
            card_type_id: None,
            name: String::new(),
            template_id: None,
            template_version: None,
            layout: Map::new(),
            values: Map::new(),
            small_view: SmallView::BackSide,
            stays_flipped: false,
        }
    }
}

impl CardBack {
    /// The card type id of the back side for a card of type `front_type`.
    pub fn type_id<'a>(&'a self, front_type: &'a str) -> &'a str {
        match (self.mode, &self.card_type_id) {
            (BackMode::Face, Some(t)) => t,
            _ => front_type,
        }
    }
}

/// Read a stored back side (structure only; values are checked by the card
/// save, which knows the card types).
pub fn parse(v: &Value) -> Result<CardBack, String> {
    let b: CardBack = serde_json::from_value(v.clone()).map_err(|e| format!("back side: {e}"))?;
    if b.name.chars().count() > MAX_NAME {
        return Err(format!(
            "back side: the name can be at most {MAX_NAME} characters"
        ));
    }
    if b.values
        .keys()
        .any(|k| k.starts_with('$') && k != CARD_AUTO_TEXT_KEY && k != CARD_LIVING_KEY)
    {
        return Err("back side: its values can't hold card settings such as leader stats".into());
    }
    if b.mode == BackMode::Info && b.card_type_id.is_some() {
        return Err("back side: only an other side can have its own card type".into());
    }
    if b.mode == BackMode::Info && b.stays_flipped {
        return Err("back side: only an other side can be flipped".into());
    }
    Ok(b)
}

/// A card's back side, when it has one that is turned on (unchecked read;
/// saving already checked it).
pub fn of_values(values: &Map<String, Value>) -> Option<CardBack> {
    values
        .get(CARD_BACK_KEY)
        .and_then(|v| serde_json::from_value::<CardBack>(v.clone()).ok())
        .filter(|b| b.enabled)
}

/// The id of the back side of card `front_id` as a card of its own.
pub fn back_id(front_id: &str) -> String {
    format!("{front_id}{BACK_ID_SUFFIX}")
}

/// The front card id of a back-side id, or `None` for any other id.
pub fn front_of(id: &str) -> Option<&str> {
    id.strip_suffix(BACK_ID_SUFFIX)
}

/// The template the back side is drawn with.
pub fn effective_template(
    back: &CardBack,
    front_type: &str,
    card_type: impl Fn(&str) -> Option<CardTypeData>,
) -> Option<String> {
    back.template_id
        .clone()
        .or_else(|| card_type(front_type).and_then(|t| t.back_template_id))
        .or_else(|| card_type(back.type_id(front_type)).and_then(|t| t.template_id))
}

/// The back side of `card` as a card of its own: the back's type, name and
/// values (with the front's values under them for "more information"
/// backs), template and adjustments. `None` when the card has no back side.
pub fn back_card(card: &Card, card_type: impl Fn(&str) -> Option<CardTypeData>) -> Option<Card> {
    let b = of_values(&card.values)?;
    let mut values = match b.mode {
        BackMode::Info => {
            let mut v = card.values.clone();
            v.retain(|k, _| !k.starts_with('$'));
            v
        }
        BackMode::Face => Map::new(),
    };
    for (k, v) in &b.values {
        if !v.is_null() {
            values.insert(k.clone(), v.clone());
        }
    }
    let template_id = effective_template(&b, &card.card_type_id, &card_type);
    Some(Card {
        id: back_id(&card.id),
        card_type_id: b.type_id(&card.card_type_id).to_string(),
        name: if b.name.trim().is_empty() {
            card.name.clone()
        } else {
            b.name.clone()
        },
        is_demo: card.is_demo,
        values,
        parked: Map::new(),
        deleted_at: card.deleted_at.clone(),
        template_id,
        template_version: b.template_version,
        layout: b.layout.clone(),
        created_at: card.created_at.clone(),
        updated_at: card.updated_at.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_and_defaults() {
        let b = parse(&json!({"values": {"rules": "More text"}})).unwrap();
        assert!(b.enabled);
        assert_eq!(b.mode, BackMode::Info);
        assert_eq!(b.small_view, SmallView::BackSide);
        assert!(parse(&json!({"mode": "info", "cardTypeId": "x"})).is_err());
        assert!(parse(&json!({"values": {"$leader": {}}})).is_err());
        assert!(parse(&json!({"what": 1})).is_err());
        let off = json!({"enabled": false});
        let mut m = Map::new();
        m.insert(CARD_BACK_KEY.into(), off);
        assert!(of_values(&m).is_none());
    }

    #[test]
    fn back_ids() {
        assert_eq!(back_id("abc"), "abc#back");
        assert_eq!(front_of("abc#back"), Some("abc"));
        assert_eq!(front_of("abc"), None);
    }

    #[test]
    fn info_backs_fall_back_to_front_values() {
        let mut values = Map::new();
        values.insert("attack".into(), json!(2));
        values.insert("rules".into(), json!("Front"));
        values.insert(
            CARD_BACK_KEY.into(),
            json!({"values": {"rules": "The rest of the text"}}),
        );
        let card = Card {
            id: "c1".into(),
            card_type_id: "t1".into(),
            name: "Water Elemental".into(),
            is_demo: false,
            values,
            parked: Map::new(),
            deleted_at: None,
            template_id: None,
            template_version: None,
            layout: Map::new(),
            created_at: String::new(),
            updated_at: String::new(),
        };
        let back = back_card(&card, |_| None).unwrap();
        assert_eq!(back.id, "c1#back");
        assert_eq!(back.name, "Water Elemental");
        assert_eq!(back.values["attack"], json!(2));
        assert_eq!(back.values["rules"], json!("The rest of the text"));
        assert!(!back.values.contains_key(CARD_BACK_KEY));
    }
}
