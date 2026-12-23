//! What a card instance is right now: its values with effects applied, its
//! keywords (printed, written in text, granted and removed), its abilities
//! and its costs.

use super::def::{number, GameDef};
use super::types::*;
use crate::setup::cards::braced_tokens;
use crate::setup::model::*;
use serde_json::{Map, Value};

/// The printed value, or the in-match replacement set by a developer
/// command or a permanent change such as damage.
/// A printed X reads as the card's X once it has one (set when played);
/// until then it stays "X".
pub fn base_value(def: &GameDef, inst: &CardInstance, field: &str) -> Option<Value> {
    if let Some(v) = inst.overrides.get(field) {
        return Some(v.clone());
    }
    let v = def.cards.get(&inst.card_id)?.values.get(field)?;
    match inst.x {
        Some(x) if is_x(v) => Some(Value::from(x)),
        _ => Some(v.clone()),
    }
}

/// The current value: base, then "set" modifiers (latest wins), then
/// "add" modifiers.
pub fn value(def: &GameDef, inst: &CardInstance, field: &str) -> Option<Value> {
    let mut v = base_value(def, inst, field);
    let mut add = 0i64;
    let mut touched = false;
    for m in &inst.modifiers {
        match &m.kind {
            ModKind::SetValue { field: f, value } if f == field => {
                v = Some(Value::from(*value));
            }
            ModKind::AddValue { field: f, amount } if f == field => {
                add += amount;
                touched = true;
            }
            _ => {}
        }
    }
    if touched {
        let n = v.as_ref().and_then(number).unwrap_or(0);
        v = Some(Value::from(n.saturating_add(add)));
    }
    v
}

/// The current value as a number: X counts as the card's X (0 before it
/// is played), and a cost field as the card's whole cost with cost changes,
/// so abilities can compare and use a card's cost.
pub fn number_value(def: &GameDef, inst: &CardInstance, field: &str) -> Option<i64> {
    let v = value(def, inst, field)?;
    if is_x(&v) {
        return Some(inst.x.unwrap_or(0));
    }
    if v.is_object() {
        let card = def.cards.get(&inst.card_id)?;
        let kind = def
            .card_types
            .get(&card.card_type_id)
            .and_then(|(_, t)| t.fields.iter().find(|f| f.id == field))
            .map(|f| f.kind);
        if matches!(kind, Some(FieldKind::Cost | FieldKind::ElementCost)) {
            return Some(total_cost(def, inst, &[]));
        }
        return None;
    }
    number(&v)
}

/// Fill in a keyword's default parameter values.
fn with_defaults(kw: Option<&KeywordData>, mut values: Map<String, Value>) -> Map<String, Value> {
    if let Some(k) = kw {
        for p in &k.parameters {
            if !values.contains_key(&p.key) {
                if let Some(d) = &p.default {
                    values.insert(p.key.clone(), d.clone());
                }
            }
        }
    }
    values
}

/// Read the values written after a keyword in text, such as "2" in
/// `{Cheaper 2}`, in the order of the keyword's parameters.
fn text_values(def: &GameDef, kw: &KeywordData, rest: &str) -> Map<String, Value> {
    let mut out = Map::new();
    for (p, word) in kw.parameters.iter().zip(rest.split_whitespace()) {
        let v = match p.kind {
            KeywordParamKind::Number => word.parse::<i64>().ok().map(Value::from),
            KeywordParamKind::Text => Some(Value::from(word)),
            KeywordParamKind::Choice => p
                .options
                .iter()
                .find(|o| o.eq_ignore_ascii_case(word))
                .map(|o| Value::from(o.as_str())),
            KeywordParamKind::Element => def
                .elements
                .iter()
                .find(|(_, n)| n.eq_ignore_ascii_case(word))
                .map(|(id, _)| Value::from(id.as_str())),
            KeywordParamKind::Resource => def
                .resources
                .iter()
                .find(|r| r.name.eq_ignore_ascii_case(word))
                .map(|r| Value::from(r.id.as_str())),
            KeywordParamKind::CardType => def
                .card_types
                .iter()
                .find(|(_, (n, _))| n.eq_ignore_ascii_case(word))
                .map(|(id, _)| Value::from(id.as_str())),
        };
        if let Some(v) = v {
            out.insert(p.key.clone(), v);
        }
    }
    out
}

/// The card's keywords with their values: from its keyword fields, from
/// `{Keyword}` in its text (the field's values win), its card type's innate
/// keywords, granted by effects, minus removed ones.
pub fn keywords(def: &GameDef, inst: &CardInstance) -> Vec<(String, Map<String, Value>)> {
    let mut out: Vec<(String, Map<String, Value>)> = vec![];
    let Some(card) = def.cards.get(&inst.card_id) else {
        return out;
    };
    for v in def.fields_of(card, FieldKind::Keywords) {
        for (id, values) in keyword_entries(v) {
            if !out.iter().any(|(k, _)| *k == id) {
                out.push((id, values));
            }
        }
    }
    let texts: Vec<&str> = [FieldKind::Text, FieldKind::LongText]
        .iter()
        .flat_map(|k| def.fields_of(card, *k))
        .filter_map(|v| v.as_str())
        .collect();
    for text in texts {
        for token in braced_tokens(text) {
            let Some((i, rest)) = super::def::match_keyword_token(
                token,
                def.keywords.iter().map(|(_, n, _)| n.as_str()),
            ) else {
                continue;
            };
            let (id, _, kw) = &def.keywords[i];
            match out.iter_mut().find(|(k, _)| k == id) {
                Some((_, values)) => {
                    for (k, v) in text_values(def, kw, rest) {
                        values.entry(k).or_insert(v);
                    }
                }
                None => out.push((id.clone(), text_values(def, kw, rest))),
            }
        }
    }
    // Innate keywords of the card's type: never printed, but they work
    // like any keyword the card has (the card's own values win).
    if let Some((_, t)) = def.card_types.get(&card.card_type_id) {
        for v in &t.keywords {
            for (id, values) in keyword_entries(v) {
                if def.keyword(&id).is_some() && !out.iter().any(|(k, _)| *k == id) {
                    out.push((id, values));
                }
            }
        }
    }
    for m in &inst.modifiers {
        match &m.kind {
            ModKind::GrantKeyword { keyword, values } => {
                match out.iter_mut().find(|(k, _)| k == keyword) {
                    Some((_, v)) => {
                        for (k, x) in values {
                            v.insert(k.clone(), x.clone());
                        }
                    }
                    None => out.push((keyword.clone(), values.clone())),
                }
            }
            ModKind::RemoveKeyword { keyword } => out.retain(|(k, _)| k != keyword),
            _ => {}
        }
    }
    out.into_iter()
        .map(|(id, v)| {
            let kw = def.keyword(&id);
            (id, with_defaults(kw, v))
        })
        .collect()
}

pub fn has_keyword(def: &GameDef, inst: &CardInstance, keyword: &str) -> bool {
    keywords(def, inst).iter().any(|(k, _)| k == keyword)
}

pub fn elements(def: &GameDef, inst: &CardInstance) -> Vec<String> {
    def.cards
        .get(&inst.card_id)
        .map(|c| def.elements_of(c))
        .unwrap_or_default()
}

/// One ability a card has right now, with where it came from.
#[derive(Debug, Clone)]
pub struct HeldAbility {
    pub origin: AbilityOrigin,
    pub ability: Ability,
    pub params: Map<String, Value>,
}

/// The card's type, if it still exists.
fn type_of<'a>(def: &'a GameDef, inst: &CardInstance) -> Option<(&'a String, &'a CardTypeData)> {
    let card = def.cards.get(&inst.card_id)?;
    def.card_types
        .get_key_value(&card.card_type_id)
        .map(|(id, (_, t))| (id, t))
}

/// Wrap an ability; a card type whose abilities tap the card adds "tap
/// this card" to the cost of every activated ability.
fn held(
    def: &GameDef,
    inst: &CardInstance,
    origin: AbilityOrigin,
    a: &Ability,
    params: Map<String, Value>,
) -> HeldAbility {
    let mut ability = a.clone();
    if matches!(
        ability.trigger,
        crate::setup::ability::Trigger::Activated { .. }
    ) && type_of(def, inst).is_some_and(|(_, t)| t.abilities_tap)
    {
        ability.cost.tap = true;
    }
    HeldAbility {
        origin,
        ability,
        params,
    }
}

/// The card's own abilities, then its card type's innate abilities, then
/// its keywords' behaviors.
pub fn abilities(def: &GameDef, inst: &CardInstance) -> Vec<HeldAbility> {
    let mut out = vec![];
    // A face-down card's abilities do not work until it is turned face up.
    if inst.face_down {
        return out;
    }
    if let Some(list) = def.card_abilities.get(&inst.card_id) {
        for a in list {
            out.push(held(def, inst, AbilityOrigin::Card, a, Map::new()));
        }
    }
    if let Some((id, t)) = type_of(def, inst) {
        for a in &t.abilities {
            let origin = AbilityOrigin::CardType {
                card_type: id.clone(),
            };
            out.push(held(def, inst, origin, a, Map::new()));
        }
    }
    for (id, values) in keywords(def, inst) {
        if let Some(b) = def.keyword(&id).and_then(|k| k.behavior.as_ref()) {
            for a in b {
                let origin = AbilityOrigin::Keyword {
                    keyword: id.clone(),
                };
                out.push(held(def, inst, origin, a, values.clone()));
            }
        }
    }
    out
}

/// Whether any of the card's abilities (as `abilities` lists them) passes
/// `f`, without copying them. Hot paths use it to skip cards before asking
/// for their abilities: most cards have no triggered or ongoing ability.
pub fn any_ability(
    def: &GameDef,
    inst: &CardInstance,
    mut f: impl FnMut(&Ability) -> bool,
) -> bool {
    if inst.face_down {
        return false;
    }
    if def
        .card_abilities
        .get(&inst.card_id)
        .is_some_and(|list| list.iter().any(&mut f))
    {
        return true;
    }
    if type_of(def, inst).is_some_and(|(_, t)| t.abilities.iter().any(&mut f)) {
        return true;
    }
    // Keywords are only worked out when one in the game has a behavior.
    if !def.keywords.iter().any(|(_, _, k)| k.behavior.is_some()) {
        return false;
    }
    keywords(def, inst).iter().any(|(id, _)| {
        def.keyword(id)
            .and_then(|k| k.behavior.as_ref())
            .is_some_and(|b| b.iter().any(&mut f))
    })
}

/// The abilities a player may use or see on the card now: its abilities,
/// or for a face-down card only the activated abilities (its own or its
/// type's) that may be used while face down.
pub fn usable_abilities(def: &GameDef, inst: &CardInstance) -> Vec<HeldAbility> {
    let mut out = held_usable_abilities(def, inst);
    // Attacks the game rules turn off cannot be used.
    out.retain(|h| def.combat_allows(&h.ability));
    // A card that can't attack can't use its attack abilities.
    if restricted(inst, Restriction::Attack) {
        out.retain(|h| h.ability.combat.is_none());
    }
    out
}

fn held_usable_abilities(def: &GameDef, inst: &CardInstance) -> Vec<HeldAbility> {
    if !inst.face_down {
        return abilities(def, inst);
    }
    let trap = |a: &&Ability| {
        matches!(
            a.trigger,
            crate::setup::ability::Trigger::Activated {
                from_face_down: true,
                ..
            }
        )
    };
    let mut out: Vec<HeldAbility> = def
        .card_abilities
        .get(&inst.card_id)
        .into_iter()
        .flatten()
        .filter(trap)
        .map(|a| held(def, inst, AbilityOrigin::Card, a, Map::new()))
        .collect();
    if let Some((id, t)) = type_of(def, inst) {
        for a in t.abilities.iter().filter(trap) {
            let origin = AbilityOrigin::CardType {
                card_type: id.clone(),
            };
            out.push(held(def, inst, origin, a, Map::new()));
        }
    }
    out
}

/// What the card costs in one resource, with cost changes applied (never below 0).
pub fn resource_cost(def: &GameDef, inst: &CardInstance, resource: &str) -> i64 {
    resource_cost_with(def, inst, resource, &[])
}

/// Like [`resource_cost`], with the controller's changes to the cost of
/// their next cards.
pub fn resource_cost_in(def: &GameDef, s: &MatchState, inst: &CardInstance, resource: &str) -> i64 {
    resource_cost_with(def, inst, resource, &player_changes(def, s, inst))
}

fn resource_cost_with(
    def: &GameDef,
    inst: &CardInstance,
    resource: &str,
    extra: &[ModKind],
) -> i64 {
    let Some(card) = def.cards.get(&inst.card_id) else {
        return 0;
    };
    let printed = def.cost_of(card, resource, inst.x.unwrap_or(0));
    let change: i64 = inst
        .modifiers
        .iter()
        .map(|m| &m.kind)
        .chain(extra)
        .filter_map(|m| match m {
            ModKind::Cost {
                resource: r,
                element: None,
                amount,
            } if r.as_deref().is_none_or(|r| r == resource) => Some(*amount),
            _ => None,
        })
        .sum();
    if printed == 0 && change <= 0 {
        return 0;
    }
    (printed + change).max(0)
}

/// The card's element cost with cost changes applied; amounts of 0 are left out.
pub fn element_cost(def: &GameDef, inst: &CardInstance) -> Vec<(String, i64)> {
    element_cost_with(def, inst, &[])
}

/// Like [`element_cost`], with the controller's changes to the cost of
/// their next cards.
pub fn element_cost_in(def: &GameDef, s: &MatchState, inst: &CardInstance) -> Vec<(String, i64)> {
    element_cost_with(def, inst, &player_changes(def, s, inst))
}

fn element_cost_with(def: &GameDef, inst: &CardInstance, extra: &[ModKind]) -> Vec<(String, i64)> {
    let Some(card) = def.cards.get(&inst.card_id) else {
        return vec![];
    };
    let mut cost = def.element_cost(card, inst.x.unwrap_or(0));
    for m in inst.modifiers.iter().map(|m| &m.kind).chain(extra) {
        if let ModKind::Cost {
            element: Some(e),
            amount,
            ..
        } = m
        {
            if e == ALL_ELEMENTS {
                for x in cost.iter_mut() {
                    x.1 = (x.1 + amount).max(0);
                }
                continue;
            }
            match cost.iter_mut().find(|(k, _)| k == e) {
                Some(x) => x.1 = (x.1 + amount).max(0),
                None if *amount > 0 => cost.push((e.clone(), *amount)),
                None => {}
            }
        }
    }
    cost.retain(|(_, n)| *n > 0);
    cost
}

/// Everything the card costs, in resources and elements, with its own cost
/// changes (and `extra` ones) applied.
pub fn total_cost(def: &GameDef, inst: &CardInstance, extra: &[ModKind]) -> i64 {
    let resources: i64 = def
        .resources
        .iter()
        .map(|r| resource_cost_with(def, inst, &r.id, extra))
        .sum();
    resources
        + element_cost_with(def, inst, extra)
            .iter()
            .map(|(_, n)| n)
            .sum::<i64>()
}

/// The controller's cost changes that apply to this card (by card type).
pub(crate) fn player_changes(def: &GameDef, s: &MatchState, inst: &CardInstance) -> Vec<ModKind> {
    let Some(p) = s.players.get(inst.controller) else {
        return vec![];
    };
    if p.cost_changes.is_empty() {
        return vec![];
    }
    let ty = def
        .cards
        .get(&inst.card_id)
        .map(|c| c.card_type_id.as_str());
    p.cost_changes
        .iter()
        .filter(|c| c.card_type.as_deref().is_none_or(|t| Some(t) == ty))
        .map(|c| c.as_mod())
        .collect()
}

/// The card's tags: entries of its tag and choice fields, plus the words of
/// its one-line text fields (so a Supertype of "Legendary Treasure" counts
/// as the tags Legendary and Treasure, and as the whole phrase). This
/// matches what the deck builder treats as tags. Trimmed; compare them
/// case-insensitively.
pub fn tags(def: &GameDef, inst: &CardInstance) -> Vec<String> {
    let card = def.cards.get(&inst.card_id);
    card.map(|c| tags_of(def, c)).unwrap_or_default()
}

/// The same for a card outside a match.
pub(crate) fn tags_of(def: &GameDef, card: &Card) -> Vec<String> {
    let mut out: Vec<String> = def
        .fields_of(card, FieldKind::Tags)
        .chain(def.fields_of(card, FieldKind::Choice))
        .flat_map(super::def::strings)
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    for v in def
        .fields_of(card, FieldKind::Text)
        .filter_map(|v| v.as_str())
    {
        out.extend(
            v.split(|c: char| c.is_whitespace() || c == ',')
                .filter(|w| !w.is_empty())
                .map(String::from),
        );
        let whole = v.trim();
        if !whole.is_empty() {
            out.push(whole.to_string());
        }
    }
    out
}

/// Whether the card has this tag (see [`tags`]), case-insensitively.
pub fn has_tag(def: &GameDef, inst: &CardInstance, tag: &str) -> bool {
    let tag = tag.trim();
    !tag.is_empty() && tags(def, inst).iter().any(|x| x.eq_ignore_ascii_case(tag))
}

/// How this card is put into play: its keywords (also granted ones) first,
/// then its card type. Face down wins over "choice", which wins over face
/// up. With face-down cards off in the rules, always face up.
pub fn play_face(def: &GameDef, inst: &CardInstance) -> crate::setup::model::PlayFace {
    use crate::setup::model::PlayFace;
    if !def.rules.face_down.enabled {
        return PlayFace::Up;
    }
    let from_keywords: Vec<PlayFace> = keywords(def, inst)
        .iter()
        .filter_map(|(k, _)| def.keyword(k).and_then(|d| d.play_face))
        .collect();
    if from_keywords.contains(&PlayFace::Down) {
        return PlayFace::Down;
    }
    if from_keywords.contains(&PlayFace::Choice) {
        return PlayFace::Choice;
    }
    if from_keywords.contains(&PlayFace::Up) {
        return PlayFace::Up;
    }
    def.cards
        .get(&inst.card_id)
        .and_then(|c| def.card_types.get(&c.card_type_id))
        .map(|(_, t)| t.play_face)
        .unwrap_or_default()
}

/// A card's printed elements and keywords (as a fresh copy in a deck has
/// them), for filters such as an opponent's favorite cards.
pub fn printed_traits(
    def: &GameDef,
    card: &crate::setup::model::Card,
) -> (Vec<String>, Vec<String>) {
    let fresh: Option<CardInstance> = serde_json::from_value(serde_json::json!({
        "id": 0, "cardId": card.id, "owner": 0, "controller": 0, "zone": 0
    }))
    .ok();
    let keywords = fresh
        .map(|i| keywords(def, &i).into_iter().map(|(k, _)| k).collect())
        .unwrap_or_default();
    (def.elements_of(card), keywords)
}

/// Whether `inst` has a protection of this kind that applies against
/// `player` (`None`: against everyone, such as a state check).
pub fn protected(
    def: &GameDef,
    inst: &CardInstance,
    protection: Protection,
    player: Option<usize>,
) -> bool {
    inst.modifiers.iter().any(|m| match &m.kind {
        ModKind::Protect {
            protection: p,
            from_opponents,
            ..
        } if *p == protection => {
            !*from_opponents || player.is_some_and(|pl| !def.allied(pl, inst.controller))
        }
        _ => false,
    })
}

/// How a card's "can't be destroyed" protection meets a state check:
/// `None` without one, otherwise whether it still dies to a lethal value
/// that does not come from damage ("stat changes still destroy it").
/// State checks belong to nobody, so "Against" does not matter here.
pub fn indestructible_for_checks(inst: &CardInstance) -> Option<bool> {
    let mut found = None;
    for m in &inst.modifiers {
        if let ModKind::Protect {
            protection: Protection::Indestructible,
            stat_lethal,
            ..
        } = &m.kind
        {
            // Any protection without the exception wins.
            found = Some(found.unwrap_or(true) && *stat_lethal);
        }
    }
    found
}

/// Whether a "can't attack" or "can't block" effect is on the card.
pub fn restricted(inst: &CardInstance, what: Restriction) -> bool {
    inst.modifiers
        .iter()
        .any(|m| matches!(&m.kind, ModKind::Restrict { what: w } if *w == what))
}

/// Whether an effect lets the card be played from where it is, and where it
/// then goes once played (`None` inside: where its card type sends it).
pub fn playable_here(inst: &CardInstance) -> Option<Option<String>> {
    inst.modifiers.iter().find_map(|m| match &m.kind {
        ModKind::Playable { after_play } => Some(after_play.clone()),
        _ => None,
    })
}
