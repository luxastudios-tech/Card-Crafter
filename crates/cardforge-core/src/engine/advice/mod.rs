//! The ability checker: reads the abilities of a game without playing it
//! and says what is probably a mistake. An ability that can never happen,
//! a target nothing matches, abilities that set each other off forever, and
//! a card text that disagrees with what the card does.
//!
//! Nothing here stops a save or a match. The checks only speak up when the
//! game's own cards and rules leave no other reading, so whatever a custom
//! effect might do counts as possible.

mod conditions;
mod loops;
mod text;

use super::def::GameDef;
use super::values;
use crate::setup::ability::*;
use crate::setup::cards;
use crate::setup::model::*;
use crate::setup::refs::State;
use conditions::Verdict;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FindingKind {
    /// It can never trigger, be used or apply.
    Never,
    /// It can never find a target.
    NoTarget,
    /// It can go on forever.
    Loop,
    /// The card's text says something else.
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceKind {
    Card,
    CardType,
    Keyword,
    State,
}

/// What an ability belongs to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub kind: PlaceKind,
    pub id: String,
    pub name: String,
    /// The other side of a double-sided card.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub kind: FindingKind,
    pub place: Place,
    /// Missing: about the card as a whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ability_id: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ability: String,
    pub message: String,
}

/// A card as it is being edited.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    /// Empty: a new card.
    #[serde(default)]
    pub id: String,
    pub card_type_id: String,
    pub name: String,
    pub values: Map<String, Value>,
}

/// The id of a draft that is not saved yet.
const NEW_CARD: &str = "new-card";

/// One side of a card, as the checks see it.
struct Face {
    id: String,
    /// The card it is a side of.
    card: String,
    back: bool,
    name: String,
    type_id: String,
    elements: Vec<String>,
    tags: Vec<String>,
    keywords: Vec<String>,
}

/// One ability and the sides that have it.
struct Unit {
    place: Place,
    ability: Ability,
    /// Positions in [`World::faces`].
    hosts: Vec<usize>,
}

impl Unit {
    /// A match-wide state's ability: "you" is whoever it happens to.
    fn global(&self) -> bool {
        self.place.kind == PlaceKind::State
    }

    fn finding(&self, kind: FindingKind, message: String) -> Finding {
        Finding {
            kind,
            place: self.place.clone(),
            ability_id: Some(self.ability.id.clone()),
            ability: self.ability.name.clone(),
            message,
        }
    }
}

/// Everything the game can do, gathered once.
struct World<'a> {
    state: &'a State,
    def: GameDef,
    faces: Vec<Face>,
    units: Vec<Unit>,
    /// Keywords effects give to cards.
    granted: HashSet<String>,
    /// Counters effects put on cards (lower case).
    counters: HashSet<String>,
    /// Some counter's name is only known in a match.
    any_counter: bool,
    /// Ids of the built-in effects in use.
    effects: HashSet<String>,
    /// Damage "dealt by" another card than the ability's own.
    dealt_by: bool,
    /// A custom effect is in use: it may do anything the checks look for.
    custom: bool,
}

/// Calls `f` for every step, also the ones inside others.
fn each_step<'s>(steps: &'s [Step], f: &mut impl FnMut(&'s Step)) {
    for s in steps {
        f(s);
        for l in s.inner() {
            each_step(l, f);
        }
    }
}

fn text_param<'v>(params: &'v Map<String, Value>, key: &str) -> Option<&'v str> {
    params.get(key)?.as_str().filter(|s| !s.is_empty())
}

/// A number written into the ability; none when it is worked out in a match.
fn literal(v: Option<&Value>) -> Option<i64> {
    v.and_then(super::def::number)
}

impl<'a> World<'a> {
    fn new(state: &'a State, def: GameDef) -> World<'a> {
        let mut w = World {
            state,
            faces: vec![],
            units: vec![],
            granted: HashSet::new(),
            counters: HashSet::new(),
            any_counter: false,
            effects: HashSet::new(),
            dealt_by: false,
            custom: false,
            def,
        };
        w.find_faces();
        w.find_units();
        for u in &w.units {
            each_step(&u.ability.steps, &mut |s| {
                let Step::Effect { effect, params, .. } = s else {
                    return;
                };
                if crate::effects::builtin(effect).is_none() {
                    w.custom = true;
                    return;
                }
                w.effects.insert(effect.clone());
                match effect.as_str() {
                    "cardforge.add-keyword" => {
                        w.granted
                            .extend(text_param(params, "keyword").map(String::from));
                    }
                    "cardforge.counter" if literal(params.get("amount")).is_none_or(|n| n > 0) => {
                        match text_param(params, "name") {
                            Some(n) => {
                                w.counters.insert(n.to_lowercase());
                            }
                            None => w.any_counter = true,
                        }
                    }
                    "cardforge.damage" => {
                        w.dealt_by |= text_param(params, "dealtBy").is_some_and(|r| r != REF_THIS);
                    }
                    _ => {}
                }
            });
        }
        w
    }

    fn find_faces(&mut self) {
        for c in self.def.cards.values() {
            let Some((_, ty)) = self.def.card_types.get(&c.card_type_id) else {
                continue;
            };
            let front = crate::setup::back::front_of(&c.id).map(String::from);
            let mut keywords = cards::keyword_ids(c, ty);
            keywords.extend(cards::text_keywords(self.state, c, ty));
            keywords.extend(ty.keywords.iter().filter_map(|k| {
                let id = k.as_str().or_else(|| k.get("id")?.as_str());
                id.map(String::from)
            }));
            self.faces.push(Face {
                back: front.is_some(),
                card: front.unwrap_or_else(|| c.id.clone()),
                id: c.id.clone(),
                name: c.name.clone(),
                type_id: c.card_type_id.clone(),
                elements: self.def.elements_of(c),
                tags: values::tags_of(&self.def, c)
                    .iter()
                    .map(|t| t.to_lowercase())
                    .collect(),
                keywords,
            });
        }
        // The cards come from a map: keep the answers in one order.
        self.faces
            .sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    }

    fn find_units(&mut self) {
        let mut units = vec![];
        for (i, f) in self.faces.iter().enumerate() {
            for a in self.def.card_abilities.get(&f.id).into_iter().flatten() {
                units.push(Unit {
                    place: Place {
                        kind: PlaceKind::Card,
                        id: f.card.clone(),
                        name: f.name.clone(),
                        back: f.back,
                    },
                    ability: a.clone(),
                    hosts: vec![i],
                });
            }
        }
        let mut add = |kind, id: &str, name: &str, list: &[Ability], hosts: Vec<usize>| {
            for a in list {
                units.push(Unit {
                    place: Place {
                        kind,
                        id: id.into(),
                        name: name.into(),
                        back: false,
                    },
                    ability: a.clone(),
                    hosts: hosts.clone(),
                });
            }
        };
        let faces = |fits: &dyn Fn(&Face) -> bool| -> Vec<usize> {
            let all = self.faces.iter().enumerate();
            all.filter(|(_, f)| fits(f)).map(|(i, _)| i).collect()
        };
        for (i, t) in &self.state.card_types {
            let hosts = faces(&|f| f.type_id == i.id);
            add(PlaceKind::CardType, &i.id, &i.name, &t.abilities, hosts);
        }
        for (i, k) in &self.state.keywords {
            let list = k.behavior.as_deref().unwrap_or_default();
            // Any card may be given it.
            let hosts = faces(&|f| f.keywords.contains(&i.id));
            add(PlaceKind::Keyword, &i.id, &i.name, list, hosts);
        }
        for d in &self.state.rules.states {
            let lists = std::iter::once(&d.abilities).chain(d.values.iter().map(|v| &v.abilities));
            for list in lists {
                add(PlaceKind::State, &d.id, &d.name, list, vec![]);
            }
        }
        self.units = units;
    }

    fn uses(&self, effect: &str) -> bool {
        self.custom || self.effects.contains(effect)
    }

    fn has_teams(&self) -> bool {
        self.def.rules.teams.is_some()
    }

    /// Why there is nobody a player setting can mean.
    fn nobody(&self, who: Owner) -> Option<String> {
        match who {
            Owner::Ally if !self.has_teams() => Some("this game has no teams".into()),
            Owner::Opponent if self.def.rules.players < 2 => {
                Some("this game has only one player".into())
            }
            _ => None,
        }
    }

    fn has_keyword(&self, f: &Face, keyword: &str) -> bool {
        self.custom || self.granted.contains(keyword) || f.keywords.iter().any(|k| k == keyword)
    }

    fn describe(&self, want: &Want) -> String {
        let mut parts = vec![];
        if let Some(id) = want.card {
            parts.push(format!("“{}”", self.def.card_name(id)));
        }
        if let Some(e) = want.element {
            parts.push(self.def.element_name(e));
        }
        if let Some(t) = want.card_type {
            parts.push(self.def.type_name(t));
        }
        if let Some(t) = want.tag {
            parts.push(format!("“{}”", t.trim()));
        }
        if let Some(k) = want.keyword {
            parts.push(format!("with {}", self.def.keyword_name(k)));
        }
        parts.join(" ")
    }

    /// The first thing asked for that this side of a card can never be.
    fn lacks(&self, f: &Face, want: &Want) -> Option<String> {
        let def = &self.def;
        if let Some(id) = want.card.filter(|id| f.card != **id && f.id != **id) {
            return Some(format!("isn't “{}”", def.card_name(id)));
        }
        if let Some(t) = want.card_type.filter(|t| f.type_id != **t) {
            return Some(format!("isn't a card of the type {}", def.type_name(t)));
        }
        if let Some(e) = want.element.filter(|e| !f.elements.contains(e)) {
            return Some(format!("doesn't have the element {}", def.element_name(e)));
        }
        if let Some(t) = want
            .tag
            .filter(|t| !f.tags.contains(&t.trim().to_lowercase()))
        {
            return Some(format!("doesn't have the tag “{}”", t.trim()));
        }
        if let Some(k) = want.keyword.filter(|k| !self.has_keyword(f, k)) {
            return Some(format!("never has {}", def.keyword_name(k)));
        }
        None
    }

    /// Why no card of the game is what is asked for.
    fn no_card(&self, want: &Want) -> Option<String> {
        if want.is_empty() || self.faces.iter().any(|f| self.lacks(f, want).is_none()) {
            return None;
        }
        Some(format!("no card in this game is {}", self.describe(want)))
    }

    /// Why a target filter matches nothing.
    fn no_match(&self, u: &Unit, filter: &CardFilter) -> Option<String> {
        if let Some(why) = self.nobody(filter.owner.into()) {
            return Some(why);
        }
        if let Some(b) = &self.def.rules.board {
            if let Some(l) = filter.lane.filter(|l| *l > b.columns) {
                return Some(format!("the board has no lane or column {l}"));
            }
        }
        let want = Want::of_filter(filter);
        if let Some(why) = self.no_card(&want) {
            return Some(why);
        }
        if filter.flipped == Some(true) && !self.faces.iter().any(|f| f.back) {
            return Some("no card in this game has another side".into());
        }
        let condition = filter.condition.as_deref()?;
        let mut why = None;
        for f in self.faces.iter().filter(|f| self.lacks(f, &want).is_none()) {
            match self.condition(condition, u, Some(f)) {
                Verdict::Never(w) => why = why.or(Some(w)),
                _ => return None,
            }
        }
        why
    }
}

/// What a filter asks of a card, as far as it is fixed before the match.
#[derive(Default)]
struct Want<'w> {
    card_type: Option<&'w String>,
    element: Option<&'w String>,
    keyword: Option<&'w String>,
    tag: Option<&'w String>,
    card: Option<&'w String>,
}

impl<'w> Want<'w> {
    fn is_empty(&self) -> bool {
        self.card_type.is_none()
            && self.element.is_none()
            && self.keyword.is_none()
            && self.tag.is_none()
            && self.card.is_none()
    }

    fn of_filter(f: &'w CardFilter) -> Want<'w> {
        Want {
            card_type: f.card_type_id.as_ref(),
            element: f.element_id.as_ref(),
            keyword: f.keyword_id.as_ref(),
            tag: f.tag.as_ref(),
            card: f.card_id.as_ref(),
        }
    }

    fn of_source(f: &'w SourceFilter) -> Want<'w> {
        Want {
            card_type: f.card_type_id.as_ref(),
            element: f.element_id.as_ref(),
            keyword: f.keyword_id.as_ref(),
            tag: f.tag.as_ref(),
            card: None,
        }
    }
}

impl World<'_> {
    fn faces_of<'s>(&'s self, u: &'s Unit) -> impl Iterator<Item = &'s Face> {
        u.hosts.iter().map(|i| &self.faces[*i])
    }

    /// Whether what `why` finds is true of every side that has the ability.
    fn every_host(&self, u: &Unit, why: impl Fn(&Face) -> Option<String>) -> Option<String> {
        let mut first = None;
        if u.place.kind == PlaceKind::Keyword && (self.custom || self.granted.contains(&u.place.id))
        {
            return None;
        }
        for f in self.faces_of(u) {
            first = Some(first.unwrap_or(why(f)?));
        }
        first
    }

    /// Whether some ability is an attack the rules allow.
    fn attacks_exist(&self) -> bool {
        self.def.rules.combat.system.is_some()
            || self
                .units
                .iter()
                .any(|u| u.ability.combat.is_some() && self.def.combat_allows(&u.ability))
    }

    fn blocks_exist(&self) -> bool {
        self.def.rules.combat.system.is_some()
            || (self.def.rules.combat.blocking
                && self
                    .units
                    .iter()
                    .any(|u| u.ability.targets.iter().any(|t| t.block)))
    }

    fn deals_damage(&self, f: usize) -> bool {
        self.custom
            || self.dealt_by
            || self.def.rules.combat.system.is_some()
            || self.units.iter().any(|u| {
                // A keyword can be given to any card.
                let has = u.hosts.contains(&f) || u.place.kind == PlaceKind::Keyword;
                has && {
                    let mut found = false;
                    each_step(&u.ability.steps, &mut |s| {
                        found |= matches!(s, Step::Effect { effect, .. } if effect == "cardforge.damage");
                    });
                    found
                }
            })
    }

    fn plays_face_down(&self) -> bool {
        let rules = &self.def.rules;
        let down = |p: &PlayFace| !p.is_up();
        rules.face_down.enabled
            && (self
                .state
                .card_types
                .iter()
                .any(|(_, t)| down(&t.play_face))
                || self
                    .state
                    .keywords
                    .iter()
                    .any(|(_, k)| k.play_face.as_ref().is_some_and(down)))
    }

    /// Why a trigger can never happen.
    fn never_happens(&self, u: &Unit) -> Option<String> {
        let rules = &self.def.rules;
        let t = &u.ability.trigger;
        if let Some(s) = t.source() {
            if matches!(s.who, SourceWho::Allies) && !self.has_teams() {
                return Some("this game has no teams".into());
            }
            let want = Want::of_source(s);
            let own = s.who == SourceWho::This && !u.global();
            let why = if own {
                self.every_host(u, |f| {
                    self.lacks(f, &want).map(|w| format!("this card {w}"))
                })
            } else {
                self.no_card(&want)
            };
            if why.is_some() {
                return why;
            }
        }
        let this = |t: &Trigger| t.source().is_some_and(|s| s.who == SourceWho::This);
        let some = |s: &str| Some(s.to_string());
        match t {
            Trigger::TurnStarts { whose }
            | Trigger::TurnEnds { whose }
            | Trigger::PhaseStarts { whose, .. } => self.nobody(*whose),
            Trigger::ResourceChanged { whose, resource_id } => {
                if !self.def.uses_resource(resource_id) {
                    return some("the game rules turn that resource off");
                }
                self.nobody(*whose)
            }
            Trigger::Bought { .. } if rules.markets.is_empty() => {
                some("this game has no market to buy from")
            }
            Trigger::MovedOnBoard { .. } if rules.board.is_none() => {
                some("this game has no lanes or grid")
            }
            Trigger::Attacks { .. } if !self.attacks_exist() => {
                some("no ability in this game is marked as an attack, and the combat system is off")
            }
            Trigger::Blocks { .. } | Trigger::Blocked { .. } if !self.blocks_exist() => {
                some("cards can't block in this game")
            }
            Trigger::Attacks { .. } | Trigger::Blocks { .. } | Trigger::Blocked { .. }
                if this(t) =>
            {
                let system = rules.combat.system.as_ref()?;
                if system.card_types.is_empty() {
                    return None;
                }
                self.every_host(u, |f| {
                    let name = self.def.type_name(&f.type_id);
                    (!system.card_types.contains(&f.type_id))
                        .then(|| format!("cards of the type {name} don't fight"))
                })
            }
            Trigger::TurnedFaceUp { .. }
                if !self.uses("cardforge.turn-face") && !self.plays_face_down() =>
            {
                some("nothing in this game is ever face down")
            }
            Trigger::Flipped { .. } if !self.uses("cardforge.flip") => {
                some("no ability in this game flips a card")
            }
            Trigger::Flipped { .. } if !self.faces.iter().any(|f| f.back) => {
                some("no card in this game has another side")
            }
            Trigger::Flipped { .. } if this(t) => self.every_host(u, |f| {
                let sides = self.faces.iter().filter(|x| x.card == f.card).count();
                (sides < 2).then(|| "this card has no other side".into())
            }),
            Trigger::Damaged { .. } | Trigger::DealsDamage { .. }
                if !self.uses("cardforge.damage") && rules.combat.system.is_none() =>
            {
                some("nothing in this game deals damage")
            }
            Trigger::DealsDamage { .. } if this(t) && !u.global() => {
                let quiet = !u.hosts.is_empty() && !u.hosts.iter().any(|f| self.deals_damage(*f));
                quiet.then(|| "this card never deals damage".into())
            }
            Trigger::CounterChanged { name, .. } if !name.is_empty() => {
                let made = self.custom
                    || self.any_counter
                    || self.counters.contains(&name.trim().to_lowercase());
                (!made).then(|| format!("no ability in this game puts “{name}” counters on a card"))
            }
            Trigger::StateChanged {
                state,
                value,
                reaches,
            } => {
                let d = super::states::find(&self.def, state)?;
                if !self.state_moves(state) {
                    return Some(format!("nothing in this game changes {}", d.name));
                }
                if let Some(v) = value.as_ref().filter(|v| !self.state_reaches(d, v)) {
                    return Some(self.never_becomes(d, v));
                }
                let (n, max) = ((*reaches)?, d.max?);
                (n > max).then(|| format!("{} never goes past {max}", d.name))
            }
            _ => None,
        }
    }

    fn never_becomes(&self, d: &crate::setup::states::MatchStateDef, value: &str) -> String {
        let name = d.values.iter().find(|v| v.id == value);
        let name = name.map(|v| v.name.as_str()).unwrap_or(value);
        format!("nothing in this game makes {} {name}", d.name)
    }

    /// Whether anything changes this state.
    fn state_moves(&self, id: &str) -> bool {
        self.state_changes(id, |_| true)
            || super::states::find(&self.def, id).is_some_and(|d| d.advance.is_some())
    }

    /// Whether a state can come to have this value.
    fn state_reaches(&self, d: &crate::setup::states::MatchStateDef, value: &str) -> bool {
        d.advance.is_some()
            || self.state_changes(&d.id, |c| match c {
                StateChange::Value { value: v } => v == value,
                _ => true,
            })
    }

    fn state_changes(&self, id: &str, fits: impl Fn(&StateChange) -> bool) -> bool {
        self.units.iter().any(|u| {
            let mut found = false;
            each_step(&u.ability.steps, &mut |s| {
                if let Step::SetState { state, change } = s {
                    found |= state == id && fits(change);
                }
            });
            found
        })
    }

    /// Why an activated ability's cost can never be paid.
    fn never_paid(&self, a: &Ability) -> Option<String> {
        for (id, n) in &a.cost.resources {
            let Some(r) = self.def.resource(id) else {
                continue;
            };
            if let Some(max) = r.data.max_value.filter(|m| n > m) {
                return Some(format!(
                    "it costs {n} {}, and a player can never have more than {max}",
                    r.name
                ));
            }
        }
        None
    }

    fn check_unit(&self, u: &Unit, out: &mut Vec<Finding>) {
        let a = &u.ability;
        let verb = match a.trigger {
            Trigger::Activated { .. } => "This can never be used",
            Trigger::Ongoing { .. } => "This never applies",
            _ => "This can never trigger",
        };
        let mut never = self.never_happens(u);
        if matches!(a.trigger, Trigger::Activated { .. }) {
            never = never.or_else(|| self.never_paid(a));
            if a.combat.is_some() && !self.def.combat_allows(a) {
                never = never.or(Some(
                    "the game rules don't allow this kind of attack".into(),
                ));
            }
        }
        if let (None, Some(c)) = (&never, &a.condition) {
            if let Verdict::Never(why) = self.condition(c, u, None) {
                never = Some(format!("its condition is never true, because {why}"));
            }
        }
        if let Some(why) = never {
            out.push(u.finding(FindingKind::Never, format!("{verb}: {why}.")));
            // What it would do no longer matters.
            return;
        }
        for t in &a.targets {
            let why = match t.kind {
                TargetKind::Card => self.no_match(u, &t.filter),
                TargetKind::Player => self.nobody(t.player.into()),
            };
            if let Some(why) = why {
                let message = format!("This never finds a target: {why}.");
                out.push(u.finding(FindingKind::NoTarget, message));
            }
        }
        self.check_branches(u, &a.steps, out);
    }

    /// "If" steps that never run.
    fn check_branches(&self, u: &Unit, steps: &[Step], out: &mut Vec<Finding>) {
        for s in steps {
            // What waits for later happens at another moment.
            if matches!(s, Step::Later { .. }) {
                continue;
            }
            if let Step::If {
                condition, then, ..
            } = s
            {
                if let (Verdict::Never(why), false) =
                    (self.condition(condition, u, None), then.is_empty())
                {
                    let message = format!(
                        "Part of this never happens: its “if” is never true, because {why}."
                    );
                    out.push(u.finding(FindingKind::Never, message));
                }
            }
            for l in s.inner() {
                self.check_branches(u, l, out);
            }
        }
    }
}

fn new_card(card_type_id: &str) -> Card {
    Card {
        id: NEW_CARD.into(),
        card_type_id: card_type_id.into(),
        name: String::new(),
        is_demo: false,
        values: Map::new(),
        parked: Map::new(),
        deleted_at: None,
        template_id: None,
        template_version: None,
        layout: Map::new(),
        created_at: String::new(),
        updated_at: String::new(),
    }
}

/// Read a card as it is being edited instead of as it is saved. Returns its
/// id.
pub(crate) fn put_draft(state: &mut State, d: Draft) -> String {
    let old = state.cards.iter().position(|c| c.id == d.id);
    let mut card = old
        .map(|i| state.cards.remove(i))
        .unwrap_or_else(|| new_card(&d.card_type_id));
    card.name = d.name;
    card.card_type_id = d.card_type_id;
    card.values = d.values;
    card.deleted_at = None;
    let id = card.id.clone();
    state.cards.push(card);
    id
}

/// Check every ability of a game. With a draft, that card is read as it is
/// being edited, and only what concerns it is returned.
pub fn check(mut state: State, draft: Option<Draft>) -> Vec<Finding> {
    let only = draft.map(|d| put_draft(&mut state, d));
    // Rules that can't run a match yet have nothing to check against.
    let Ok(def) = GameDef::from_state(&state) else {
        return vec![];
    };
    let w = World::new(&state, def);
    let mut out = vec![];
    let wanted = |p: &Place| {
        only.as_ref()
            .is_none_or(|id| p.kind == PlaceKind::Card && p.id == *id)
    };
    for u in w.units.iter().filter(|u| wanted(&u.place)) {
        w.check_unit(u, &mut out);
    }
    out.extend(w.loops().into_iter().filter(|f| wanted(&f.place)));
    for f in &w.faces {
        if only.as_ref().is_none_or(|id| f.card == *id) {
            w.check_text(f, &mut out);
        }
    }
    out
}
