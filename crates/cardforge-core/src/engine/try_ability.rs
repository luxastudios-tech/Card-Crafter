//! Try one ability of a card on a pretend board, from the card editor.
//!
//! The ability runs as if what sets it off had just happened, on a board
//! with cards it can act on. Its choices come back to the person trying it:
//! each time, everything runs again from the start with the answers so far,
//! so nothing has to be kept in between.

use super::advice::{put_draft, Draft};
use super::conditions::{Ctx, Eval};
use super::def::GameDef;
use super::tryout::{self, BoardPicks};
use super::types::*;
use super::view::{self, MatchView, Viewer};
use super::{values, EngineError, Runner};
use crate::extensions::Registry;
use crate::setup::ability::*;
use crate::setup::model::*;
use crate::setup::refs::State;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a player has of each resource at least, so "you may pay" can be tried.
const TO_SPEND: i64 = 5;
/// The amount of damage "that much" means, and the X of a cost with X.
const PRETEND_AMOUNT: i64 = 2;
/// Cards put on the board for each target the ability asks for.
const FOR_TARGETS: usize = 2;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TryAbility {
    pub card: Draft,
    pub ability: String,
    /// The ability is on the card's other side.
    #[serde(default)]
    pub back: bool,
    #[serde(default)]
    pub seed: u64,
    /// The answers to the choices so far, as positions in their options.
    #[serde(default)]
    pub answers: Vec<Vec<usize>>,
    /// Run it even when its condition is not true on the board.
    #[serde(default)]
    pub anyway: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AbilityTrial {
    pub before: MatchView,
    /// The board afterwards. With a choice in it, the ability is waiting for
    /// an answer.
    pub after: MatchView,
    /// What happened in the match, in words.
    pub happened: Vec<String>,
    /// The condition is not true on this board, and why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
}

fn refused(text: &str) -> EngineError {
    EngineError::Setup(text.into())
}

/// Whether a card is what a filter asks for, as printed.
fn fits(state: &State, def: &GameDef, c: &Card, f: &CardFilter) -> bool {
    let keywords = || {
        let Some((_, ty)) = def.card_types.get(&c.card_type_id) else {
            return vec![];
        };
        let mut all = crate::setup::cards::keyword_ids(c, ty);
        all.extend(crate::setup::cards::text_keywords(state, c, ty));
        all.extend(
            ty.keywords
                .iter()
                .flat_map(|k| Some(k.as_str().or_else(|| k.get("id")?.as_str())?.to_string())),
        );
        all
    };
    f.card_id.as_ref().is_none_or(|id| c.id == *id)
        && f.card_type_id.as_ref().is_none_or(|t| c.card_type_id == *t)
        && f.element_id
            .as_ref()
            .is_none_or(|e| def.elements_of(c).contains(e))
        && f.tag.as_ref().is_none_or(|t| {
            let tags = values::tags_of(def, c);
            tags.iter().any(|x| x.eq_ignore_ascii_case(t.trim()))
        })
        && f.keyword_id.as_ref().is_none_or(|k| keywords().contains(k))
        && f.field.as_ref().is_none_or(|t| {
            let n = c.values.get(&t.field).and_then(super::def::number);
            n.is_some_and(|n| super::conditions::compare(n, t.comparison, t.value))
        })
}

/// The number fields an ability's steps name, in any effect's settings.
fn fields_of(a: &Ability) -> Vec<String> {
    fn read(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(o) => {
                if let Some(f) = o.get("field").and_then(|f| f.as_str()) {
                    out.push(f.to_string());
                }
                o.values().for_each(|v| read(v, out));
            }
            serde_json::Value::Array(l) => l.iter().for_each(|v| read(v, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    read(
        &serde_json::to_value(&a.steps).unwrap_or_default(),
        &mut out,
    );
    out
}

/// Everything a trial needs on the table.
struct Table<'a> {
    state: &'a State,
    def: &'a GameDef,
    this: &'a Card,
    /// The card values the ability reads or changes.
    fields: Vec<String>,
}

impl Table<'_> {
    /// Cards that fit: first those with the values the ability is about, and
    /// other cards before the tried one.
    fn cards(&self, f: &CardFilter) -> Vec<&Card> {
        let mut all: Vec<&Card> = tryout::sorted(self.def)
            .into_iter()
            .filter(|c| fits(self.state, self.def, c, f))
            .collect();
        let missing = |c: &Card| {
            let has = |f: &String| c.values.get(f).and_then(super::def::number).is_some();
            !self.fields.iter().all(has)
        };
        all.sort_by_cached_key(|c| (c.id == self.this.id, missing(c)));
        all
    }

    /// Put cards where the ability looks for them.
    fn lay_out(&self, s: &mut MatchState, a: &Ability) {
        let specs = a.targets.iter().filter(|t| t.kind == TargetKind::Card);
        for t in specs {
            let sides: &[usize] = match t.filter.owner {
                FilterOwner::Mine | FilterOwner::Team | FilterOwner::Ally => &[0],
                FilterOwner::Opponent => &[1],
                FilterOwner::Any => &[1, 0],
            };
            let players = s.players.len();
            for p in sides.iter().filter(|p| **p < players) {
                for c in self.cards(&t.filter).into_iter().take(FOR_TARGETS) {
                    let zone = match &t.filter.zone {
                        Some(z) => Some(z.clone()),
                        None => tryout::place(self.def, c),
                    };
                    let Some(zone) = zone else { continue };
                    self.put(s, c, *p, &zone);
                }
            }
        }
        if let Some(f) = a.trigger.source().filter(|f| f.who != SourceWho::This) {
            let filter = CardFilter {
                card_type_id: f.card_type_id.clone(),
                element_id: f.element_id.clone(),
                keyword_id: f.keyword_id.clone(),
                tag: f.tag.clone(),
                ..Default::default()
            };
            let p = usize::from(f.who == SourceWho::Opponents).min(s.players.len() - 1);
            let found = self.cards(&filter).into_iter().next();
            if let Some((c, z)) = found.and_then(|c| Some((c, tryout::place(self.def, c)?))) {
                self.put(s, c, p, &z);
            }
        }
    }

    /// One more copy, unless enough are there or the zone is full.
    fn put(&self, s: &mut MatchState, c: &Card, player: usize, zone: &str) {
        let Some(z) = tryout::zone_of(s, zone, player) else {
            return;
        };
        let there = s.zones[z]
            .cards
            .iter()
            .any(|i| s.instances[i].card_id == c.id && c.id != self.this.id);
        let max = self.def.zone(zone).and_then(|z| z.max_cards);
        let full = max.is_some_and(|m| s.zones[z].cards.len() >= m as usize);
        if !there && !full {
            tryout::add(s, c, player, zone);
        }
    }
}

/// Where the card has to be for the ability to work.
fn home(def: &GameDef, card: &Card, a: &Ability) -> Option<String> {
    let named = match &a.trigger {
        Trigger::Activated { zone, .. } | Trigger::Ongoing { zone } => zone.clone(),
        _ => a.works_in.clone(),
    };
    let zones = def.rules.zones.iter();
    let mut in_play = zones.filter(|z| z.role == ZoneRole::Play);
    named
        .or_else(|| tryout::place(def, card))
        .or_else(|| in_play.next().map(|z| z.id.clone()))
}

fn build(state: &State, scripts: &Registry) -> Result<GameDef, EngineError> {
    let mut def = GameDef::from_state(state)?.with_scripts(scripts);
    // Nobody is there to respond, and nobody runs out of time.
    def.rules.turn.responses = Default::default();
    def.rules.turn.order_triggers = false;
    Ok(def)
}

/// Run an ability on a pretend board.
pub fn try_ability(
    mut state: State,
    scripts: &Registry,
    ask: TryAbility,
) -> Result<AbilityTrial, EngineError> {
    let front = put_draft(&mut state, ask.card);
    let id = if ask.back {
        crate::setup::back::back_id(&front)
    } else {
        front
    };
    let def = Arc::new(build(&state, scripts)?);
    let card = def
        .cards
        .get(&id)
        .ok_or_else(|| refused("this side of the card has no abilities"))?;
    let ability = def
        .card_abilities
        .get(&id)
        .and_then(|l| l.iter().find(|a| a.id == ask.ability))
        .ok_or_else(|| refused("finish the ability first: a part of it can't be read yet"))?
        .clone();
    let zone = home(&def, card, &ability)
        .ok_or_else(|| refused("the game rules need a zone for cards in play"))?;

    let mut game = tryout::board(&def, &BoardPicks::default(), ask.seed)?;
    // One copy of the tried card is easier to follow than several.
    let copies: Vec<InstanceId> = (0..game.state.players.len())
        .flat_map(|p| tryout::in_play(&def, &game.state, p))
        .filter(|i| game.state.instances[i].card_id == id)
        .collect();
    for i in copies {
        game.state.instances.remove(&i);
        for z in &mut game.state.zones {
            z.cards.retain(|c| *c != i);
        }
    }
    let this = tryout::add(&mut game.state, card, 0, &zone)
        .ok_or_else(|| refused("the ability works in a zone this game doesn't have"))?;
    let table = Table {
        state: &state,
        def: &def,
        this: card,
        fields: fields_of(&ability),
    };
    table.lay_out(&mut game.state, &ability);
    for r in &def.resources {
        let most = r.data.max_value.unwrap_or(TO_SPEND).min(TO_SPEND);
        if let Some(n) = game.state.players[0].resources.get_mut(&r.id) {
            *n = (*n).max(most);
        }
    }

    // An ongoing ability is always on: compare with a board without it.
    let ongoing = matches!(ability.trigger, Trigger::Ongoing { .. });
    let mut without = GameDef::clone(&def);
    if ongoing {
        if let Some(l) = without.card_abilities.get_mut(&id) {
            l.retain(|a| a.id != ability.id);
        }
    }
    let mut r = Runner::new(&without, game.state.clone());
    r.after_action();
    // Laying the board out is not part of what happens.
    let mut start = r.s;
    start.log.clear();
    start.scanned = 0;
    let before = view::build(&def, &start, Viewer::Developer);

    let mut r = Runner::new(&def, start);
    let mut blocked = None;
    if ongoing {
        r.after_action();
    } else {
        let entry = entry(&mut r, this, &ability);
        blocked = why_not(&r, &entry).filter(|_| !ask.anyway);
        if blocked.is_none() {
            if let (Trigger::Played { source }, Some(zone)) =
                (&ability.trigger, def.after_play(card))
            {
                if source.who == SourceWho::This {
                    // A one-time card leaves once this is done.
                    let mut leave = entry.clone();
                    leave.id = r.next_entry_id();
                    leave.ability.steps.clear();
                    leave.ability.targets.clear();
                    leave.after_play = Some(zone);
                    r.s.stack.push(leave);
                }
            }
            r.s.building = Some(entry);
            r.after_action();
            for picks in &ask.answers {
                let Some(player) = r.s.choice.as_ref().map(|c| c.player) else {
                    break;
                };
                r.choose(player, picks)?;
                r.after_action();
            }
        }
    }
    let after = view::build(&def, &r.s, Viewer::Developer);
    Ok(AbilityTrial {
        happened: after.log.iter().map(|l| l.text.clone()).collect(),
        before,
        after,
        blocked,
    })
}

/// Why the ability's condition is not true, in the game's words.
fn why_not(r: &Runner, e: &StackEntry) -> Option<String> {
    let c = e.ability.condition.as_ref()?;
    let eval = Eval {
        def: r.def,
        s: &r.s,
        ctx: Ctx {
            controller: e.controller,
            this: e.source,
            trigger: e.trigger_card,
            ..Default::default()
        },
        lua: Some(&r.lua),
    };
    let (mut pay, mut fails, mut notes) = (BTreeMap::new(), vec![], vec![]);
    if eval.eval(c, &mut pay, &mut fails, &mut notes) {
        return None;
    }
    Some(if fails.is_empty() {
        "its condition isn't true".into()
    } else {
        fails.join("; ")
    })
}

/// The ability as if it had just been set off.
fn entry(r: &mut Runner, this: InstanceId, a: &Ability) -> StackEntry {
    let players = r.s.players.len();
    let other = 1.min(players - 1);
    // The card the event is about: one that fits, when the board has it.
    let trigger_card = match a.trigger.source() {
        Some(f) if f.who == SourceWho::This => match a.trigger {
            // These are about the card on the other end.
            Trigger::DealsDamage { .. }
            | Trigger::Damaged { .. }
            | Trigger::Attacks { .. }
            | Trigger::Blocks { .. }
            | Trigger::Blocked { .. } => tryout::in_play(r.def, &r.s, other).first().copied(),
            _ => Some(this),
        },
        Some(f) => {
            let holder = r.s.instances.get(&this).cloned();
            let mut all: Vec<InstanceId> = [other, 0]
                .iter()
                .flat_map(|p| tryout::in_play(r.def, &r.s, *p))
                .collect();
            all.retain(|i| *i != this);
            all.push(this);
            all.into_iter()
                .find(|i| holder.as_ref().is_some_and(|h| r.source_matches(h, f, *i)))
        }
        None => None,
    };
    let whose = match &a.trigger {
        Trigger::TurnStarts { whose }
        | Trigger::TurnEnds { whose }
        | Trigger::PhaseStarts { whose, .. }
        | Trigger::ResourceChanged { whose, .. } => *whose,
        _ => Owner::Mine,
    };
    let trigger_player = match trigger_card.and_then(|c| r.s.instances.get(&c)) {
        Some(c) => c.controller,
        None if whose == Owner::Opponent => other,
        None => 0,
    };
    let hurts = matches!(
        a.trigger,
        Trigger::DealsDamage { .. } | Trigger::Damaged { .. }
    );
    let mut decisions = BTreeMap::new();
    if let Some(x) = &a.cost.x {
        let x = PRETEND_AMOUNT
            .max(x.min.unwrap_or(0))
            .min(x.max.unwrap_or(i64::MAX));
        decisions.insert(X_DECISION.to_string(), x.max(0) as usize);
    }
    StackEntry {
        id: r.next_entry_id(),
        controller: 0,
        source: Some(this),
        origin: AbilityOrigin::Card,
        ability: a.clone(),
        params: Default::default(),
        trigger_card,
        trigger_player: Some(trigger_player),
        trigger_amount: hurts.then_some(PRETEND_AMOUNT),
        targets: BTreeMap::new(),
        after_play: None,
        decisions,
        responds_to: None,
        answered: false,
        results: BTreeMap::new(),
        secrets: BTreeMap::new(),
    }
}
