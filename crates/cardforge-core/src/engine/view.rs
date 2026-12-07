//! Per-player views of a match. This is the only form in which match state
//! leaves the engine for players: cards a viewer may not see are reduced to
//! counts, log entries about them lose the card's identity, and the random
//! generator's state is never included.

use super::def::GameDef;
use super::types::*;
use crate::setup::model::{Visibility, ZoneRole};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "player", rename_all = "camelCase")]
pub enum Viewer {
    /// A player sees public zones, their own owner-only zones, and counts.
    Player(usize),
    /// Developer testing sees every card, including hands and decks.
    Developer,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchView {
    pub viewer: Viewer,
    pub turn: u32,
    pub active_player: usize,
    pub first_player: usize,
    pub phase: PhaseView,
    pub status: Status,
    pub developer_mode: bool,
    pub players: Vec<PlayerView>,
    pub zones: Vec<ZoneView>,
    pub log: Vec<LogLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhaseView {
    pub id: String,
    pub name: String,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Amount {
    pub id: String,
    pub name: String,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    pub index: usize,
    pub resources: Vec<Amount>,
    pub pools: Vec<Amount>,
    pub outcome: Option<Outcome>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneView {
    pub zone: String,
    pub name: String,
    pub role: ZoneRole,
    pub owner: Option<usize>,
    pub visibility: Visibility,
    pub count: usize,
    /// `None` when the viewer may not see this zone's cards.
    pub cards: Option<Vec<CardView>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardView {
    pub instance: InstanceId,
    pub card_id: String,
    pub name: String,
    pub card_type_id: String,
    pub owner: usize,
    pub controller: usize,
    /// Current values: printed values with in-match changes applied.
    pub values: Map<String, Value>,
    /// Field keys whose value differs from the printed card.
    pub changed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub seq: u32,
    pub turn: u32,
    pub text: String,
    pub event: Event,
}

/// Whether `viewer` may see the cards in a zone.
pub fn can_see(def: &GameDef, zone: &ZoneState, viewer: Viewer, controller: Option<usize>) -> bool {
    let Viewer::Player(p) = viewer else { return true };
    match def.zone(&zone.zone_id).map(|z| z.visibility).unwrap_or(Visibility::Hidden) {
        Visibility::Public => true,
        Visibility::Owner => zone.owner.or(controller) == Some(p),
        Visibility::Hidden => false,
    }
}

fn can_see_ref(def: &GameDef, s: &MatchState, z: &ZoneRef, viewer: Viewer, controller: Option<usize>) -> bool {
    s.zones
        .iter()
        .find(|x| x.zone_id == z.zone && x.owner == z.owner)
        .is_some_and(|zone| can_see(def, zone, viewer, controller))
}

pub(crate) fn build(def: &GameDef, s: &MatchState, viewer: Viewer) -> MatchView {
    let phases = def.phase_ids();
    let phase_id = phases.get(s.phase).cloned().unwrap_or_default();
    let named = |m: &std::collections::BTreeMap<String, i64>, names: Vec<(String, String)>| -> Vec<Amount> {
        names.into_iter().map(|(id, name)| Amount { value: m.get(&id).copied().unwrap_or(0), id, name }).collect()
    };
    let resource_names: Vec<(String, String)> = def.resources.iter().map(|r| (r.id.clone(), r.name.clone())).collect();
    MatchView {
        viewer,
        turn: s.turn,
        active_player: s.active_player,
        first_player: s.first_player,
        phase: PhaseView { name: def.phase_name(&phase_id), id: phase_id, index: s.phase },
        status: s.status.clone(),
        developer_mode: s.developer_mode,
        players: s
            .players
            .iter()
            .map(|p| PlayerView {
                index: p.index,
                resources: named(&p.resources, resource_names.clone()),
                pools: named(&p.pools, def.elements.clone()),
                outcome: p.outcome.clone(),
            })
            .collect(),
        zones: s
            .zones
            .iter()
            .map(|z| {
                let rule = def.zone(&z.zone_id);
                let visible: Vec<CardView> = z
                    .cards
                    .iter()
                    .filter_map(|id| s.instances.get(id))
                    .filter(|i| can_see(def, z, viewer, Some(i.controller)))
                    .map(|i| card_view(def, i))
                    .collect();
                let all_visible = visible.len() == z.cards.len();
                ZoneView {
                    zone: z.zone_id.clone(),
                    name: def.zone_name(&z.zone_id),
                    role: rule.map(|r| r.role).unwrap_or_default(),
                    owner: z.owner,
                    visibility: rule.map(|r| r.visibility).unwrap_or(Visibility::Hidden),
                    count: z.cards.len(),
                    // A shared owner-only zone shows each viewer their own cards.
                    cards: if all_visible || !visible.is_empty() { Some(visible) } else { None },
                }
            })
            .collect(),
        log: s
            .log
            .iter()
            .map(|e| {
                let event = redact(def, s, &e.event, viewer);
                LogLine { seq: e.seq, turn: e.turn, text: describe(def, &event), event }
            })
            .collect(),
    }
}

fn card_view(def: &GameDef, i: &CardInstance) -> CardView {
    let card = def.cards.get(&i.card_id);
    let mut values = card.map(|c| c.values.clone()).unwrap_or_default();
    let mut changed = vec![];
    for (k, v) in &i.overrides {
        if values.get(k) != Some(v) {
            changed.push(k.clone());
        }
        values.insert(k.clone(), v.clone());
    }
    CardView {
        instance: i.id,
        card_id: i.card_id.clone(),
        name: card.map(|c| c.name.clone()).unwrap_or_default(),
        card_type_id: card.map(|c| c.card_type_id.clone()).unwrap_or_default(),
        owner: i.owner,
        controller: i.controller,
        values,
        changed,
    }
}

/// Remove card identities the viewer may not know.
fn redact(def: &GameDef, s: &MatchState, e: &Event, viewer: Viewer) -> Event {
    let controller = |id: &Option<InstanceId>| id.and_then(|i| s.instances.get(&i)).map(|i| i.controller);
    match e {
        Event::CardMoved { instance, card_id: _, from, to, cause } => {
            let c = controller(instance);
            if can_see_ref(def, s, from, viewer, c) || can_see_ref(def, s, to, viewer, c) {
                e.clone()
            } else {
                Event::CardMoved { instance: None, card_id: None, from: from.clone(), to: to.clone(), cause: *cause }
            }
        }
        Event::CardPlayed { instance, player, to, .. } => {
            if can_see_ref(def, s, to, viewer, controller(instance)) {
                e.clone()
            } else {
                Event::CardPlayed { instance: None, card_id: None, player: *player, to: to.clone() }
            }
        }
        Event::ValueChanged { instance, field, from, to, .. } => {
            let visible = instance
                .and_then(|i| s.instances.get(&i))
                .is_some_and(|i| can_see(def, &s.zones[i.zone], viewer, Some(i.controller)));
            if visible {
                e.clone()
            } else {
                Event::ValueChanged { instance: None, card_id: None, field: field.clone(), from: from.clone(), to: to.clone() }
            }
        }
        _ => e.clone(),
    }
}

fn player(p: usize) -> String {
    format!("Player {}", p + 1)
}

fn zone_words(def: &GameDef, z: &ZoneRef) -> String {
    match z.owner {
        Some(o) => format!("{}'s {}", player(o), def.zone_name(&z.zone)),
        None => def.zone_name(&z.zone),
    }
}

/// One log line in words.
pub fn describe(def: &GameDef, e: &Event) -> String {
    let card = |id: &Option<String>| id.as_deref().map(|c| def.card_name(c)).unwrap_or_else(|| "a card".into());
    match e {
        Event::MatchStarted { first_player } => format!("The match starts. {} goes first.", player(*first_player)),
        Event::TurnStarted { player: p, turn } => format!("Turn {turn}: {}.", player(*p)),
        Event::PhaseStarted { phase, .. } => format!("{} phase.", def.phase_name(phase)),
        Event::CardMoved { card_id, from, to, cause, .. } => match cause {
            MoveCause::Draw | MoveCause::Setup if from.zone == def.deck_zone => {
                format!("{} drew {}.", player(from.owner.unwrap_or(0)), card(card_id))
            }
            MoveCause::Play => format!("{} moved to {}.", card(card_id), zone_words(def, to)),
            MoveCause::Discard => format!("{} discarded {}.", player(from.owner.unwrap_or(0)), card(card_id)),
            MoveCause::StateCheck => format!("{} was moved to {} by a state check.", card(card_id), zone_words(def, to)),
            _ => format!("{} moved from {} to {}.", card(card_id), zone_words(def, from), zone_words(def, to)),
        },
        Event::CardPlayed { card_id, player: p, to, .. } => {
            format!("{} played {} to {}.", player(*p), card(card_id), def.zone_name(&to.zone))
        }
        Event::ResourceChanged { player: p, resource, from, to } => {
            format!("{}'s {} went from {from} to {to}.", player(*p), def.resource_name(resource))
        }
        Event::PoolChanged { player: p, element, from, to } => {
            format!("{}'s {} pool went from {from} to {to}.", player(*p), def.element_name(element))
        }
        Event::ValueChanged { card_id, field, from, to, .. } => {
            format!("{}'s {field} changed from {} to {}.", card(card_id), plain(from), plain(to))
        }
        Event::Shuffled { zone } => format!("{} was shuffled.", zone_words(def, zone)),
        Event::DrawFailed { player: p } => format!("{} could not draw: the {} is empty.", player(*p), def.zone_name(&def.deck_zone)),
        Event::Note { text } => text.clone(),
        Event::PlayerLost { player: p, reason } => format!("{} lost: {reason}.", player(*p)),
        Event::PlayerWon { player: p, reason } => format!("{} won: {reason}.", player(*p)),
        Event::MatchEnded { winners, .. } => match winners.as_slice() {
            [] => "The match ended with no winner.".into(),
            [w] => format!("The match is over. {} wins.", player(*w)),
            ws => format!("The match is over. Winners: {}.", ws.iter().map(|w| player(*w)).collect::<Vec<_>>().join(", ")),
        },
    }
}

fn plain(v: &Value) -> String {
    match v {
        Value::Null => "nothing".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
