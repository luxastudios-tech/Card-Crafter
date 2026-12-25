//! The game definition a match runs on: a read-only copy of the project's
//! rules, card types, cards, resources, elements and requirements, with the
//! lookups the engine needs. Nothing here is specific to one game.

use super::scripts::Script;
use super::EngineError;
use crate::extensions::Registry;
use crate::setup::model::*;
use crate::setup::refs::State;
use crate::setup::teams::TeamRules;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct NamedResource {
    pub id: String,
    pub name: String,
    pub data: ResourceData,
}

#[derive(Debug, Clone)]
pub struct GameDef {
    pub rules: GameRules,
    pub card_types: HashMap<String, (String, CardTypeData)>,
    pub cards: HashMap<String, Card>,
    /// In the project's display order.
    pub resources: Vec<NamedResource>,
    /// (id, name) in the project's display order.
    pub elements: Vec<(String, String)>,
    pub requirements: HashMap<String, (String, RequirementData)>,
    pub element_data: HashMap<String, ElementData>,
    /// Keyword id -> (name, settings), in display order.
    pub keywords: Vec<(String, String, KeywordData)>,
    /// Card id -> abilities from its Abilities fields.
    pub card_abilities: HashMap<String, Vec<Ability>>,
    /// Custom (Lua) effects by id, and by the ids they replace.
    pub scripts: HashMap<String, Arc<Script>>,
    pub deck_zone: String,
    pub hand_zone: String,
    /// Card id -> what the card sets for its player while it leads a deck.
    /// Empty unless the leader rule lets leaders set player stats.
    pub leader_stats: HashMap<String, crate::setup::leader::LeaderStats>,
    /// Front card ids of double-sided cards whose back side stays flipped
    /// when the card changes zone.
    pub stays_flipped: std::collections::HashSet<String>,
    /// The bosses of the match being played, by seat (set by `Game::new`).
    pub bosses: BTreeMap<usize, Arc<crate::setup::boss::BossData>>,
    /// The game's own number of players and teams, while `rules` has those
    /// of a match against a boss.
    pub own_seats: Option<(u32, Option<TeamRules>)>,
}

/// Where a seat's boons lie: seen by everyone, and in no game's own rules.
fn boon_zone() -> &'static Zone {
    static ZONE: std::sync::OnceLock<Zone> = std::sync::OnceLock::new();
    ZONE.get_or_init(|| Zone {
        id: super::BOONS.to_string(),
        name: "Upgrades".to_string(),
        role: crate::setup::model::ZoneRole::Other,
        visibility: crate::setup::model::Visibility::Public,
        ordered: false,
        shared: false,
        max_cards: None,
    })
}

impl GameDef {
    /// Build from a loaded project state. Fails with a readable message when
    /// the rules cannot run a match (for example, no deck or hand zone).
    pub fn from_state(s: &State) -> Result<GameDef, EngineError> {
        let rules = s.rules.clone();
        let zone_of = |role: ZoneRole| {
            rules
                .zones
                .iter()
                .find(|z| z.role == role)
                .map(|z| z.id.clone())
        };
        let deck_zone = zone_of(ZoneRole::Deck).ok_or_else(|| {
            EngineError::Setup(
                "the game rules need a zone with the Deck role to start a match".into(),
            )
        })?;
        let hand_zone = zone_of(ZoneRole::Hand).ok_or_else(|| {
            EngineError::Setup(
                "the game rules need a zone with the Hand role to start a match".into(),
            )
        })?;
        if rules.players == 0 {
            return Err(EngineError::Setup(
                "the game rules need at least one player".into(),
            ));
        }
        let card_types: HashMap<String, (String, CardTypeData)> = s
            .card_types
            .iter()
            .map(|(i, d)| (i.id.clone(), (i.name.clone(), d.clone())))
            .collect();
        // Every card, plus the back side of each card whose back is an other
        // side, as a card of its own (`<id>#back`) that a flipped card is.
        let mut all_cards: Vec<Card> = vec![];
        let mut stays_flipped = std::collections::HashSet::new();
        for c in s.cards.iter().filter(|c| c.deleted_at.is_none()) {
            all_cards.push(c.clone());
            let face = crate::setup::back::of_values(&c.values)
                .filter(|b| b.mode == crate::setup::back::BackMode::Face);
            if let Some(b) = face {
                if let Some(back) = crate::setup::back::back_card(c, |id| s.card_type(id).cloned())
                {
                    if b.stays_flipped {
                        stays_flipped.insert(c.id.clone());
                    }
                    all_cards.push(back);
                }
            }
        }
        let mut card_abilities = HashMap::new();
        for c in &all_cards {
            let Some((_, t)) = card_types.get(&c.card_type_id) else {
                continue;
            };
            let mut list: Vec<Ability> = vec![];
            for f in t.fields.iter().filter(|f| f.kind == FieldKind::Abilities) {
                if let Some(v) = c.values.get(&f.id) {
                    if let Ok(mut a) = serde_json::from_value::<Vec<Ability>>(v.clone()) {
                        list.append(&mut a);
                    }
                }
            }
            if !list.is_empty() {
                card_abilities.insert(c.id.clone(), list);
            }
        }
        let leader_stats = if rules.deck.leader.as_ref().is_some_and(|l| l.leader_stats) {
            s.cards
                .iter()
                .filter(|c| c.deleted_at.is_none())
                .filter_map(|c| {
                    crate::setup::leader::of_values(&c.values).map(|ls| (c.id.clone(), ls))
                })
                .collect()
        } else {
            HashMap::new()
        };
        Ok(GameDef {
            leader_stats,
            element_data: s
                .elements
                .iter()
                .map(|(i, d)| (i.id.clone(), d.clone()))
                .collect(),
            keywords: s
                .keywords
                .iter()
                .map(|(i, d)| (i.id.clone(), i.name.clone(), d.clone()))
                .collect(),
            card_abilities,
            scripts: HashMap::new(),
            card_types,
            cards: all_cards.into_iter().map(|c| (c.id.clone(), c)).collect(),
            stays_flipped,
            bosses: BTreeMap::new(),
            own_seats: None,
            resources: s
                .resources
                .iter()
                .filter_map(|(i, d)| {
                    let data = match rules.resource_modes.get(&i.id).copied().unwrap_or_default() {
                        ResourceMode::Off => return None,
                        ResourceMode::On => d.clone(),
                        ResourceMode::Demo => crate::setup::demo::resources()
                            .iter()
                            .find(|r| r.id == i.id)
                            .or_else(|| {
                                crate::setup::demo::resources()
                                    .iter()
                                    .find(|r| r.name.eq_ignore_ascii_case(&i.name))
                            })
                            .map(|r| r.data.clone())
                            .unwrap_or_else(|| d.clone()),
                    };
                    Some(NamedResource {
                        id: i.id.clone(),
                        name: i.name.clone(),
                        data,
                    })
                })
                .collect(),
            elements: s
                .elements
                .iter()
                .map(|(i, _)| (i.id.clone(), i.name.clone()))
                .collect(),
            requirements: s
                .requirements
                .iter()
                .map(|(i, d)| (i.id.clone(), (i.name.clone(), d.clone())))
                .collect(),
            rules,
            deck_zone,
            hand_zone,
        })
    }

    /// Load the custom effects a registry offers (valid, active ones),
    /// reading their entry files now so a match never reads files.
    pub fn with_scripts(mut self, registry: &Registry) -> GameDef {
        for e in registry.available() {
            let Some(m) = &e.manifest else { continue };
            let Ok(path) = crate::extensions::manifest::safe_entry_path(&e.folder, &m.entry) else {
                continue;
            };
            let Ok(source) = std::fs::read_to_string(&path) else {
                continue;
            };
            self.add_script(Script::from_manifest(m, source), &m.replaces);
        }
        self
    }

    /// SHA-256 of everything a match depends on. Two computers with the same
    /// fingerprint play the same setup and commands to the same match.
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        fn put(h: &mut Sha256, what: &str, v: &impl serde::Serialize) {
            // Through a value with sorted keys, so no map's order matters.
            fn sorted(v: Value) -> Value {
                match v {
                    Value::Array(a) => a.into_iter().map(sorted).collect(),
                    Value::Object(m) => {
                        let m: BTreeMap<String, Value> =
                            m.into_iter().map(|(k, v)| (k, sorted(v))).collect();
                        Value::Object(m.into_iter().collect())
                    }
                    v => v,
                }
            }
            let v = sorted(serde_json::to_value(v).unwrap_or_default());
            h.update(format!("{what}\n{v}\n"));
        }
        let mut h = Sha256::new();
        put(&mut h, "engine", &super::ENGINE_RULES_VERSION);
        put(&mut h, "rules", &self.rules);
        put(&mut h, "card types", &self.card_types);
        let cards: BTreeMap<_, _> = self
            .cards
            .iter()
            .map(|(id, c)| (id, (&c.name, &c.card_type_id, &c.values)))
            .collect();
        put(&mut h, "cards", &cards);
        let resources: Vec<_> = self
            .resources
            .iter()
            .map(|r| (&r.id, &r.name, &r.data))
            .collect();
        put(&mut h, "resources", &resources);
        put(&mut h, "elements", &self.elements);
        put(&mut h, "requirements", &self.requirements);
        put(&mut h, "element data", &self.element_data);
        put(&mut h, "keywords", &self.keywords);
        put(&mut h, "leaders", &self.leader_stats);
        let flipped: std::collections::BTreeSet<_> = self.stays_flipped.iter().collect();
        put(&mut h, "stays flipped", &flipped);
        let scripts: BTreeMap<_, _> = self
            .scripts
            .iter()
            .map(|(id, s)| (id, (&s.id, &s.version, &s.entry, &s.source)))
            .collect();
        put(&mut h, "scripts", &scripts);
        hex::encode(h.finalize())
    }

    /// Add one custom effect, also under the ids it replaces (unless those
    /// ids are effects of their own).
    pub fn add_script(&mut self, script: Script, replaces: &[String]) {
        let s = Arc::new(script);
        for r in replaces {
            self.scripts.entry(r.clone()).or_insert_with(|| s.clone());
        }
        self.scripts.insert(s.id.clone(), s);
    }

    pub fn script(&self, id: &str) -> Option<&Script> {
        self.scripts.get(id).map(|s| s.as_ref())
    }

    pub fn zone(&self, id: &str) -> Option<&Zone> {
        if id == super::BOONS {
            return Some(boon_zone());
        }
        self.rules.zones.iter().find(|z| z.id == id)
    }

    /// Whether the rules let this ability be used (combat settings).
    pub fn combat_allows(&self, a: &Ability) -> bool {
        match a.combat {
            None => true,
            // The combat system does the fighting.
            _ if self.rules.combat.system.is_some() => false,
            Some(CombatRole::AttackCard) => self.rules.combat.attack_cards,
            Some(CombatRole::AttackPlayer) => self.rules.combat.attack_players,
        }
    }

    /// Whether a resource is part of this match. Costs in, and changes to,
    /// a resource the rules turned off are ignored.
    pub fn uses_resource(&self, id: &str) -> bool {
        self.resource(id).is_some()
    }

    pub fn resource(&self, id: &str) -> Option<&NamedResource> {
        self.resources.iter().find(|r| r.id == id)
    }

    pub fn resource_name(&self, id: &str) -> String {
        self.resource(id)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "an unknown resource".into())
    }

    pub fn element_name(&self, id: &str) -> String {
        self.elements
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| "an unknown element".into())
    }

    /// The player's pools, (key, name) in display order: one per element,
    /// then the colorless pool (key "any"), which pays only the "any
    /// element" part of costs. Games without elements have no pools.
    pub fn pools(&self) -> Vec<(String, String)> {
        let mut out = self.elements.clone();
        if !out.is_empty() {
            out.push((
                ANY_ELEMENT.to_string(),
                self.rules.terms.colorless().to_string(),
            ));
        }
        out
    }

    /// Whether `id` names one of the player's pools.
    pub fn is_pool(&self, id: &str) -> bool {
        (id == ANY_ELEMENT && !self.elements.is_empty())
            || self.elements.iter().any(|(i, _)| i == id)
    }

    /// The name of a pool: an element's name, or the game's word for colorless.
    pub fn pool_name(&self, id: &str) -> String {
        if id == ANY_ELEMENT {
            self.rules.terms.colorless().to_string()
        } else {
            self.element_name(id)
        }
    }

    /// How a pool fills and empties.
    pub fn pool_settings(&self, id: &str) -> Option<&PoolSettings> {
        if id == ANY_ELEMENT {
            Some(&self.rules.colorless_pool)
        } else {
            self.element_data.get(id).map(|d| &d.pool)
        }
    }

    pub fn type_name(&self, id: &str) -> String {
        self.card_types
            .get(id)
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| "an unknown card type".into())
    }

    pub fn zone_name(&self, id: &str) -> String {
        self.zone(id)
            .map(|z| z.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    /// Whether the card `front_id`'s back side stays flipped on zone changes.
    pub fn stays_flipped(&self, front_id: &str) -> bool {
        self.stays_flipped.contains(front_id)
    }

    pub fn card_name(&self, id: &str) -> String {
        self.cards
            .get(id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "an unknown card".into())
    }

    /// Phase ids in order. A game without phases has one unnamed phase.
    pub fn phase_ids(&self) -> Vec<String> {
        if self.rules.phases.is_empty() {
            vec![String::new()]
        } else {
            self.rules.phases.iter().map(|p| p.id.clone()).collect()
        }
    }

    pub fn phase_name(&self, id: &str) -> String {
        self.rules
            .phases
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Turn".into())
    }

    pub fn keyword(&self, id: &str) -> Option<&KeywordData> {
        self.keywords
            .iter()
            .find(|(k, _, _)| k == id)
            .map(|(_, _, d)| d)
    }

    pub fn keyword_name(&self, id: &str) -> String {
        self.keywords
            .iter()
            .find(|(k, _, _)| k == id)
            .map(|(_, n, _)| n.clone())
            .unwrap_or_else(|| "an unknown keyword".into())
    }

    /// How element costs of this card are paid.
    pub fn element_payment(&self, card: &Card) -> ElementPayment {
        self.card_types
            .get(&card.card_type_id)
            .and_then(|(_, t)| t.element_payment.clone())
            .unwrap_or_else(|| self.rules.element_payment.clone())
    }

    pub fn after_play(&self, card: &Card) -> Option<String> {
        self.card_types
            .get(&card.card_type_id)
            .and_then(|(_, t)| t.after_play.clone())
    }

    pub(crate) fn fields_of<'a>(
        &'a self,
        card: &'a Card,
        kind: FieldKind,
    ) -> impl Iterator<Item = &'a Value> + 'a {
        let fields = self
            .card_types
            .get(&card.card_type_id)
            .map(|(_, t)| t.fields.as_slice())
            .unwrap_or(&[]);
        fields
            .iter()
            .filter(move |f| f.kind == kind)
            .filter_map(move |f| card.values.get(&f.id))
    }

    /// The card's cost in one resource, summed over its cost fields.
    /// What the card costs in one resource, summed over its cost fields;
    /// an amount of X counts as `x`.
    pub fn cost_of(&self, card: &Card, resource_id: &str, x: i64) -> i64 {
        self.fields_of(card, FieldKind::Cost)
            .filter_map(|v| v.get(resource_id))
            .filter_map(|v| amount(v, x))
            .sum()
    }

    /// Element cost (element id or "any" -> amount), summed over fields; an
    /// amount of X counts as `x`.
    pub fn element_cost(&self, card: &Card, x: i64) -> Vec<(String, i64)> {
        let mut out: Vec<(String, i64)> = vec![];
        for v in self.fields_of(card, FieldKind::ElementCost) {
            if let Some(m) = v.as_object() {
                for (k, a) in m {
                    let a = amount(a, x).unwrap_or(0);
                    if a == 0 {
                        continue;
                    }
                    match out.iter_mut().find(|(e, _)| e == k) {
                        Some(x) => x.1 += a,
                        None => out.push((k.clone(), a)),
                    }
                }
            }
        }
        out
    }

    /// How the card's X is worked out: its first X value field.
    pub fn x_rule(&self, card: &Card) -> Option<XRule> {
        self.fields_of(card, FieldKind::XValue)
            .find_map(|v| serde_json::from_value(v.clone()).ok())
    }

    /// Whether the card uses X: an X rule, or X in a number field or cost.
    pub fn uses_x(&self, card: &Card) -> bool {
        if self.x_rule(card).is_some() || self.fields_of(card, FieldKind::Number).any(is_x) {
            return true;
        }
        self.fields_of(card, FieldKind::Cost)
            .chain(self.fields_of(card, FieldKind::ElementCost))
            .filter_map(|v| v.as_object())
            .any(|o| o.values().any(is_x))
    }

    /// The card's elements in order.
    pub fn elements_of(&self, card: &Card) -> Vec<String> {
        let mut out = vec![];
        for v in self.fields_of(card, FieldKind::Element) {
            for s in strings(v) {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        out
    }

    /// Summoning requirements: the card type's, then the card's own.
    pub fn requirement_ids(&self, card: &Card) -> Vec<String> {
        let mut out: Vec<String> = self
            .card_types
            .get(&card.card_type_id)
            .map(|(_, t)| t.requirement_ids.clone())
            .unwrap_or_default();
        for v in self.fields_of(card, FieldKind::Requirements) {
            for s in strings(v) {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        out
    }

    /// Zones a card may be played to; empty means any play-role zone.
    pub fn play_zones(&self, card: &Card) -> Vec<String> {
        let allowed = self
            .card_types
            .get(&card.card_type_id)
            .map(|(_, t)| t.restrictions.play_zones.clone())
            .unwrap_or_default();
        if !allowed.is_empty() {
            return allowed;
        }
        self.rules
            .zones
            .iter()
            .filter(|z| z.role == ZoneRole::Play)
            .map(|z| z.id.clone())
            .collect()
    }
}

/// A cost amount: a number, or X (as `x`).
pub(crate) fn amount(v: &Value, x: i64) -> Option<i64> {
    if is_x(v) {
        Some(x)
    } else {
        number(v)
    }
}

pub(crate) fn number(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64))
}

pub(crate) fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect(),
        _ => vec![],
    }
}

/// Match a `{...}` token against keyword names: the longest name that is
/// the whole token or followed by a space. Returns the keyword's index and
/// the rest of the token (its values, such as "2" in "Cheaper 2").
pub fn match_keyword_token<'a, 'n>(
    token: &'a str,
    names: impl Iterator<Item = &'n str>,
) -> Option<(usize, &'a str)> {
    let t = token.trim();
    let mut best: Option<(usize, usize)> = None;
    for (i, name) in names.enumerate() {
        let n = name.trim();
        if n.is_empty() || t.len() < n.len() || !t.is_char_boundary(n.len()) {
            continue;
        }
        let (head, rest) = t.split_at(n.len());
        if head.eq_ignore_ascii_case(n)
            && (rest.is_empty() || rest.starts_with(' '))
            && best.is_none_or(|(_, l)| n.len() > l)
        {
            best = Some((i, n.len()));
        }
    }
    best.map(|(i, l)| (i, t[l..].trim()))
}
