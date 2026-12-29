//! Cross-references between setup items, rules, cards and assets.
//!
//! [`collect`] lists every reference in a project. Everything that needs to
//! know "what points at what" (save checks, delete checks, usage lists, the
//! setup check) is built on it.

use super::model::*;
use super::{get_item, list_items, load_rules_row};
use crate::error::CoreResult;
use crate::fsutil::now_iso;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// What a reference points at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    Item(SetupKind, String),
    Zone(String),
    Phase(String),
    Asset(String),
    /// A match-wide state, and one of its values.
    State(String, Option<String>),
}

impl Target {
    /// Defined by the game rules, under a key.
    pub fn in_rules(&self) -> bool {
        matches!(self, Target::Zone(_) | Target::Phase(_) | Target::State(..))
    }
}

/// The thing holding a reference, described for people.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// "card", "cardType", "element", "resource", "keyword", "requirement", "rarity" or "rules".
    pub source_kind: String,
    pub source_id: String,
    pub source_name: String,
    /// Where inside the source, e.g. "field Element".
    pub detail: String,
    /// Blocking references prevent deleting the target. Soft ones are
    /// cleaned up automatically when it is deleted.
    pub blocking: bool,
}

impl Usage {
    pub fn is(&self, kind: SetupKind, id: &str) -> bool {
        self.source_kind == kind_code(kind) && self.source_id == id
    }

    pub fn source_label(&self) -> &'static str {
        match self.source_kind.as_str() {
            "card" => "Card",
            "cardType" => "Card type",
            "element" => "Element",
            "resource" => "Resource",
            "keyword" => "Keyword",
            "requirement" => "Summoning requirement",
            "rarity" => "Rarity",
            "template" => "Template",
            "visualEffect" => "Visual effect",
            "aiOpponent" => "Computer opponent",
            "cardSet" => "Set",
            "scenario" => "Scenario",
            "sharedAbility" => "Shared ability",
            _ => "Game rules",
        }
    }

    pub fn describe(&self) -> String {
        if self.source_kind == "rules" {
            format!("the game rules ({})", self.detail)
        } else {
            format!(
                "{} \"{}\" ({})",
                self.source_label().to_lowercase(),
                self.source_name,
                self.detail
            )
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ref {
    pub from: Usage,
    pub target: Target,
}

pub fn kind_code(kind: SetupKind) -> &'static str {
    match kind {
        SetupKind::CardType => "cardType",
        SetupKind::Element => "element",
        SetupKind::Resource => "resource",
        SetupKind::Keyword => "keyword",
        SetupKind::Requirement => "requirement",
        SetupKind::Rarity => "rarity",
        SetupKind::Template => "template",
        SetupKind::VisualEffect => "visualEffect",
        SetupKind::AiOpponent => "aiOpponent",
        SetupKind::CardSet => "cardSet",
        SetupKind::Scenario => "scenario",
    }
}

/// A parsed copy of a project's setup, rules, cards and asset ids.
#[derive(Debug, Default)]
pub struct State {
    pub card_types: Vec<(SetupItem, CardTypeData)>,
    pub elements: Vec<(SetupItem, ElementData)>,
    pub resources: Vec<(SetupItem, ResourceData)>,
    pub keywords: Vec<(SetupItem, KeywordData)>,
    pub requirements: Vec<(SetupItem, RequirementData)>,
    pub rarities: Vec<(SetupItem, RarityData)>,
    pub templates: Vec<(SetupItem, TemplateData)>,
    pub visual_effects: Vec<(SetupItem, VisualEffectData)>,
    pub ai_opponents: Vec<(SetupItem, AiOpponentData)>,
    pub card_sets: Vec<(SetupItem, CardSetData)>,
    pub scenarios: Vec<(SetupItem, ScenarioData)>,
    /// Published template versions: (template id, version, document).
    pub template_versions: Vec<(String, u32, TemplateData)>,
    pub rules: GameRules,
    pub cards: Vec<Card>,
    pub assets: HashSet<String>,
    /// Every deck of the project, in games that give decks as rewards.
    pub decks: Vec<crate::decks::Deck>,
    ids: HashMap<SetupKind, HashMap<String, String>>,
    /// Stored documents that could not be read.
    pub load_problems: Vec<super::Problem>,
}

fn parse<T: serde::de::DeserializeOwned>(
    items: Vec<SetupItem>,
    problems: &mut Vec<super::Problem>,
) -> Vec<(SetupItem, T)> {
    items
        .into_iter()
        .filter_map(|i| match serde_json::from_value::<T>(i.data.clone()) {
            Ok(d) => Some((i, d)),
            Err(e) => {
                problems.push(super::Problem {
                    source: format!("{} \"{}\"", i.kind.label(), i.name),
                    message: format!("its stored settings could not be read: {e}"),
                });
                None
            }
        })
        .collect()
}

impl State {
    /// Setup, rules and assets without cards: enough to validate a card.
    pub fn load_setup(conn: &Connection) -> CoreResult<State> {
        Self::load_inner(conn, false)
    }

    pub fn load(conn: &Connection) -> CoreResult<State> {
        Self::load_inner(conn, true)
    }

    fn load_inner(conn: &Connection, with_cards: bool) -> CoreResult<State> {
        let mut problems = vec![];
        let mut s = State {
            card_types: parse(list_items(conn, SetupKind::CardType)?, &mut problems),
            elements: parse(list_items(conn, SetupKind::Element)?, &mut problems),
            resources: parse(list_items(conn, SetupKind::Resource)?, &mut problems),
            keywords: parse(list_items(conn, SetupKind::Keyword)?, &mut problems),
            requirements: parse(list_items(conn, SetupKind::Requirement)?, &mut problems),
            rarities: parse(list_items(conn, SetupKind::Rarity)?, &mut problems),
            templates: parse(list_items(conn, SetupKind::Template)?, &mut problems),
            visual_effects: parse(list_items(conn, SetupKind::VisualEffect)?, &mut problems),
            ai_opponents: parse(list_items(conn, SetupKind::AiOpponent)?, &mut problems),
            card_sets: parse(list_items(conn, SetupKind::CardSet)?, &mut problems),
            scenarios: parse(list_items(conn, SetupKind::Scenario)?, &mut problems),
            template_versions: {
                let mut stmt = conn.prepare("SELECT template_id, version, data FROM template_versions ORDER BY template_id, version")?;
                let rows = stmt
                    .query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)? as u32,
                            r.get::<_, String>(2)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                rows.into_iter()
                    .filter_map(|(t, v, d)| serde_json::from_str(&d).ok().map(|d| (t, v, d)))
                    .collect()
            },
            rules: match load_rules_row(conn) {
                Ok(r) => r.unwrap_or_default(),
                Err(e) => {
                    problems.push(super::Problem {
                        source: "Game rules".into(),
                        message: e.to_string(),
                    });
                    GameRules::default()
                }
            },
            cards: if with_cards {
                super::cards::load_all(conn)?
            } else {
                vec![]
            },
            assets: {
                let mut stmt = conn.prepare("SELECT id FROM assets")?;
                let ids = stmt
                    .query_map([], |r| r.get::<_, String>(0))?
                    .collect::<Result<HashSet<_>, _>>()?;
                ids
            },
            decks: vec![],
            ids: HashMap::new(),
            load_problems: vec![],
        };
        if with_cards && !s.rules.given_decks().is_empty() {
            s.decks = crate::decks::list_on(conn)?;
        }
        // Items that failed to parse still exist; keep their ids resolvable.
        for kind in SetupKind::ALL {
            let all = list_items(conn, kind)?;
            s.ids
                .insert(kind, all.into_iter().map(|i| (i.id, i.name)).collect());
        }
        s.load_problems = problems;
        Ok(s)
    }

    pub fn exists(&self, kind: SetupKind, id: &str) -> bool {
        self.ids.get(&kind).is_some_and(|m| m.contains_key(id))
    }

    pub fn name_of(&self, kind: SetupKind, id: &str) -> Option<&str> {
        self.ids
            .get(&kind)
            .and_then(|m| m.get(id))
            .map(|s| s.as_str())
    }

    pub fn card_type(&self, id: &str) -> Option<&CardTypeData> {
        self.card_types
            .iter()
            .find(|(i, _)| i.id == id)
            .map(|(_, d)| d)
    }

    pub fn resolves(&self, t: &Target) -> bool {
        match t {
            Target::Item(k, id) => self.exists(*k, id),
            Target::Zone(z) => self.rules.zones.iter().any(|x| &x.id == z),
            Target::Phase(p) => self.rules.phases.iter().any(|x| &x.id == p),
            Target::Asset(a) => self.assets.contains(a),
            Target::State(id, value) => self
                .rules
                .states
                .iter()
                .any(|s| &s.id == id && value.as_ref().is_none_or(|v| s.position(v).is_some())),
        }
    }

    pub fn describe_missing(&self, t: &Target) -> String {
        match t {
            Target::Item(k, id) => format!("the {} it uses no longer exists ({id})", k.label()),
            Target::Zone(z) => format!("zone \"{z}\" is not defined in the game rules"),
            Target::Phase(p) => format!("phase \"{p}\" is not defined in the game rules"),
            Target::Asset(a) => format!("asset {a} is missing from the project"),
            Target::State(id, None) => {
                format!("match state \"{id}\" is not defined in the game rules")
            }
            Target::State(id, Some(v)) => {
                format!(
                    "match state \"{id}\" with the value \"{v}\" is not defined in the game rules"
                )
            }
        }
    }
}

fn usage(kind: &str, id: &str, name: &str, detail: impl Into<String>, blocking: bool) -> Usage {
    Usage {
        source_kind: kind.into(),
        source_id: id.into(),
        source_name: name.into(),
        detail: detail.into(),
        blocking,
    }
}

/// References held by one field value (image, element, keywords, rarity, cost).
/// Malformed values are ignored here; value validation reports them.
pub fn field_value_targets(field: &FieldDef, value: &serde_json::Value) -> Vec<Target> {
    use serde_json::Value;
    let strings = |v: &Value| -> Vec<String> {
        match v {
            Value::String(s) => vec![s.clone()],
            Value::Array(a) => a
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect(),
            _ => vec![],
        }
    };
    match field.kind {
        FieldKind::Image => strings(value).into_iter().map(Target::Asset).collect(),
        FieldKind::Element => strings(value)
            .into_iter()
            .map(|s| Target::Item(SetupKind::Element, s))
            .collect(),
        FieldKind::Keywords => keyword_entries(value)
            .into_iter()
            .map(|(s, _)| Target::Item(SetupKind::Keyword, s))
            .collect(),
        FieldKind::Rarity => strings(value)
            .into_iter()
            .map(|s| Target::Item(SetupKind::Rarity, s))
            .collect(),
        FieldKind::CardSet => strings(value)
            .into_iter()
            .map(|s| Target::Item(SetupKind::CardSet, s))
            .collect(),
        FieldKind::Requirements => strings(value)
            .into_iter()
            .map(|s| Target::Item(SetupKind::Requirement, s))
            .collect(),
        FieldKind::Cost => value
            .as_object()
            .map(|o| {
                o.keys()
                    .map(|k| Target::Item(SetupKind::Resource, k.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        FieldKind::ElementCost => value
            .as_object()
            .map(|o| {
                o.keys()
                    .filter(|k| k.as_str() != ANY_ELEMENT)
                    .map(|k| Target::Item(SetupKind::Element, k.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        FieldKind::XValue => {
            let Ok(rule) = serde_json::from_value::<XRule>(value.clone()) else {
                return vec![];
            };
            let mut out = vec![];
            if let Some(f) = &rule.filter {
                let mut found = vec![];
                crate::effects::filter_refs(f, "X", &mut found);
                out.extend(found.into_iter().map(|r| r.target));
            }
            if let Some(r) = rule.resource_id {
                out.push(Target::Item(SetupKind::Resource, r));
            }
            if let Some(e) = rule.element_id {
                out.push(Target::Item(SetupKind::Element, e));
            }
            out
        }
        _ => vec![],
    }
}

fn condition_refs(c: &Condition, from: &dyn Fn(&str) -> Usage, out: &mut Vec<Ref>) {
    let mut found = vec![];
    crate::effects::condition_refs(c, &mut found);
    out.extend(found.into_iter().map(|r| Ref {
        from: from(&r.detail),
        target: r.target,
    }));
}

fn abilities_refs(list: &[Ability], from: &dyn Fn(String) -> Usage, out: &mut Vec<Ref>) {
    for a in list {
        let name = if a.name.is_empty() {
            "an ability".to_string()
        } else {
            format!("ability {}", a.name)
        };
        for r in crate::effects::ability_refs(a) {
            out.push(Ref {
                from: from(format!("{name}, {}", r.detail)),
                target: r.target,
            });
        }
    }
}

fn payment_refs(p: &ElementPayment, from: &dyn Fn(&str) -> Usage, out: &mut Vec<Ref>) {
    let zones: Vec<&String> = match p {
        ElementPayment::Sacrifice {
            from_zone, to_zone, ..
        } => vec![from_zone, to_zone],
        ElementPayment::Attached {
            to_zone: Some(z), ..
        }
        | ElementPayment::CountOnly { zone: z } => vec![z],
        _ => vec![],
    };
    for z in zones {
        out.push(Ref {
            from: from("element payment"),
            target: Target::Zone(z.clone()),
        });
    }
}

/// Fonts and images a template uses.
fn template_asset_refs(d: &TemplateData, from: &dyn Fn(String) -> Usage, out: &mut Vec<Ref>) {
    for c in &d.components {
        if let Some(a) = &c.image_asset_id {
            out.push(Ref {
                from: from(format!("image of {}", c.name)),
                target: Target::Asset(a.clone()),
            });
        }
        if let Some(a) = &c.shape_asset_id {
            out.push(Ref {
                from: from(format!("shape of {}", c.name)),
                target: Target::Asset(a.clone()),
            });
        }
        if let Some(a) = &c.font.asset_id {
            out.push(Ref {
                from: from(format!("font of {}", c.name)),
                target: Target::Asset(a.clone()),
            });
        }
    }
}

/// References from the parts of the rules a format can replace: the opening,
/// the turn, the win conditions and the deck rules. `place` says whose they
/// are, for messages.
fn match_rules_refs(r: &GameRules, place: &str, out: &mut Vec<Ref>) {
    let u = |detail: String, blocks: bool| {
        usage(
            "rules",
            "rules",
            "Game rules",
            format!("{place}{detail}"),
            blocks,
        )
    };
    for w in &r.win_conditions {
        match w {
            WinCondition::ResourceAtOrBelow { resource_id, .. }
            | WinCondition::ResourceAtOrAbove { resource_id, .. } => out.push(Ref {
                from: u("win conditions".into(), true),
                target: Target::Item(SetupKind::Resource, resource_id.clone()),
            }),
            WinCondition::EmptyZoneDraw { zone } => out.push(Ref {
                from: u("win conditions".into(), true),
                target: Target::Zone(zone.clone()),
            }),
            WinCondition::Condition { condition, .. } => condition_refs(
                condition,
                &|detail| u(format!("win conditions, {detail}"), true),
                out,
            ),
            WinCondition::TurnLimit {
                resource_id: Some(id),
                ..
            } => out.push(Ref {
                from: u("turn limit".into(), true),
                target: Target::Item(SetupKind::Resource, id.clone()),
            }),
            WinCondition::Custom { .. } | WinCondition::TurnLimit { .. } => {}
        }
    }
    for id in r.setup.later_player_resources.keys() {
        out.push(Ref {
            from: u("starting bonus for later players".into(), true),
            target: Target::Item(SetupKind::Resource, id.clone()),
        });
    }
    for d in &r.setup.opening_deals {
        out.push(Ref {
            from: u("opening deals".into(), true),
            target: Target::Zone(d.zone.clone()),
        });
    }
    if !r.turn.draw_phase.is_empty() {
        out.push(Ref {
            from: u("draw phase".into(), true),
            target: Target::Phase(r.turn.draw_phase.clone()),
        });
    }
    for id in r.deck.max_copies_by_rarity.keys() {
        out.push(Ref {
            from: u("copy limits by rarity".into(), false),
            target: Target::Item(SetupKind::Rarity, id.clone()),
        });
    }
    for e in &r.deck.allowed_elements {
        out.push(Ref {
            from: u("elements allowed in decks".into(), true),
            target: Target::Item(SetupKind::Element, e.clone()),
        });
    }
    for d in &r.deck.custom {
        let detail = format!("deck rule \"{}\"", d.name);
        for (id, kind) in d.filters().flat_map(|f| {
            [
                (&f.card_type_id, SetupKind::CardType),
                (&f.element_id, SetupKind::Element),
                (&f.keyword_id, SetupKind::Keyword),
                (&f.rarity_id, SetupKind::Rarity),
            ]
        }) {
            if let Some(id) = id {
                out.push(Ref {
                    from: u(detail.clone(), true),
                    target: Target::Item(kind, id.clone()),
                });
            }
        }
    }
    if let Some(sd) = &r.deck.secondary {
        let detail = format!("{} deck rule", sd.label);
        for id in &sd.card_type_ids {
            out.push(Ref {
                from: u(detail.clone(), true),
                target: Target::Item(SetupKind::CardType, id.clone()),
            });
        }
        for d in &sd.custom {
            for (id, kind) in d.filters().flat_map(|f| {
                [
                    (&f.card_type_id, SetupKind::CardType),
                    (&f.element_id, SetupKind::Element),
                    (&f.keyword_id, SetupKind::Keyword),
                    (&f.rarity_id, SetupKind::Rarity),
                ]
            }) {
                if let Some(id) = id {
                    out.push(Ref {
                        from: u(detail.clone(), true),
                        target: Target::Item(kind, id.clone()),
                    });
                }
            }
        }
        out.push(Ref {
            from: u(detail, true),
            target: Target::Zone(sd.zone.clone()),
        });
    }
    if let Some(l) = &r.deck.leader {
        let detail = format!("{} rule", l.label);
        let e = &l.eligible;
        for (ids, kind) in [
            (&e.card_type_ids, SetupKind::CardType),
            (&e.rarity_ids, SetupKind::Rarity),
            (&l.always_allowed_elements, SetupKind::Element),
        ] {
            for id in ids {
                out.push(Ref {
                    from: u(detail.clone(), true),
                    target: Target::Item(kind, id.clone()),
                });
            }
        }
        if !l.start_zone.is_empty() {
            out.push(Ref {
                from: u(detail, true),
                target: Target::Zone(l.start_zone.clone()),
            });
        }
    }
}

/// Every reference in the project.
pub fn collect(s: &State) -> Vec<Ref> {
    let mut out = vec![];
    for (i, d) in &s.card_types {
        let u = |detail: String| usage("cardType", &i.id, &i.name, detail, true);
        for r in &d.requirement_ids {
            out.push(Ref {
                from: u("summoning requirements".into()),
                target: Target::Item(SetupKind::Requirement, r.clone()),
            });
        }
        for z in &d.restrictions.play_zones {
            out.push(Ref {
                from: u("play zones".into()),
                target: Target::Zone(z.clone()),
            });
        }
        if let Some(z) = &d.after_play {
            out.push(Ref {
                from: u("after play".into()),
                target: Target::Zone(z.clone()),
            });
        }
        if let Some(p) = &d.element_payment {
            payment_refs(p, &|x| u(x.into()), &mut out);
        }
        for f in &d.fields {
            if let Some(def) = &f.default {
                for t in field_value_targets(f, def) {
                    out.push(Ref {
                        from: u(format!("default of field {}", f.label)),
                        target: t,
                    });
                }
            }
        }
    }
    for (i, d) in &s.card_types {
        if let Some(t) = &d.template_id {
            out.push(Ref {
                from: usage("cardType", &i.id, &i.name, "default template", true),
                target: Target::Item(SetupKind::Template, t.clone()),
            });
        }
        if let Some(t) = &d.back_template_id {
            out.push(Ref {
                from: usage("cardType", &i.id, &i.name, "default back template", true),
                target: Target::Item(SetupKind::Template, t.clone()),
            });
        }
        // A type's own abilities naming the type itself (Units attacking
        // Units) do not stop it from being deleted.
        let mut own = vec![];
        abilities_refs(
            &d.abilities,
            &|detail| {
                usage(
                    "cardType",
                    &i.id,
                    &i.name,
                    format!("innate abilities, {detail}"),
                    true,
                )
            },
            &mut own,
        );
        let me = Target::Item(SetupKind::CardType, i.id.clone());
        out.extend(own.into_iter().filter(|r| r.target != me));
        for k in d.keywords.iter().flat_map(keyword_entries) {
            out.push(Ref {
                from: usage("cardType", &i.id, &i.name, "innate keywords", true),
                target: Target::Item(SetupKind::Keyword, k.0),
            });
        }
        for (what, slot) in d.visuals.slots() {
            if let Some(e) = &slot.effect {
                out.push(Ref {
                    from: usage(
                        "cardType",
                        &i.id,
                        &i.name,
                        format!("visual effect {what}"),
                        true,
                    ),
                    target: Target::Item(SetupKind::VisualEffect, e.clone()),
                });
            }
        }
    }
    for (i, d) in &s.ai_opponents {
        opponent_refs(i, d, &mut out);
    }
    for (i, d) in &s.scenarios {
        scenario_refs(i, d, &mut out);
    }
    for (i, d) in &s.visual_effects {
        for (n, l) in d.layers.iter().enumerate() {
            if let Some(a) = &l.image_asset_id {
                out.push(Ref {
                    from: usage(
                        "visualEffect",
                        &i.id,
                        &i.name,
                        format!("image of layer {}", n + 1),
                        true,
                    ),
                    target: Target::Asset(a.clone()),
                });
            }
        }
    }
    for (i, d) in &s.templates {
        template_asset_refs(
            d,
            &|detail| usage("template", &i.id, &i.name, detail, true),
            &mut out,
        );
    }
    for (t, v, d) in &s.template_versions {
        let name = s
            .name_of(SetupKind::Template, t)
            .unwrap_or("deleted template")
            .to_string();
        template_asset_refs(
            d,
            &|detail| usage("template", t, &name, format!("version {v}, {detail}"), true),
            &mut out,
        );
    }
    for (i, d) in &s.card_sets {
        if let Some(a) = &d.icon_asset_id {
            out.push(Ref {
                from: usage("cardSet", &i.id, &i.name, "symbol", true),
                target: Target::Asset(a.clone()),
            });
        }
    }
    for (i, d) in &s.elements {
        if let Some(a) = &d.icon_asset_id {
            out.push(Ref {
                from: usage("element", &i.id, &i.name, "icon", true),
                target: Target::Asset(a.clone()),
            });
        }
        if let Some(r) = &d.backing_resource_id {
            out.push(Ref {
                from: usage("element", &i.id, &i.name, "paid with resource", true),
                target: Target::Item(SetupKind::Resource, r.clone()),
            });
        }
        if !d.pool.empty_at_phase.is_empty() {
            out.push(Ref {
                from: usage("element", &i.id, &i.name, "pool empties in phase", true),
                target: Target::Phase(d.pool.empty_at_phase.clone()),
            });
        }
        for other in d.relations.keys() {
            out.push(Ref {
                from: usage("element", &i.id, &i.name, "element interactions", false),
                target: Target::Item(SetupKind::Element, other.clone()),
            });
        }
    }
    for (i, d) in &s.rarities {
        if let Some(a) = &d.icon_asset_id {
            out.push(Ref {
                from: usage("rarity", &i.id, &i.name, "icon", true),
                target: Target::Asset(a.clone()),
            });
        }
    }
    for (i, d) in &s.resources {
        if let Some(a) = &d.icon_asset_id {
            out.push(Ref {
                from: usage("resource", &i.id, &i.name, "icon", true),
                target: Target::Asset(a.clone()),
            });
        }
        if !d.generation.phase.is_empty() {
            out.push(Ref {
                from: usage("resource", &i.id, &i.name, "generation phase", true),
                target: Target::Phase(d.generation.phase.clone()),
            });
        }
    }
    for (i, d) in &s.requirements {
        let f = |detail: &str| usage("requirement", &i.id, &i.name, detail, true);
        condition_refs(&d.condition, &f, &mut out);
    }
    match_rules_refs(&s.rules, "", &mut out);
    for f in &s.rules.formats {
        // What a format does not change, the game's own rules already named.
        let own = f.own_parts();
        match_rules_refs(&own, &format!("{} format, ", f.name), &mut out);
    }
    payment_refs(
        &s.rules.element_payment,
        &|x| usage("rules", "rules", "Game rules", x, true),
        &mut out,
    );
    for (i, d) in &s.keywords {
        if let Some(b) = &d.behavior {
            abilities_refs(
                b,
                &|detail| {
                    usage(
                        "keyword",
                        &i.id,
                        &i.name,
                        format!("behavior, {detail}"),
                        true,
                    )
                },
                &mut out,
            );
        }
    }
    for a in &s.rules.shared_abilities {
        abilities_refs(
            std::slice::from_ref(a),
            &|detail| usage("sharedAbility", &a.id, &a.name, detail, true),
            &mut out,
        );
    }
    for d in &s.rules.states {
        for (place, list) in d.ability_lists() {
            abilities_refs(
                list,
                &|detail| {
                    usage(
                        "rules",
                        "rules",
                        "Game rules",
                        format!("{place}, {detail}"),
                        true,
                    )
                },
                &mut out,
            );
        }
    }
    for m in &s.rules.markets {
        let mut push = |detail: &str, target: Target| {
            out.push(Ref {
                from: usage(
                    "rules",
                    "rules",
                    "Game rules",
                    format!("market \"{}\", {detail}", m.name),
                    true,
                ),
                target,
            })
        };
        push("cards for sale", Target::Zone(m.row.clone()));
        push("common deck", Target::Zone(m.deck.clone()));
        if !m.to.is_empty() {
            push("where bought cards go", Target::Zone(m.to.clone()));
        }
        push(
            "price",
            Target::Item(SetupKind::Resource, m.resource.clone()),
        );
        for p in &m.phases {
            push("phase", Target::Phase(p.clone()));
        }
    }
    {
        let mut push = |detail: &str, target: Target| {
            out.push(Ref {
                from: usage("rules", "rules", "Game rules", detail, true),
                target,
            })
        };
        for r in s.rules.teams.iter().flat_map(|t| &t.shared) {
            push("teams", Target::Item(SetupKind::Resource, r.clone()));
        }
        if let Some(b) = &s.rules.board {
            push("board", Target::Zone(b.zone.clone()));
            for t in &b.card_types {
                push("board", Target::Item(SetupKind::CardType, t.clone()));
            }
        }
        if let Some(c) = &s.rules.combat.system {
            if !c.phase.is_empty() {
                push("combat phase", Target::Phase(c.phase.clone()));
            }
            for t in &c.card_types {
                push(
                    "cards that fight",
                    Target::Item(SetupKind::CardType, t.clone()),
                );
            }
            push(
                "what an attacked player loses",
                Target::Item(SetupKind::Resource, c.resource.clone()),
            );
        }
    }
    for pack in &s.rules.packs.packs {
        let detail = format!("card pack \"{}\"", pack.name);
        if let Some(set) = &pack.set_id {
            out.push(Ref {
                from: usage("rules", "rules", "Game rules", detail.clone(), true),
                target: Target::Item(SetupKind::CardSet, set.clone()),
            });
        }
        for (kind, id) in pack.filter.iter().flat_map(|f| f.setup_ids()) {
            out.push(Ref {
                from: usage("rules", "rules", "Game rules", detail.clone(), true),
                target: Target::Item(kind, id.to_string()),
            });
        }
        if let Some(a) = &pack.look.image_asset_id {
            out.push(Ref {
                from: usage("rules", "rules", "Game rules", detail.clone(), true),
                target: Target::Asset(a.clone()),
            });
        }
    }
    let money = &s.rules.packs.shop.currency;
    if let Some(a) = &money.icon_asset_id {
        out.push(Ref {
            from: usage(
                "rules",
                "rules",
                "Game rules",
                format!("currency \"{}\"", money.name),
                true,
            ),
            target: Target::Asset(a.clone()),
        });
    }
    for foil in &s.rules.packs.foils {
        if let Some(a) = &foil.look.texture_asset_id {
            out.push(Ref {
                from: usage(
                    "rules",
                    "rules",
                    "Game rules",
                    format!("foil \"{}\"", foil.name),
                    true,
                ),
                target: Target::Asset(a.clone()),
            });
        }
    }
    for pack in &s.rules.packs.packs {
        let detail = format!("card pack \"{}\"", pack.name);
        for r in pack
            .rarity_weights
            .keys()
            .chain(&pack.look.special_rarities)
            .chain(pack.guarantees.iter().flat_map(|g| &g.rarity_ids))
        {
            out.push(Ref {
                from: usage("rules", "rules", "Game rules", detail.clone(), false),
                target: Target::Item(SetupKind::Rarity, r.clone()),
            });
        }
    }
    for r in s.rules.packs.crafting.rarities.keys() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", "crafting", false),
            target: Target::Item(SetupKind::Rarity, r.clone()),
        });
    }
    for f in &s.rules.style.fonts {
        if let Some(a) = &f.asset_id {
            out.push(Ref {
                from: usage(
                    "rules",
                    "rules",
                    "Game rules",
                    format!("style font \"{}\"", f.name),
                    true,
                ),
                target: Target::Asset(a.clone()),
            });
        }
    }
    if let Some(a) = &s.rules.rulebook.look.cover_asset_id {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", "rulebook picture", true),
            target: Target::Asset(a.clone()),
        });
    }
    for (what, a) in s.rules.table.assets() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", what, true),
            target: Target::Asset(a.to_string()),
        });
    }
    for (what, a) in s.rules.front_end.assets() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", what, true),
            target: Target::Asset(a.to_string()),
        });
    }
    for (what, a) in s.rules.progression.assets() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", what, true),
            target: Target::Asset(a.to_string()),
        });
    }
    for g in s.rules.progression.goals() {
        for (kind, id) in g.setup_ids() {
            out.push(Ref {
                from: usage(
                    "rules",
                    "rules",
                    "Game rules",
                    format!("goal \"{}\"", g.name),
                    true,
                ),
                target: Target::Item(kind, id.to_string()),
            });
        }
    }
    for (what, a) in s.rules.campaigns.assets() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", what, true),
            target: Target::Asset(a.to_string()),
        });
    }
    for (what, kind, id) in s.rules.campaigns.setup_ids() {
        out.push(Ref {
            from: usage(
                "rules",
                "rules",
                "Game rules",
                what,
                // A plain opponent takes the place; a battle is not the same
                // without its board.
                kind != SetupKind::AiOpponent,
            ),
            target: Target::Item(kind, id.to_string()),
        });
    }
    for (what, a) in s.rules.live.assets() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", what, true),
            target: Target::Asset(a.to_string()),
        });
    }
    for (what, kind, id) in s.rules.live.setup_ids() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", what, true),
            target: Target::Item(kind, id.to_string()),
        });
    }
    for t in &s.rules.progression.tournaments {
        for (kind, id) in t.setup_ids() {
            out.push(Ref {
                from: usage(
                    "rules",
                    "rules",
                    "Game rules",
                    format!("tournament \"{}\"", t.name),
                    false,
                ),
                target: Target::Item(kind, id.to_string()),
            });
        }
    }
    for (what, a) in s.rules.sound.assets() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", what, true),
            target: Target::Asset(a.to_string()),
        });
    }
    for o in s.rules.front_end.opponents() {
        out.push(Ref {
            from: usage(
                "rules",
                "rules",
                "Game rules",
                "front end play button",
                false,
            ),
            target: Target::Item(SetupKind::AiOpponent, o.to_string()),
        });
    }
    for l in &s.rules.front_end.table_looks {
        for z in l.table.zones.keys() {
            out.push(Ref {
                from: usage(
                    "rules",
                    "rules",
                    "Game rules",
                    format!("table look \"{}\"", l.name),
                    false,
                ),
                target: Target::Zone(z.clone()),
            });
        }
    }
    for (z, zl) in &s.rules.table.zones {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", "table layout", false),
            target: Target::Zone(z.clone()),
        });
        if let Some(e) = zl.draw_effect.as_ref().and_then(|d| d.effect.as_ref()) {
            out.push(Ref {
                from: usage("rules", "rules", "Game rules", "table draw effect", false),
                target: Target::Item(SetupKind::VisualEffect, e.clone()),
            });
        }
    }
    for id in s.rules.table.amounts.keys() {
        // An element's pool, or a resource (also when neither exists, so a
        // missing one is reported).
        let kind = if s.elements.iter().any(|(i, _)| &i.id == id) {
            SetupKind::Element
        } else {
            SetupKind::Resource
        };
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", "table amount look", false),
            target: Target::Item(kind, id.clone()),
        });
    }
    for id in s.rules.resource_modes.keys() {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", "resource in matches", false),
            target: Target::Item(SetupKind::Resource, id.clone()),
        });
    }
    if !s.rules.colorless_pool.empty_at_phase.is_empty() {
        out.push(Ref {
            from: usage(
                "rules",
                "rules",
                "Game rules",
                "colorless pool empties in phase",
                true,
            ),
            target: Target::Phase(s.rules.colorless_pool.empty_at_phase.clone()),
        });
    }
    for c in &s.rules.state_checks {
        out.push(Ref {
            from: usage("rules", "rules", "Game rules", "state checks", true),
            target: Target::Zone(c.move_to.clone()),
        });
    }
    for c in &s.cards {
        let trash = if c.deleted_at.is_some() {
            ", in trash"
        } else {
            ""
        };
        out.push(Ref {
            from: usage("card", &c.id, &c.name, format!("card type{trash}"), true),
            target: Target::Item(SetupKind::CardType, c.card_type_id.clone()),
        });
        if let Some(t) = &c.template_id {
            out.push(Ref {
                from: usage("card", &c.id, &c.name, format!("template{trash}"), true),
                target: Target::Item(SetupKind::Template, t.clone()),
            });
        }
        if let Some(v) = c.values.get(CARD_VISUALS_KEY) {
            if let Ok(cv) = serde_json::from_value::<CardVisuals>(v.clone()) {
                for (what, slot) in cv.slots() {
                    if let Some(e) = &slot.effect {
                        out.push(Ref {
                            from: usage(
                                "card",
                                &c.id,
                                &c.name,
                                format!("visual effect {what}{trash}"),
                                true,
                            ),
                            target: Target::Item(SetupKind::VisualEffect, e.clone()),
                        });
                    }
                }
            }
        }
        if let Some(ls) = super::leader::of_values(&c.values) {
            for (kind, id, what) in ls.setup_refs() {
                out.push(Ref {
                    from: usage("card", &c.id, &c.name, format!("{what}{trash}"), true),
                    target: Target::Item(kind, id),
                });
            }
        }
        if let Some(t) = s.card_type(&c.card_type_id) {
            card_value_refs(
                t,
                &c.values,
                &|d| usage("card", &c.id, &c.name, format!("{d}{trash}"), true),
                &mut out,
            );
        }
        if let Some(b) = super::back::of_values(&c.values) {
            let back_usage = |d: String| {
                usage(
                    "card",
                    &c.id,
                    &c.name,
                    format!("back side {d}{trash}"),
                    true,
                )
            };
            if let Some(t) = &b.card_type_id {
                out.push(Ref {
                    from: back_usage("card type".into()),
                    target: Target::Item(SetupKind::CardType, t.clone()),
                });
            }
            if let Some(t) = &b.template_id {
                out.push(Ref {
                    from: back_usage("template".into()),
                    target: Target::Item(SetupKind::Template, t.clone()),
                });
            }
            if let Some(t) = s.card_type(b.type_id(&c.card_type_id)) {
                card_value_refs(t, &b.values, &back_usage, &mut out);
            }
        }
        for v in super::versions::of_values(&c.values) {
            let version_usage = |d: String| {
                usage(
                    "card",
                    &c.id,
                    &c.name,
                    format!("version \"{}\" {d}{trash}", v.name),
                    true,
                )
            };
            if let Some(t) = &v.template_id {
                out.push(Ref {
                    from: version_usage("template".into()),
                    target: Target::Item(SetupKind::Template, t.clone()),
                });
            }
            if let Some(t) = s.card_type(&c.card_type_id) {
                card_value_refs(t, &v.values, &version_usage, &mut out);
            }
        }
    }
    out
}

/// References from a card's field values (of card type `t`).
fn card_value_refs(
    t: &CardTypeData,
    values: &serde_json::Map<String, serde_json::Value>,
    from: &dyn Fn(String) -> Usage,
    out: &mut Vec<Ref>,
) {
    for layer in super::living::of_values(values)
        .values()
        .flat_map(|a| &a.layers)
    {
        out.push(Ref {
            from: from("living artwork".into()),
            target: Target::Asset(layer.asset_id.clone()),
        });
    }
    for f in &t.fields {
        if let Some(v) = values.get(&f.id) {
            for target in field_value_targets(f, v) {
                out.push(Ref {
                    from: from(format!("field {}", f.label)),
                    target,
                });
            }
            if f.kind == FieldKind::Abilities {
                if let Ok(list) = serde_json::from_value::<Vec<Ability>>(v.clone()) {
                    let label = f.label.clone();
                    abilities_refs(&list, &|detail| from(format!("{label}: {detail}")), out);
                }
            }
        }
    }
}

/// Every usage of `target`, one entry per (source, detail).
pub fn usages_of(s: &State, target: &Target) -> Vec<Usage> {
    let mut seen = HashSet::new();
    collect(s)
        .into_iter()
        .filter(|r| &r.target == target)
        .filter(|r| {
            seen.insert((
                r.from.source_kind.clone(),
                r.from.source_id.clone(),
                r.from.detail.clone(),
            ))
        })
        .map(|r| r.from)
        .collect()
}

/// Remove a soft reference (see [`Usage::blocking`]) to `target`.
pub fn remove_soft_reference(conn: &Connection, u: &Usage, target: &Target) -> CoreResult<()> {
    match (u.source_kind.as_str(), target) {
        ("element", Target::Item(SetupKind::Element, id)) => {
            if let Some(item) = get_item(conn, SetupKind::Element, &u.source_id)? {
                let mut d: ElementData = serde_json::from_value(item.data).unwrap_or_default();
                d.relations.remove(id);
                conn.execute(
                    "UPDATE elements SET data = ?2, updated_at = ?3 WHERE id = ?1",
                    params![
                        item.id,
                        serde_json::to_string(&d).unwrap_or_default(),
                        now_iso()
                    ],
                )?;
            }
        }
        ("rules", Target::Item(SetupKind::Resource | SetupKind::Element, id))
            if u.detail == "table amount look" =>
        {
            if let Some(mut rules) = load_rules_row(conn)? {
                rules.table.amounts.remove(id);
                conn.execute(
                    "UPDATE game_rules SET data = ?1, updated_at = ?2 WHERE id = 1",
                    params![serde_json::to_string(&rules).unwrap_or_default(), now_iso()],
                )?;
            }
        }
        ("rules", Target::Item(SetupKind::Resource, id)) if u.detail == "resource in matches" => {
            if let Some(mut rules) = load_rules_row(conn)? {
                rules.resource_modes.remove(id);
                conn.execute(
                    "UPDATE game_rules SET data = ?1, updated_at = ?2 WHERE id = 1",
                    params![serde_json::to_string(&rules).unwrap_or_default(), now_iso()],
                )?;
            }
        }
        ("rules", Target::Item(SetupKind::AiOpponent, id)) => {
            if let Some(mut rules) = load_rules_row(conn)? {
                super::ready::forget_opponent(&mut rules, id);
                conn.execute(
                    "UPDATE game_rules SET data = ?1, updated_at = ?2 WHERE id = 1",
                    params![serde_json::to_string(&rules).unwrap_or_default(), now_iso()],
                )?;
            }
        }
        ("rules", Target::Item(SetupKind::VisualEffect, id)) => {
            if let Some(mut rules) = load_rules_row(conn)? {
                for zl in rules.table.zones.values_mut() {
                    if zl.draw_effect.as_ref().and_then(|d| d.effect.as_ref()) == Some(id) {
                        zl.draw_effect = None;
                    }
                }
                conn.execute(
                    "UPDATE game_rules SET data = ?1, updated_at = ?2 WHERE id = 1",
                    params![serde_json::to_string(&rules).unwrap_or_default(), now_iso()],
                )?;
            }
        }
        ("rules", Target::Item(SetupKind::Rarity, id)) => {
            if let Some(mut rules) = load_rules_row(conn)? {
                rules.deck.max_copies_by_rarity.remove(id);
                rules.packs.forget_rarity(id);
                for d in rules.formats.iter_mut().filter_map(|f| f.deck.as_mut()) {
                    d.max_copies_by_rarity.remove(id);
                }
                conn.execute(
                    "UPDATE game_rules SET data = ?1, updated_at = ?2 WHERE id = 1",
                    params![serde_json::to_string(&rules).unwrap_or_default(), now_iso()],
                )?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// References from a computer opponent: the resources, zones, card types,
/// elements and keywords its goals, handicaps and card preferences name.
/// Cards and decks it names are not checked here (a missing one is skipped
/// when a match starts).
fn opponent_refs(i: &SetupItem, d: &AiOpponentData, out: &mut Vec<Ref>) {
    use super::opponents::{CardFilter, GoalKind, TalkTrigger};
    let u = |detail: &str| usage("aiOpponent", &i.id, &i.name, detail, true);
    let item = |k: SetupKind, id: &str| Target::Item(k, id.to_string());
    let filter = |f: &CardFilter, what: &str, out: &mut Vec<Ref>| {
        for t in &f.card_type_ids {
            out.push(Ref {
                from: u(what),
                target: item(SetupKind::CardType, t),
            });
        }
        for e in &f.element_ids {
            out.push(Ref {
                from: u(what),
                target: item(SetupKind::Element, e),
            });
        }
        for k in &f.keyword_ids {
            out.push(Ref {
                from: u(what),
                target: item(SetupKind::Keyword, k),
            });
        }
    };
    for g in &d.goals {
        match &g.kind {
            GoalKind::Reach { resource_id, .. }
            | GoalKind::KeepAbove { resource_id, .. }
            | GoalKind::KeepBelow { resource_id, .. }
            | GoalKind::Lead { resource_id, .. } => {
                out.push(Ref {
                    from: u("goals"),
                    target: item(SetupKind::Resource, resource_id),
                });
            }
            GoalKind::Control { zone_id, cards, .. } => {
                out.push(Ref {
                    from: u("goals"),
                    target: Target::Zone(zone_id.clone()),
                });
                filter(cards, "goals", out);
            }
            GoalKind::ZoneAtMost { zone_id, .. } => {
                out.push(Ref {
                    from: u("goals"),
                    target: Target::Zone(zone_id.clone()),
                });
            }
            GoalKind::Condition { condition } => {
                condition_refs(condition, &|x| u(&format!("goals, {x}")), out)
            }
        }
    }
    for g in &d.staged {
        out.push(Ref {
            from: u("staged goals"),
            target: item(SetupKind::Resource, &g.resource_id),
        });
    }
    let h = &d.handicap;
    for r in h.start.keys().chain(h.per_turn.keys()) {
        out.push(Ref {
            from: u("handicaps"),
            target: item(SetupKind::Resource, r),
        });
    }
    for e in h.start_pools.keys().chain(h.per_turn_pools.keys()) {
        out.push(Ref {
            from: u("handicaps"),
            target: item(SetupKind::Element, e),
        });
    }
    filter(&d.cards.favorite, "favorite cards", out);
    filter(&d.cards.avoid, "avoided cards", out);
    for t in &d.talk {
        match &t.when {
            TalkTrigger::CardPlayed { cards, .. } | TalkTrigger::CardDestroyed { cards, .. } => {
                filter(cards, "talk lines", out)
            }
            TalkTrigger::CardMoved { zone_id, cards, .. } => {
                out.push(Ref {
                    from: u("talk lines"),
                    target: Target::Zone(zone_id.clone()),
                });
                filter(cards, "talk lines", out);
            }
            TalkTrigger::StatCrosses { resource_id, .. } => {
                out.push(Ref {
                    from: u("talk lines"),
                    target: item(SetupKind::Resource, resource_id),
                });
            }
            _ => {}
        }
    }
    if let Some(b) = &d.boss {
        out.push(Ref {
            from: u("boss battle"),
            target: item(SetupKind::Resource, &b.resource),
        });
        for z in b.phases.iter().flat_map(|p| &p.summon) {
            if let Some(z) = &z.zone {
                out.push(Ref {
                    from: u("boss phases"),
                    target: Target::Zone(z.clone()),
                });
            }
        }
        for (place, list) in b.ability_lists() {
            abilities_refs(list, &|detail| u(&format!("{place}, {detail}")), out);
        }
    }
    if let Some(a) = &d.icon_asset_id {
        out.push(Ref {
            from: u("portrait"),
            target: Target::Asset(a.clone()),
        });
    }
}

/// References from a scenario: the zones, phase, resources and elements it
/// sets. A card or deck that is gone is reported by the setup check and
/// when a match starts.
fn scenario_refs(i: &SetupItem, d: &ScenarioData, out: &mut Vec<Ref>) {
    let mut add = |detail: &str, target: Target| {
        let r = Ref {
            from: usage("scenario", &i.id, &i.name, detail, true),
            target,
        };
        if !out.contains(&r) {
            out.push(r);
        }
    };
    if let Some(p) = &d.phase {
        add("starting phase", Target::Phase(p.clone()));
    }
    let zones: std::collections::BTreeSet<&String> = d.cards.iter().map(|c| &c.zone).collect();
    for z in zones {
        add("placed cards", Target::Zone(z.clone()));
    }
    for z in d.tutorial.iter().flat_map(|t| t.zones()) {
        add("tutorial steps", Target::Zone(z.clone()));
    }
    for p in &d.players {
        for r in p.resources.keys() {
            add(
                "player amounts",
                Target::Item(SetupKind::Resource, r.clone()),
            );
        }
        for e in p.pools.keys().filter(|e| e.as_str() != ANY_ELEMENT) {
            add(
                "player amounts",
                Target::Item(SetupKind::Element, e.clone()),
            );
        }
    }
}
