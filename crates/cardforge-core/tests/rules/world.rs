//! A small two-player test game built through the same validation the
//! editor uses, and helpers to play it.
#![allow(dead_code)]

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct World {
    pub _dir: tempfile::TempDir,
    pub p: Project,
    pub mana: String,
    pub life: String,
    pub fire: String,
    pub water: String,
    pub earth: String,
    pub pay: String,
    pub cheaper: String,
    pub unit: String,
    pub spell: String,
}

pub fn item(p: &Project, kind: SetupKind, name: &str, data: Value) -> String {
    setup::save_item(
        p,
        kind,
        ItemInput {
            id: None,
            name: name.into(),
            data,
        },
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
    .id
}

pub fn unit_fields() -> Value {
    json!([
        {"id": "cost", "label": "Cost", "kind": "cost"},
        {"id": "health", "label": "Health", "kind": "number"},
        {"id": "power", "label": "Power", "kind": "number"},
        {"id": "level", "label": "Level", "kind": "number"},
        {"id": "element", "label": "Element", "kind": "element"},
        {"id": "kw", "label": "Keywords", "kind": "keywords"},
        {"id": "rules", "label": "Rules", "kind": "longText"},
        {"id": "ecost", "label": "Element cost", "kind": "elementCost"},
        {"id": "abilities", "label": "Abilities", "kind": "abilities"},
        {"id": "xv", "label": "X", "kind": "xValue"},
        {"id": "tags", "label": "Tags", "kind": "tags"}
    ])
}

impl World {
    pub fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Mechanics", "").unwrap();
        let rules: GameRules = serde_json::from_value(json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"}
            ],
            "phases": [{"id": "main", "name": "Main"}, {"id": "end", "name": "End"}],
            "setup": {"startingHand": 0},
            "stateChecks": [{"field": "health", "atOrBelow": 0, "moveTo": "grave"}]
        }))
        .unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let mana = item(
            &p,
            SetupKind::Resource,
            "Mana",
            json!({"color": "#3366ff", "startingValue": 10}),
        );
        let life = item(
            &p,
            SetupKind::Resource,
            "Life",
            json!({"color": "#ff3333", "startingValue": 20}),
        );
        let fire = item(&p, SetupKind::Element, "Fire", json!({"color": "#ff0000"}));
        let water = item(
            &p,
            SetupKind::Element,
            "Water",
            json!({"color": "#0000ff", "pool": {"emptyAtPhase": "main"}}),
        );
        let earth = item(
            &p,
            SetupKind::Element,
            "Earth",
            json!({"color": "#996633", "backingResourceId": mana}),
        );
        let pay = item(
            &p,
            SetupKind::Requirement,
            "Pay its cost",
            json!({"condition": {"type": "resourceCost", "resourceId": mana, "amount": null}}),
        );
        let cheaper = item(
            &p,
            SetupKind::Keyword,
            "Cheaper",
            json!({
                "parameters": [{"key": "amount", "label": "Amount", "kind": "number", "default": 1, "min": 0}],
                "behavior": [{
                    "id": "cheaper",
                    "trigger": {"event": "ongoing", "zone": "hand"},
                    "steps": [{"do": "effect", "effect": "cardforge.modify-cost", "params": {"amount": {"$param": "amount"}, "resource": mana}}]
                }]
            }),
        );
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({"fields": unit_fields(), "requirementIds": [pay], "restrictions": {"playZones": ["field"]}, "playFace": "choice"}),
        );
        let spell = item(
            &p,
            SetupKind::CardType,
            "Spell",
            json!({"fields": unit_fields(), "requirementIds": [pay], "restrictions": {"playZones": ["field"]}, "afterPlay": "grave"}),
        );
        World {
            _dir: dir,
            p,
            mana,
            life,
            fire,
            water,
            earth,
            pay,
            cheaper,
            unit,
            spell,
        }
    }

    pub fn card(&self, ty: &str, name: &str, values: Value) -> String {
        let values = values.as_object().cloned().unwrap_or_default();
        cards::save(
            &self.p,
            CardInput::values_only(None, ty.to_string(), name.into(), values),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .id
    }

    pub fn def(&self) -> Arc<GameDef> {
        let state = State::load(&self.p.db().conn()).unwrap();
        Arc::new(GameDef::from_state(&state).unwrap())
    }

    pub fn game(&self, a: &[(&str, usize)], b: &[(&str, usize)]) -> Game {
        let list = |d: &[(&str, usize)]| {
            d.iter()
                .flat_map(|(c, n)| vec![c.to_string(); *n])
                .collect::<Vec<_>>()
        };
        Game::new(
            self.def(),
            MatchSetup {
                secondary: vec![],
                format: None,
                seed: 3,
                decks: vec![list(a), list(b)],
                first_player: Some(0),
                developer_mode: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                board: None,
                background: Default::default(),
            },
        )
        .unwrap()
    }
}

pub fn zone<'a>(g: &'a Game, id: &str, owner: usize) -> &'a ZoneState {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner == Some(owner))
        .unwrap()
}

/// Move a copy of a card from the player's deck to a zone (developer command).
pub fn fetch(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
    let id = *zone(g, "deck", p)
        .cards
        .iter()
        .find(|i| g.state().instances[i].card_id == card)
        .expect("card in deck");
    g.apply(
        p,
        Command::MoveCard {
            instance: id,
            zone: to.into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    id
}

pub fn num(g: &Game, id: InstanceId, field: &str) -> i64 {
    values::number_value(g.def(), &g.state().instances[&id], field).unwrap()
}

pub fn res(g: &Game, p: usize, r: &str) -> i64 {
    g.state().players[p].resources[r]
}

pub fn pool(g: &Game, p: usize, e: &str) -> i64 {
    g.state().players[p].pools[e]
}

pub fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

pub fn notes(g: &Game) -> Vec<String> {
    g.state()
        .log
        .iter()
        .filter_map(|e| {
            if let Event::Note { text } = &e.event {
                Some(text.clone())
            } else {
                None
            }
        })
        .collect()
}

pub fn counter(g: &Game, id: InstanceId, name: &str) -> i64 {
    g.state().instances[&id]
        .counters
        .get(name)
        .copied()
        .unwrap_or(0)
}

pub fn activate(g: &mut Game, p: usize, id: InstanceId, ability: &str) {
    try_activate(g, p, id, ability).unwrap();
}

pub fn try_activate(
    g: &mut Game,
    p: usize,
    id: InstanceId,
    ability: &str,
) -> Result<Vec<Event>, EngineError> {
    g.apply(
        p,
        Command::Activate {
            instance: id,
            ability: ability.into(),
            payment: vec![],
            pool_payment: BTreeMap::new(),
            x: None,
        },
    )
}

/// Answer the pending choice with the option called `label`.
pub fn pick(g: &mut Game, label: &str) {
    let c = g.state().choice.clone().expect("a choice is pending");
    let i = c
        .labels
        .iter()
        .position(|l| l == label)
        .unwrap_or_else(|| panic!("no {label:?} in {:?}", c.labels));
    g.apply(c.player, Command::Choose { options: vec![i] })
        .unwrap();
}

/// Answer a target choice with these cards.
pub fn target(g: &mut Game, ids: &[InstanceId]) {
    let c = g.state().choice.clone().expect("a choice is pending");
    let options = ids
        .iter()
        .map(|id| {
            c.options
                .iter()
                .position(|o| *o == TargetValue::Card { instance: *id })
                .expect("the card is offered")
        })
        .collect();
    g.apply(c.player, Command::Choose { options }).unwrap();
}

/// End turns until it is the start of `turn`.
pub fn to_turn(g: &mut Game, turn: u32) {
    while g.state().turn < turn && g.state().choice.is_none() {
        let p = g.state().active_player;
        g.apply(p, Command::EndTurn).unwrap();
    }
}

/// The match replays to the same state, and survives being saved.
pub fn check_replay(g: &Game) {
    let again = Game::replay(Arc::new(g.def().clone()), g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
    let text = serde_json::to_string(g.state()).unwrap();
    let back: MatchState = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, g.state());
}

pub fn counts(name: &str, amount: Value) -> Value {
    json!({"do": "effect", "effect": "cardforge.counter", "params": {"name": name, "amount": amount}})
}

pub fn invalid(ability: Value, want: &str) {
    let a: Ability = serde_json::from_value(ability).unwrap();
    let e =
        cardforge_core::effects::validate_ability(&a, cardforge_core::effects::AbilityHome::Card)
            .unwrap_err();
    assert!(e.contains(want), "{e}");
}
