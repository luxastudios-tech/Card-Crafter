#![allow(dead_code)]
//! Double-sided cards: back sides saved on cards, flipping in a match,
//! leader elements from both sides, and import and export.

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
                board: None,
                format: None,
                secondary: vec![],
                seed: 3,
                decks: vec![list(a), list(b)],
                first_player: Some(0),
                developer_mode: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                background: Default::default(),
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

fn activate(g: &mut Game, p: usize, id: InstanceId, ability: &str) -> Result<(), String> {
    g.apply(
        p,
        Command::Activate {
            instance: id,
            ability: ability.into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        },
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Water Elemental: "Pay 2 Mana: flip this card", whose other side is
/// Typhoon Elemental with its own power and a "when this flips" ability.
fn elemental(w: &World) -> String {
    w.card(
        &w.unit,
        "Water Elemental",
        json!({
            "health": 4, "power": 2, "element": w.water,
            "abilities": [{
                "id": "flip", "name": "Become Typhoon", "trigger": {"event": "activated"},
                "cost": {"resources": {(w.mana.clone()): 2}},
                "steps": [{"do": "effect", "effect": "cardforge.flip", "target": "this"}]
            }],
            "$back": {
                "mode": "face",
                "name": "Typhoon Elemental",
                "values": {
                    "health": 6, "power": 5, "element": w.fire,
                    "abilities": [{
                        "id": "storm", "trigger": {"event": "flipped", "toBack": true},
                        "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 3, "resource": w.life}, "target": "opponent"}]
                    }, {
                        "id": "calm", "name": "Calm down", "trigger": {"event": "activated"},
                        "steps": [{"do": "effect", "effect": "cardforge.flip", "params": {"side": "front"}, "target": "this"}]
                    }]
                }
            }
        }),
    )
}

#[test]
fn saving_back_sides() {
    let w = World::new();
    let id = elemental(&w);
    let c = cards::get(w.p.db(), &id).unwrap();
    let b = cardforge_core::setup::back::of_values(&c.values).unwrap();
    assert_eq!(b.name, "Typhoon Elemental");
    assert_eq!(b.values["power"], json!(5));

    // A "more information" back needs no required fields and can't have
    // its own card type.
    let info = w.card(
        &w.spell,
        "Long Spell",
        json!({"rules": "See the back.", "$back": {"values": {"rules": "All the rest."}}}),
    );
    let c = cards::get(w.p.db(), &info).unwrap();
    let back = cardforge_core::setup::back::back_card(&c, |_| None).unwrap();
    assert_eq!(back.name, "Long Spell");
    assert_eq!(back.values["rules"], json!("All the rest."));

    let bad = |values: Value| {
        cards::save(
            &w.p,
            CardInput::values_only(
                None,
                w.unit.clone(),
                "Bad".into(),
                values.as_object().cloned().unwrap(),
            ),
        )
        .unwrap_err()
        .to_string()
    };
    assert!(
        bad(json!({"$back": {"mode": "info", "cardTypeId": w.spell}})).contains("own card type")
    );
    assert!(bad(json!({"$back": {"values": {"power": "lots"}}})).contains("Back side"));
    assert!(bad(
        json!({"$back": {"mode": "face", "cardTypeId": "00000000-0000-4000-8000-000000000000"}})
    )
    .contains("card type that exists"));

    // The back side keeps its card while the card changes type.
    let mut c = cards::get(w.p.db(), &id).unwrap();
    c.values.remove("abilities");
    let moved = cards::save(
        &w.p,
        CardInput::values_only(
            Some(id.clone()),
            w.spell.clone(),
            c.name.clone(),
            c.values.clone(),
        ),
    )
    .unwrap();
    assert!(moved.values.contains_key("$back"));
}

#[test]
fn flipping_in_a_match() {
    let w = World::new();
    let el = elemental(&w);
    let mut g = w.game(&[(&el, 1)], &[]);
    let e = fetch(&mut g, 0, &el, "field");
    assert_eq!(num(&g, e, "power"), 2);
    let view = g.view(Viewer::Player(0)).unwrap();
    let cv = view
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|c| c.instance == e)
        .unwrap();
    assert!(cv.can_flip && !cv.flipped);

    // Some damage first: it stays through the flip.
    g.apply(
        0,
        Command::SetValue {
            instance: e,
            field: "health".into(),
            value: json!(3),
        },
    )
    .unwrap();
    activate(&mut g, 0, e, "flip").unwrap();
    let i = &g.state().instances[&e];
    assert_eq!(i.card_id, format!("{el}#back"));
    assert_eq!(num(&g, e, "power"), 5, "the back side's values");
    assert_eq!(
        g.state().players[1].resources[&w.life],
        17,
        "its own flip ability fired"
    );
    assert_eq!(g.state().players[0].resources[&w.mana], 8, "paid 2");
    let log: Vec<String> = g
        .view(Viewer::Player(1))
        .unwrap()
        .log
        .into_iter()
        .map(|l| l.text)
        .collect();
    assert!(
        log.iter()
            .any(|l| l == "Water Elemental flipped to its back side, Typhoon Elemental."),
        "{log:?}"
    );
    // The front's ability is gone, the back's is there.
    assert!(activate(&mut g, 0, e, "flip").is_err());
    let view = g.view(Viewer::Player(1)).unwrap();
    let cv = view
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|c| c.instance == e)
        .unwrap();
    assert!(cv.flipped && cv.can_flip);
    assert_eq!(cv.name, "Typhoon Elemental");

    activate(&mut g, 0, e, "calm").unwrap();
    assert_eq!(g.state().instances[&e].card_id, el);

    // Flipped again, then back to the hand: front up.
    g.apply(
        0,
        Command::SetCardState {
            instance: e,
            state: CardStateKind::Flipped,
            value: true,
        },
    )
    .unwrap();
    assert!(g.state().instances[&e].card_id.ends_with("#back"));
    g.apply(
        0,
        Command::MoveCard {
            instance: e,
            zone: "hand".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(
        g.state().instances[&e].card_id,
        el,
        "front up after a zone change"
    );
}

#[test]
fn only_other_sides_flip_and_filters_see_the_side() {
    let w = World::new();
    let info = w.card(
        &w.unit,
        "Sage",
        json!({"health": 1, "power": 1, "$back": {"values": {"rules": "Lore."}}}),
    );
    let el = elemental(&w);
    let flipper = w.card(
        &w.unit,
        "Flipper",
        json!({"health": 1, "power": 0, "abilities": [{
            "id": "all", "name": "Flip all", "trigger": {"event": "activated"},
            "targets": [{"key": "all", "chooser": "all", "count": {"min": 0, "max": 20}, "filter": {"zone": "field", "flipped": false, "excludeSelf": true}}],
            "steps": [{"do": "effect", "effect": "cardforge.flip", "params": {"side": "back"}, "target": "all"}]
        }]}),
    );
    let mut g = w.game(&[(&info, 1), (&el, 1), (&flipper, 1)], &[]);
    let s = fetch(&mut g, 0, &info, "field");
    let e = fetch(&mut g, 0, &el, "field");
    let f = fetch(&mut g, 0, &flipper, "field");
    activate(&mut g, 0, f, "all").unwrap();
    assert_eq!(
        g.state().instances[&s].card_id,
        info,
        "more information backs never flip"
    );
    assert!(g.state().instances[&e].card_id.ends_with("#back"));
}

#[test]
fn stays_flipped_when_set() {
    let w = World::new();
    let wolf = w.card(
        &w.unit,
        "Wolf",
        json!({"health": 2, "power": 1, "$back": {"mode": "face", "staysFlipped": true, "name": "Werewolf", "values": {"health": 5, "power": 4}}}),
    );
    let mut g = w.game(&[(&wolf, 1)], &[]);
    let x = fetch(&mut g, 0, &wolf, "field");
    g.apply(
        0,
        Command::SetCardState {
            instance: x,
            state: CardStateKind::Flipped,
            value: true,
        },
    )
    .unwrap();
    g.apply(
        0,
        Command::MoveCard {
            instance: x,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert!(g.state().instances[&x].card_id.ends_with("#back"));
}

#[test]
fn hidden_cards_show_nothing_of_their_back() {
    let w = World::new();
    let el = elemental(&w);
    let mut g = w.game(&[(&el, 2)], &[]);
    let seen = |g: &Game| serde_json::to_string(&g.view(Viewer::Player(1)).unwrap()).unwrap();
    assert!(!seen(&g).contains("Typhoon"));
    let e = fetch(&mut g, 0, &el, "field");
    g.apply(
        0,
        Command::SetCardState {
            instance: e,
            state: CardStateKind::FaceDown,
            value: true,
        },
    )
    .unwrap();
    g.apply(
        0,
        Command::SetCardState {
            instance: e,
            state: CardStateKind::Flipped,
            value: true,
        },
    )
    .unwrap();
    let text = seen(&g);
    assert!(
        !text.contains("Typhoon") && !text.contains("#back"),
        "{text}"
    );
    let view = g.view(Viewer::Player(1)).unwrap();
    let cv = view
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|c| c.instance == e)
        .unwrap();
    assert!(cv.hidden && !cv.can_flip && !cv.flipped);
}

#[test]
fn leader_elements_include_the_back_side() {
    let w = World::new();
    let mut rules = State::load(&w.p.db().conn()).unwrap().rules;
    rules.deck.leader = Some(serde_json::from_value(json!({"matchElements": true})).unwrap());
    setup::save_rules(&w.p, &rules).unwrap();
    let leader = w.card(
        &w.unit,
        "Tidecaller",
        json!({"health": 9, "power": 1, "element": w.water, "$back": {"mode": "face", "values": {"health": 9, "power": 3, "element": w.fire}}}),
    );
    let flame = w.card(
        &w.unit,
        "Flame",
        json!({"health": 1, "power": 1, "element": w.fire}),
    );
    let rock = w.card(
        &w.unit,
        "Rock",
        json!({"health": 1, "power": 1, "element": w.earth}),
    );
    let state = State::load(&w.p.db().conn()).unwrap();
    let entry = |id: &str| -> cardforge_core::decks::DeckEntry {
        serde_json::from_value(json!({"cardId": id, "count": 1})).unwrap()
    };
    let report =
        cardforge_core::decks::check(&state, &[entry(&flame), entry(&rock)], Some(&leader));
    let l = report.leader.as_ref().unwrap();
    assert!(l.allowed_elements.contains(&w.fire) && l.allowed_elements.contains(&w.water));
    let bad: Vec<_> = report
        .problems
        .iter()
        .filter(|p| p.card_ids.contains(&rock))
        .collect();
    assert_eq!(bad.len(), 1, "{:?}", report.problems);
    assert!(!report.problems.iter().any(|p| p.card_ids.contains(&flame)));
}

#[test]
fn back_sides_travel_through_json_and_csv() {
    let w = World::new();
    let _el = elemental(&w);
    let dir = tempfile::tempdir().unwrap();
    for (fmt, file) in [("json", "cards.json"), ("csv", "cards.csv")] {
        let path = dir.path().join(file);
        let q = cardforge_core::setup::cards::CardQuery::default();
        if fmt == "json" {
            cardforge_core::setup::card_io::export_json(&w.p, &q, &path).unwrap();
        } else {
            cardforge_core::setup::card_io::export_csv(&w.p, &q, &path).unwrap();
        }
        let other = World::new();
        let opts = cardforge_core::setup::card_io::CardImportOptions {
            commit: true,
            ..Default::default()
        };
        let report = cardforge_core::setup::card_io::import(&other.p, &path, opts).unwrap();
        assert_eq!(report.added, 1, "{fmt}: {report:?}");
        assert!(report.warnings.is_empty(), "{fmt}: {report:?}");
        let list = cards::list(other.p.db(), &q).unwrap();
        let c = list.iter().find(|c| c.name == "Water Elemental").unwrap();
        let b = cardforge_core::setup::back::of_values(&c.values).expect(fmt);
        assert_eq!(b.name, "Typhoon Elemental");
        assert_eq!(b.values["power"], json!(5));
        assert_eq!(
            b.values["element"],
            json!(other.fire),
            "{fmt}: element by name"
        );
    }
}
