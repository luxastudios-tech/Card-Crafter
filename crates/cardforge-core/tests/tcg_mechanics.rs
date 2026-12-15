#![allow(dead_code)]
//! Core card game mechanics added for games that mix styles: protection,
//! looking at and searching zones, playing from other zones, replacement
//! effects and more. Builds a small test game through the same validation
//! the editor uses.

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};

use std::sync::Arc;

struct World {
    _dir: tempfile::TempDir,
    p: Project,
    mana: String,
    life: String,
    fire: String,
    water: String,
    earth: String,
    pay: String,
    cheaper: String,
    unit: String,
    spell: String,
}

fn item(p: &Project, kind: SetupKind, name: &str, data: Value) -> String {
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

fn unit_fields() -> Value {
    json!([
        {"id": "cost", "label": "Cost", "kind": "cost"},
        {"id": "health", "label": "Health", "kind": "number"},
        {"id": "power", "label": "Power", "kind": "number"},
        {"id": "level", "label": "Level", "kind": "number"},
        {"id": "element", "label": "Element", "kind": "element"},
        {"id": "kw", "label": "Keywords", "kind": "keywords"},
        {"id": "rules", "label": "Rules", "kind": "longText"},
        {"id": "ecost", "label": "Element cost", "kind": "elementCost"},
        {"id": "abilities", "label": "Abilities", "kind": "abilities"}
    ])
}

impl World {
    fn new() -> World {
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

    fn card(&self, ty: &str, name: &str, values: Value) -> String {
        let values = values.as_object().cloned().unwrap_or_default();
        cards::save(
            &self.p,
            CardInput::values_only(None, ty.to_string(), name.into(), values),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .id
    }

    fn def(&self) -> Arc<GameDef> {
        let state = State::load(&self.p.db().conn()).unwrap();
        Arc::new(GameDef::from_state(&state).unwrap())
    }

    fn game(&self, a: &[(&str, usize)], b: &[(&str, usize)]) -> Game {
        let list = |d: &[(&str, usize)]| {
            d.iter()
                .flat_map(|(c, n)| vec![c.to_string(); *n])
                .collect::<Vec<_>>()
        };
        Game::new(
            self.def(),
            MatchSetup {
                seed: 3,
                decks: vec![list(a), list(b)],
                first_player: Some(0),
                developer_mode: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
            },
        )
        .unwrap()
    }
}

fn zone<'a>(g: &'a Game, id: &str, owner: usize) -> &'a ZoneState {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner == Some(owner))
        .unwrap()
}

/// Move a copy of a card from the player's deck to a zone (developer command).
fn fetch(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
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

fn num(g: &Game, id: InstanceId, field: &str) -> i64 {
    values::number_value(g.def(), &g.state().instances[&id], field).unwrap()
}

fn res(g: &Game, p: usize, r: &str) -> i64 {
    g.state().players[p].resources[r]
}

fn pool(g: &Game, p: usize, e: &str) -> i64 {
    g.state().players[p].pools[e]
}

fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

fn notes(g: &Game) -> Vec<String> {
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

fn ability_card(w: &World, ty: &str, name: &str, values: Value, abilities: Value) -> String {
    let mut v = values.as_object().cloned().unwrap_or_default();
    v.insert("abilities".into(), abilities);
    w.card(ty, name, Value::Object(v))
}

fn protect(kind: &str, extra: Value) -> Value {
    let mut params = json!({"protection": kind});
    for (k, v) in extra.as_object().unwrap() {
        params[k] = v.clone();
    }
    json!([{"id": "shield", "name": "Shield", "trigger": {"event": "ongoing"},
        "steps": [{"do": "effect", "effect": "cardforge.protect", "params": params}]}])
}

#[test]
fn untargetable_cards_cannot_be_chosen_by_opponents() {
    let w = World::new();
    let zap = zap(&w, 3);
    let ghost = ability_card(
        &w,
        &w.unit,
        "Ghost",
        json!({"health": 2}),
        protect("untargetable", json!({})),
    );
    let mut g = w.game(&[(&zap, 2)], &[(&ghost, 1), (&zap, 1)]);
    let gh = fetch(&mut g, 1, &ghost, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    // No enemy unit can be targeted, so nothing is chosen and the ghost lives.
    assert!(g.view(Viewer::Player(0)).unwrap().choice.is_none());
    assert_eq!(num(&g, gh, "health"), 2);
    // Its own controller may still target it.
    let own = fetch(&mut g, 1, &zap, "hand");
    let _ = own;
    let mine = w.card(
        &w.spell,
        "Self zap",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "z", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "field": "health"}, "target": "v"}]
        }]}),
    );
    let mut g = w.game(&[(&zap, 1)], &[(&ghost, 1), (&mine, 1)]);
    let gh = fetch(&mut g, 1, &ghost, "field");
    let m = fetch(&mut g, 1, &mine, "hand");
    g.apply(1, Command::play(m, None)).unwrap();
    assert_eq!(num(&g, gh, "health"), 1);
}

#[test]
fn all_that_match_still_reaches_untargetable_cards() {
    let w = World::new();
    let quake = w.card(
        &w.spell,
        "Quake",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "q", "trigger": {"event": "played"},
            "targets": [{"key": "all", "chooser": "all", "count": {"min": 0, "max": 20}, "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "field": "health"}, "target": "all"}]
        }]}),
    );
    let ghost = ability_card(
        &w,
        &w.unit,
        "Ghost",
        json!({"health": 2}),
        protect("untargetable", json!({})),
    );
    let mut g = w.game(&[(&quake, 1)], &[(&ghost, 1)]);
    let gh = fetch(&mut g, 1, &ghost, "field");
    let q = fetch(&mut g, 0, &quake, "hand");
    g.apply(0, Command::play(q, None)).unwrap();
    assert_eq!(num(&g, gh, "health"), 1);
}

#[test]
fn indestructible_cards_survive_destroy_and_state_checks() {
    let w = World::new();
    let doom = w.card(
        &w.spell,
        "Doom",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "d", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "v"}]
        }]}),
    );
    let zap = zap(&w, 5);
    let wall = ability_card(
        &w,
        &w.unit,
        "Wall",
        json!({"health": 2}),
        protect("indestructible", json!({"from": "anyone"})),
    );
    let mut g = w.game(&[(&doom, 1), (&zap, 1)], &[(&wall, 1)]);
    let wl = fetch(&mut g, 1, &wall, "field");
    let d = fetch(&mut g, 0, &doom, "hand");
    g.apply(0, Command::play(d, None)).unwrap();
    assert_eq!(zone_of(&g, wl), "field");
    assert!(notes(&g).iter().any(|n| n == "Wall can't be destroyed."));
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, wl, "health"), -3, "damage stays");
    assert_eq!(
        zone_of(&g, wl),
        "field",
        "the state check does not destroy it"
    );
}

#[test]
fn damage_is_reduced_or_stopped_by_a_shield() {
    let w = World::new();
    let zap = zap(&w, 3);
    let armored = ability_card(
        &w,
        &w.unit,
        "Armored",
        json!({"health": 5}),
        protect("preventDamage", json!({"amount": 1})),
    );
    let mut g = w.game(&[(&zap, 3)], &[(&armored, 1)]);
    let a = fetch(&mut g, 1, &armored, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, a, "health"), 3, "each hit is 1 lower");

    // A shield from an effect stops the next 4 damage and is then used up.
    let ward = w.card(
        &w.spell,
        "Ward",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "w", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.protect", "params": {"protection": "preventDamage", "amount": 4, "shield": true, "from": "anyone"}, "target": "v"}]
        }]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 9}));
    let mut g = w.game(&[(&zap, 3)], &[(&grunt, 1), (&ward, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    let wd = fetch(&mut g, 1, &ward, "hand");
    g.apply(1, Command::play(wd, None)).unwrap();
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, gr, "health"), 9, "3 of the shield's 4 used");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, gr, "health"), 7, "1 left, then it is gone");
    assert!(g.state().instances[&gr].modifiers.is_empty());
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, gr, "health"), 4);
}
fn zap(w: &World, amount: i64) -> String {
    w.card(
        &w.spell,
        "Zap",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "zap",
            "name": "Zap",
            "trigger": {"event": "played"},
            "targets": [{"key": "victim", "filter": {"owner": "opponent", "cardTypeId": w.unit}, "prompt": "Pick a unit to zap"}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": amount, "field": "health"}, "target": "victim"}]
        }]}),
    )
}
