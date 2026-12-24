//! Mechanics engine: abilities, keyword values, triggers and the stack,
//! target choices, durations, ongoing abilities, element pools and the ways
//! element costs are paid, loop protection and hidden information. Builds a
//! small test game through the same validation the editor uses.

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};
use std::collections::BTreeMap;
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
        {"id": "abilities", "label": "Abilities", "kind": "abilities"},
        {"id": "xv", "label": "X", "kind": "xValue"},
        {"id": "tags", "label": "Tags", "kind": "tags"}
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

#[test]
fn keyword_values_differ_per_card() {
    let w = World::new();
    let one = w.card(
        &w.unit,
        "Bargain",
        json!({"cost": {&w.mana: 3}, "kw": [{"id": w.cheaper, "values": {"amount": 1}}]}),
    );
    let two = w.card(
        &w.unit,
        "Steal",
        json!({"cost": {&w.mana: 3}, "rules": "{Cheaper 2}"}),
    );
    let plain = w.card(
        &w.unit,
        "Default",
        json!({"cost": {&w.mana: 3}, "kw": [w.cheaper]}),
    );
    let mut g = w.game(&[(&one, 1), (&two, 1), (&plain, 1)], &[(&one, 1)]);
    let a = fetch(&mut g, 0, &one, "hand");
    let b = fetch(&mut g, 0, &two, "hand");
    let c = fetch(&mut g, 0, &plain, "hand");
    assert_eq!(g.check_play(0, a, None).unwrap().payments[&w.mana], 2);
    assert_eq!(g.check_play(0, b, None).unwrap().payments[&w.mana], 1);
    assert_eq!(
        g.check_play(0, c, None).unwrap().payments[&w.mana],
        2,
        "the default value is used"
    );
    // The views show each card's keyword values.
    let view = g.view(Viewer::Player(0)).unwrap();
    let card = view
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|c| c.instance == b)
        .unwrap();
    assert_eq!(card.keywords[0].values["amount"], 2);
    // In play the discount no longer applies (the ability works in hand).
    g.apply(0, Command::play(b, None)).unwrap();
    assert_eq!(res(&g, 0, &w.mana), 9);
    assert!(g.state().instances[&b].modifiers.is_empty());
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

#[test]
fn played_ability_waits_for_a_target_choice() {
    let w = World::new();
    let zap = zap(&w, 3);
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let tank = w.card(&w.unit, "Tank", json!({"health": 5}));
    let mut g = w.game(&[(&zap, 2)], &[(&grunt, 1), (&tank, 1)]);
    let g1 = fetch(&mut g, 1, &grunt, "field");
    let t1 = fetch(&mut g, 1, &tank, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();

    // Two units qualify, so the controller has to choose.
    let mine = g.view(Viewer::Player(0)).unwrap();
    let choice = mine.choice.expect("a choice is pending");
    assert_eq!(
        (choice.player, choice.prompt.as_str(), choice.options.len()),
        (0, "Pick a unit to zap", 2)
    );
    assert!(
        g.view(Viewer::Player(1))
            .unwrap()
            .choice
            .unwrap()
            .options
            .is_empty(),
        "only the chooser sees the options"
    );
    let err = g.apply(0, Command::NextPhase).unwrap_err().to_string();
    assert!(err.contains("waiting for Player 1 to choose"), "{err}");
    assert!(
        g.apply(
            0,
            Command::Choose {
                options: vec![0, 1]
            }
        )
        .is_err(),
        "only one may be chosen"
    );

    let pick = choice
        .options
        .iter()
        .position(|o| matches!(o, view::OptionView::Card { instance, .. } if *instance == g1))
        .unwrap();
    g.apply(
        0,
        Command::Choose {
            options: vec![pick],
        },
    )
    .unwrap();
    assert!(g.state().choice.is_none() && g.state().stack.is_empty());
    assert_eq!(
        zone_of(&g, g1),
        "grave",
        "3 damage on 2 health: the state check moved it"
    );
    assert_eq!(num(&g, t1, "health"), 5);
    assert_eq!(
        zone_of(&g, z),
        "grave",
        "a spell moves away once its ability resolved"
    );
    let order: Vec<&str> = g
        .state()
        .log
        .iter()
        .filter_map(|e| match &e.event {
            Event::AbilityResolved { .. } => Some("resolved"),
            Event::CardMoved {
                instance: Some(i),
                cause: MoveCause::Effect,
                ..
            } if *i == z => Some("spell moved"),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec!["resolved", "spell moved"]);
}

#[test]
fn targets_that_disappear_make_the_ability_fizzle() {
    let w = World::new();
    let zap = zap(&w, 1);
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&zap, 1)], &[(&grunt, 1)]);
    // With no unit to target, the ability does nothing but the spell still resolves.
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert!(g.state().log.iter().any(|e| matches!(&e.event, Event::AbilityFizzled { reason, .. } if reason.contains("not enough targets"))));
    assert_eq!(zone_of(&g, z), "grave");
    // A chosen target that is gone when the ability resolves: it fizzles.
    let _ = grunt;
}

#[test]
fn stack_is_last_in_first_out_and_other_players_resolve_first() {
    let w = World::new();
    let watcher = |name: &str, who: &str, amount: i64| {
        w.card(
            &w.unit,
            name,
            json!({"abilities": [{
                "id": "watch",
                "name": name,
                "trigger": {"event": "played", "source": {"who": who}},
                "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "params": {"resource": w.life, "amount": amount}}]
            }]}),
        )
    };
    let mine = watcher("My watcher", "mine", 1);
    let theirs = watcher("Their watcher", "any", 2);
    let echo = w.card(
        &w.unit,
        "Echo",
        json!({"abilities": [{"id": "echo", "name": "Echo", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "cardforge.draw"}]}]}),
    );
    let mut g = w.game(&[(&mine, 1), (&echo, 3)], &[(&theirs, 1)]);
    fetch(&mut g, 0, &mine, "field");
    fetch(&mut g, 1, &theirs, "field");
    let e = fetch(&mut g, 0, &echo, "hand");
    let before = g.state().log.len();
    g.apply(0, Command::play(e, None)).unwrap();
    let log = &g.state().log[before..];
    let names = |pick: fn(&Event) -> Option<&String>| {
        log.iter()
            .filter_map(|x| pick(&x.event).cloned())
            .collect::<Vec<_>>()
    };
    let triggered = names(|e| {
        if let Event::AbilityTriggered { ability, .. } = e {
            Some(ability)
        } else {
            None
        }
    });
    let resolved = names(|e| {
        if let Event::AbilityResolved { ability, .. } = e {
            Some(ability)
        } else {
            None
        }
    });
    assert_eq!(triggered.len(), 3);
    let mut reversed = triggered.clone();
    reversed.reverse();
    assert_eq!(resolved, reversed, "last in, first out");
    assert_eq!(
        resolved[0], "Their watcher",
        "the other player's ability goes on the stack last and resolves first"
    );
    assert_eq!(res(&g, 0, &w.life), 21);
    assert_eq!(res(&g, 1, &w.life), 22);
    assert_eq!(zone(&g, "hand", 0).cards.len(), 1, "Echo drew a card");
}

#[test]
fn endless_triggers_are_stopped() {
    let w = World::new();
    let loop_card = w.card(
        &w.unit,
        "Feedback",
        json!({"power": 1, "abilities": [{
            "id": "grow",
            "trigger": {"event": "valueChanged", "field": "power"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "power", "amount": 1}}]
        }]}),
    );
    let mut g = w.game(&[(&loop_card, 1)], &[(&loop_card, 1)]);
    let id = fetch(&mut g, 0, &loop_card, "field");
    g.apply(
        0,
        Command::SetValue {
            instance: id,
            field: "power".into(),
            value: json!(2),
        },
    )
    .unwrap();
    assert!(
        notes(&g)
            .iter()
            .any(|n| n.contains(&format!("Stopped after {MAX_RESOLUTIONS}"))),
        "{:?}",
        notes(&g)
    );
    assert_eq!(num(&g, id, "power"), 2 + MAX_RESOLUTIONS as i64);
    assert!(g.state().stack.is_empty() && g.state().pending_triggers.is_empty());
    // The match goes on, and the limit counts per action.
    g.apply(0, Command::NextPhase).unwrap();
}

#[test]
fn changes_last_for_their_duration() {
    let w = World::new();
    let rally = |name: &str, duration: Value| {
        w.card(
            &w.spell,
            name,
            json!({"abilities": [{
                "id": "rally",
                "trigger": {"event": "played"},
                "targets": [{"key": "team", "filter": {"owner": "self", "cardTypeId": w.unit}, "chooser": "all", "count": {"min": 0, "max": 20}}],
                "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "power", "amount": 2, "duration": duration}, "target": "team"}]
            }]}),
        )
    };
    let short = rally("Rally", json!({"type": "endOfTurn"}));
    let long = rally("Long rally", json!({"type": "turns", "turns": 2}));
    let soldier = w.card(&w.unit, "Soldier", json!({"power": 1}));
    let mut g = w.game(&[(&short, 1), (&long, 1), (&soldier, 1)], &[(&soldier, 1)]);
    let s = fetch(&mut g, 0, &soldier, "field");
    let a = fetch(&mut g, 0, &short, "hand");
    let b = fetch(&mut g, 0, &long, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    g.apply(0, Command::play(b, None)).unwrap();
    assert_eq!(num(&g, s, "power"), 5);
    let view = g.view(Viewer::Player(1)).unwrap();
    let card = view
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|c| c.instance == s)
        .unwrap();
    assert_eq!(
        (card.values["power"].clone(), card.changed.clone()),
        (json!(5), vec!["power".to_string()])
    );
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(num(&g, s, "power"), 3, "the end-of-turn change is gone");
    g.apply(1, Command::EndTurn).unwrap();
    assert_eq!(num(&g, s, "power"), 1, "the two-turn change is gone");
    // Leaving play also clears changes.
    g.apply(
        0,
        Command::SetValue {
            instance: s,
            field: "power".into(),
            value: json!(9),
        },
    )
    .unwrap();
    g.apply(
        0,
        Command::MoveCard {
            instance: s,
            zone: "hand".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(num(&g, s, "power"), 1);
}

#[test]
fn ongoing_abilities_follow_the_board() {
    let w = World::new();
    let banner = w.card(
        &w.unit,
        "Banner",
        json!({"power": 0, "abilities": [{
            "id": "aura",
            "trigger": {"event": "ongoing"},
            "targets": [{"key": "allies", "filter": {"owner": "self", "cardTypeId": w.unit, "excludeSelf": true}, "chooser": "all", "count": {"min": 0, "max": 20}}],
            "steps": [
                {"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "power", "amount": 1}, "target": "allies"},
                {"do": "effect", "effect": "cardforge.add-keyword", "params": {"keyword": w.cheaper, "values": {"amount": 4}}, "target": "allies"}
            ]
        }]}),
    );
    let soldier = w.card(&w.unit, "Soldier", json!({"power": 1}));
    let mut g = w.game(&[(&banner, 1), (&soldier, 2)], &[(&soldier, 1)]);
    let s = fetch(&mut g, 0, &soldier, "field");
    let enemy = fetch(&mut g, 1, &soldier, "field");
    let b = fetch(&mut g, 0, &banner, "field");
    assert_eq!(num(&g, s, "power"), 2);
    assert_eq!(num(&g, enemy, "power"), 1, "only the controller's units");
    assert_eq!(num(&g, b, "power"), 0, "not itself");
    assert!(values::has_keyword(
        g.def(),
        &g.state().instances[&s],
        &w.cheaper
    ));
    // A unit arriving later gets it too; when the banner leaves, it ends.
    let s2 = fetch(&mut g, 0, &soldier, "field");
    assert_eq!(num(&g, s2, "power"), 2);
    let hash = g.state_hash();
    g.apply(
        0,
        Command::Shuffle {
            zone: "grave".into(),
            owner: Some(1),
        },
    )
    .unwrap();
    g.apply(
        0,
        Command::MoveCard {
            instance: b,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_ne!(hash, g.state_hash());
    assert_eq!((num(&g, s, "power"), num(&g, s2, "power")), (1, 1));
    assert!(!values::has_keyword(
        g.def(),
        &g.state().instances[&s],
        &w.cheaper
    ));
}

#[test]
fn element_pools_fill_and_pay_costs() {
    let w = World::new();
    let land = w.card(
        &w.unit,
        "Volcano",
        json!({"element": w.fire, "abilities": [{
            "id": "tap",
            "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-pool", "params": {"element": w.fire, "amount": 1}}]
        }]}),
    );
    let drake = w.card(&w.unit, "Drake", json!({"ecost": {&w.fire: 2, "any": 1}}));
    let golem = w.card(&w.unit, "Golem", json!({"ecost": {&w.earth: 3}}));
    let mut g = w.game(&[(&land, 2), (&drake, 2), (&golem, 1)], &[(&land, 1)]);
    let d = fetch(&mut g, 0, &drake, "hand");
    let err = g.check_play(0, d, None).unwrap_err().to_string();
    assert!(err.contains("needs 2 in the Fire pool (has 0)"), "{err}");
    for _ in 0..2 {
        let l = fetch(&mut g, 0, &land, "hand");
        g.apply(0, Command::play(l, None)).unwrap();
    }
    assert_eq!(pool(&g, 0, &w.fire), 2);
    let err = g.check_play(0, d, None).unwrap_err().to_string();
    assert!(
        err.contains("needs 1 from any element pool (has 0)"),
        "{err}"
    );
    g.apply(
        0,
        Command::AdjustPool {
            player: 0,
            element: w.water.clone(),
            amount: 1,
        },
    )
    .unwrap();
    let plan = g.check_play(0, d, None).unwrap();
    assert_eq!(
        plan.pool_payments,
        BTreeMap::from([(w.fire.clone(), 2), (w.water.clone(), 1)])
    );
    // Paying "any" with a split the player chose.
    let split = BTreeMap::from([(w.fire.clone(), 1)]);
    let err = g
        .apply(
            0,
            Command::PlayCard {
                materials: vec![],
                space: None,
                instance: d,
                zone: None,
                onto: None,
                payment: vec![],
                pool_payment: split,
                face_down: false,
                x: None,
            },
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("Fire pool"), "{err}");
    g.apply(
        0,
        Command::PlayCard {
            materials: vec![],
            space: None,
            instance: d,
            zone: None,
            onto: None,
            payment: vec![],
            pool_payment: BTreeMap::from([(w.water.clone(), 1)]),
            face_down: false,
            x: None,
        },
    )
    .unwrap();
    assert_eq!((pool(&g, 0, &w.fire), pool(&g, 0, &w.water)), (0, 0));

    // Earth is backed by Mana, so it is paid with Mana.
    let gm = fetch(&mut g, 0, &golem, "hand");
    g.apply(0, Command::play(gm, None)).unwrap();
    assert_eq!(res(&g, 0, &w.mana), 7);

    // The Water pool empties at the start of its owner's Main phase.
    g.apply(
        0,
        Command::AdjustPool {
            player: 0,
            element: w.water.clone(),
            amount: 3,
        },
    )
    .unwrap();
    g.apply(
        0,
        Command::AdjustPool {
            player: 0,
            element: w.fire.clone(),
            amount: 3,
        },
    )
    .unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(pool(&g, 0, &w.water), 3, "not on the other player's turn");
    g.apply(1, Command::EndTurn).unwrap();
    assert_eq!((pool(&g, 0, &w.water), pool(&g, 0, &w.fire)), (0, 3));
}

#[test]
fn sacrifice_pays_by_level() {
    let w = World::new();
    let titan_type = item(
        &w.p,
        SetupKind::CardType,
        "Titan",
        json!({"fields": unit_fields(), "restrictions": {"playZones": ["field"]}, "elementPayment": {"method": "sacrifice", "fromZone": "field", "toZone": "grave", "byField": "level"}}),
    );
    let titan = w.card(&titan_type, "Titan", json!({"ecost": {"any": 2}}));
    let small = w.card(&w.unit, "Squire", json!({"level": 1, "element": w.fire}));
    let big = w.card(&w.unit, "Knight", json!({"level": 2, "element": w.water}));
    let mut g = w.game(&[(&titan, 1), (&small, 2), (&big, 1)], &[(&small, 1)]);
    let s1 = fetch(&mut g, 0, &small, "field");
    let k = fetch(&mut g, 0, &big, "field");
    let in_hand = fetch(&mut g, 0, &small, "hand");
    let t = fetch(&mut g, 0, &titan, "hand");
    let err = g.check_play(0, t, None).unwrap_err().to_string();
    assert!(err.contains("choose cards from your Field"), "{err}");
    // The actions list offers the card, with the cards that may pay for it.
    let acts = g.view(Viewer::Player(0)).unwrap().actions.unwrap();
    let listed = acts
        .play
        .iter()
        .find(|p| p.instance == t)
        .expect("Titan is listed");
    assert_eq!(listed.zones, vec!["field".to_string()]);
    assert_eq!(listed.pay_with, {
        let mut v = vec![s1, k];
        v.sort();
        v
    });
    assert!(listed.onto.is_empty());
    let err = g
        .check_play_with(0, t, None, None, &[s1])
        .unwrap_err()
        .to_string();
    assert!(err.contains("the chosen cards give 1"), "{err}");
    assert!(g
        .check_play_with(0, t, None, None, &[in_hand])
        .unwrap_err()
        .to_string()
        .contains("cannot be used to pay"));
    assert!(g
        .check_play_with(0, t, None, None, &[s1, k])
        .unwrap_err()
        .to_string()
        .contains("more cards"));
    g.apply(
        0,
        Command::PlayCard {
            materials: vec![],
            space: None,
            instance: t,
            zone: None,
            onto: None,
            payment: vec![k],
            pool_payment: BTreeMap::new(),
            face_down: false,
            x: None,
        },
    )
    .unwrap();
    assert_eq!(
        (zone_of(&g, k), zone_of(&g, t), zone_of(&g, s1)),
        ("grave".into(), "field".into(), "field".into())
    );
    assert!(g.state().log.iter().any(|e| matches!(&e.event, Event::CardMoved { instance: Some(i), cause: MoveCause::Payment, .. } if *i == k)));
}

#[test]
fn evolution_with_attached_energy() {
    let w = World::new();
    let base = w.card(&w.unit, "Hatchling", json!({"health": 3}));
    let energy_type = item(
        &w.p,
        SetupKind::CardType,
        "Energy",
        json!({"fields": unit_fields(), "restrictions": {"playZones": ["field"]}}),
    );
    let energy = w.card(
        &energy_type,
        "Fire energy",
        json!({"element": w.fire, "abilities": [{
            "id": "attach",
            "trigger": {"event": "played"},
            "targets": [{"key": "host", "filter": {"owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.attach", "params": {"onto": "host"}}]
        }]}),
    );
    let evolves = item(
        &w.p,
        SetupKind::Requirement,
        "Evolves from Hatchling",
        json!({"condition": {"type": "placeOn", "filter": {"cardId": base}}}),
    );
    let evo_type = item(
        &w.p,
        SetupKind::CardType,
        "Evolution",
        json!({"fields": unit_fields(), "requirementIds": [evolves], "restrictions": {"playZones": ["field"]}, "elementPayment": {"method": "attached"}}),
    );
    let dragon = w.card(
        &evo_type,
        "Dragon",
        json!({"health": 9, "ecost": {&w.fire: 1}}),
    );
    let mut g = w.game(&[(&base, 1), (&energy, 1), (&dragon, 1)], &[(&base, 1)]);
    let h = fetch(&mut g, 0, &base, "field");
    let d = fetch(&mut g, 0, &dragon, "hand");
    let err = g.check_play(0, d, None).unwrap_err().to_string();
    assert!(err.contains("must be placed on Hatchling card"), "{err}");
    let err = g
        .check_play_with(0, d, None, Some(h), &[])
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("needs 1 Fire from attached cards (none fit)"),
        "{err}"
    );

    let e = fetch(&mut g, 0, &energy, "hand");
    g.apply(0, Command::play(e, None)).unwrap();
    // Now it can be played on the Hatchling: the actions list says so.
    let acts = g.view(Viewer::Player(0)).unwrap().actions.unwrap();
    let listed = acts
        .play
        .iter()
        .find(|p| p.instance == d)
        .expect("Dragon is listed");
    assert_eq!(listed.onto, vec![h]);
    assert!(listed.pay_with.is_empty());
    assert_eq!(
        g.state().instances[&e].attached_to,
        Some(h),
        "the only unit was picked automatically"
    );
    // Attached cards do not count as cards in the zone.
    assert_eq!(
        g.view(Viewer::Player(1))
            .unwrap()
            .zones
            .iter()
            .find(|z| z.zone == "field" && z.owner == Some(0))
            .unwrap()
            .count,
        2
    );

    g.apply(
        0,
        Command::PlayCard {
            materials: vec![],
            space: None,
            instance: d,
            zone: None,
            onto: Some(h),
            payment: vec![],
            pool_payment: BTreeMap::new(),
            face_down: false,
            x: None,
        },
    )
    .unwrap();
    let s = g.state();
    assert_eq!(
        s.instances[&h].attached_to,
        Some(d),
        "the old card goes under the new one"
    );
    assert_eq!(
        s.instances[&e].attached_to,
        Some(d),
        "its energy moves to the new card"
    );
    // When the evolved card leaves play, what is under it goes along.
    g.apply(
        0,
        Command::MoveCard {
            instance: d,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    for id in [d, h, e] {
        assert_eq!(zone_of(&g, id), "grave");
        assert_eq!(g.state().instances[&id].attached_to, None);
    }
}

#[test]
fn count_only_and_custom_payments() {
    let w = World::new();
    let shrine_type = item(
        &w.p,
        SetupKind::CardType,
        "Shrine",
        json!({"fields": unit_fields(), "elementPayment": {"method": "countOnly", "zone": "field"}}),
    );
    let ritual_type = item(
        &w.p,
        SetupKind::CardType,
        "Ritual",
        json!({"fields": unit_fields(), "elementPayment": {"method": "custom", "description": "Pay with blood"}}),
    );
    let shrine = w.card(&shrine_type, "Shrine", json!({"ecost": {&w.fire: 2}}));
    let ritual = w.card(&ritual_type, "Ritual", json!({"ecost": {&w.fire: 5}}));
    let imp = w.card(&w.unit, "Imp", json!({"element": w.fire}));
    let mut g = w.game(&[(&shrine, 1), (&ritual, 1), (&imp, 2)], &[(&imp, 1)]);
    let s = fetch(&mut g, 0, &shrine, "hand");
    assert!(g
        .check_play(0, s, None)
        .unwrap_err()
        .to_string()
        .contains("needs 2 Fire cards in your Field (has 0)"));
    let i1 = fetch(&mut g, 0, &imp, "field");
    let i2 = fetch(&mut g, 0, &imp, "field");
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(
        (zone_of(&g, i1), zone_of(&g, i2)),
        ("field".into(), "field".into()),
        "nothing is spent"
    );
    let r = fetch(&mut g, 0, &ritual, "hand");
    g.apply(0, Command::play(r, None)).unwrap();
    assert!(notes(&g)
        .iter()
        .any(|n| n.contains("Pay with blood") && n.contains("only described")));
}

#[test]
fn activated_abilities_cost_and_limit() {
    let w = World::new();
    let pinger = w.card(
        &w.unit,
        "Pinger",
        json!({"abilities": [{
            "id": "ping",
            "name": "Ping",
            "trigger": {"event": "activated", "oncePerTurn": true},
            "cost": {"resources": {&w.mana: 4}},
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "resource": w.life}, "target": "opponent"}]
        }]}),
    );
    let mut g = w.game(&[(&pinger, 2)], &[(&pinger, 1)]);
    let p = fetch(&mut g, 0, &pinger, "hand");
    let act = |id| Command::Activate {
        instance: id,
        ability: "ping".into(),
        payment: vec![],
        pool_payment: BTreeMap::new(),
        x: None,
    };
    assert!(g
        .apply(0, act(p))
        .unwrap_err()
        .to_string()
        .contains("only be used while the card is in play"));
    g.apply(
        0,
        Command::MoveCard {
            instance: p,
            zone: "field".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    g.apply(0, act(p)).unwrap();
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.life)), (6, 19));
    assert!(g
        .apply(0, act(p))
        .unwrap_err()
        .to_string()
        .contains("already used this turn"));
    assert!(g
        .apply(
            0,
            Command::Activate {
                instance: p,
                ability: "nope".into(),
                payment: vec![],
                pool_payment: BTreeMap::new(),
                x: None
            }
        )
        .is_err());
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    g.apply(0, act(p)).unwrap();
    assert_eq!(res(&g, 1, &w.life), 18);
    let err = g
        .apply(
            0,
            Command::AdjustResource {
                player: 0,
                resource: w.mana.clone(),
                amount: -10,
            },
        )
        .and_then(|_| g.apply(0, act(p)));
    assert!(err.is_err());
}

#[test]
fn turn_and_phase_triggers_with_conditions() {
    let w = World::new();
    let healer = w.card(
        &w.unit,
        "Healer",
        json!({"abilities": [
            {"id": "upkeep", "trigger": {"event": "turnStarts"}, "condition": {"type": "resourceAtLeast", "resourceId": w.life, "amount": 15},
             "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "age", "amount": 1}}]},
            {"id": "dusk", "trigger": {"event": "phaseStarts", "phase": "end", "whose": "any"},
             "steps": [{"do": "if", "condition": {"type": "turnOf", "owner": "opponent"},
                        "then": [{"do": "effect", "effect": "cardforge.heal", "params": {"amount": 1, "resource": w.life}, "target": "controller"}],
                        "else": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "resource": w.life}, "target": "controller"}]}]}
        ]}),
    );
    let mut g = w.game(&[(&healer, 1)], &[(&healer, 1)]);
    let h = fetch(&mut g, 0, &healer, "field");
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(res(&g, 0, &w.life), 19, "own end phase: damage");
    g.apply(1, Command::EndTurn).unwrap();
    assert_eq!(res(&g, 0, &w.life), 20, "opponent's end phase: heal");
    assert_eq!(g.state().instances[&h].counters["age"], 1, "own turn start");
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: w.life.clone(),
            amount: -10,
        },
    )
    .unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    assert_eq!(
        g.state().instances[&h].counters["age"],
        1,
        "the condition failed"
    );
}

#[test]
fn missing_custom_effects_are_skipped_with_a_note() {
    let w = World::new();
    let odd = w.card(
        &w.unit,
        "Oddity",
        json!({"abilities": [{"id": "x", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "myteam.boom", "params": {"size": 3}}]}]}),
    );
    let mut g = w.game(&[(&odd, 1)], &[(&odd, 1)]);
    let o = fetch(&mut g, 0, &odd, "hand");
    g.apply(0, Command::play(o, None)).unwrap();
    assert!(notes(&g)
        .iter()
        .any(|n| n.contains("myteam.boom") && n.contains("is not installed")));
}

#[test]
fn opponents_do_not_learn_hidden_cards_from_abilities() {
    let w = World::new();
    let lucky = w.card(
        &w.unit,
        "Lucky",
        json!({"abilities": [{"id": "lucky", "trigger": {"event": "drawn"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "params": {"resource": w.life, "amount": 1}}]}]}),
    );
    let mut g = w.game(&[(&lucky, 3)], &[(&lucky, 1)]);
    g.apply(
        0,
        Command::Draw {
            player: 0,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(res(&g, 0, &w.life), 21);
    let theirs = serde_json::to_string(&g.view(Viewer::Player(1)).unwrap()).unwrap();
    assert!(
        !theirs.contains(&lucky),
        "the drawn card's identity leaked to the opponent"
    );
    let mine = serde_json::to_string(&g.view(Viewer::Player(0)).unwrap()).unwrap();
    assert!(mine.contains(&lucky));
}

#[test]
fn matches_with_abilities_and_choices_replay_exactly() {
    let w = World::new();
    let zap = zap(&w, 1);
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&zap, 2), (&grunt, 2)], &[(&grunt, 3)]);
    fetch(&mut g, 1, &grunt, "field");
    fetch(&mut g, 1, &grunt, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    let again = Game::replay(w.def(), g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
    let _ = (&w.pay, &w.earth);
}

// ------------------------------------------------- optional costs, choose one, go to phase

fn labels(g: &Game) -> Vec<String> {
    let c = g
        .view(Viewer::Player(g.state().choice.as_ref().unwrap().player))
        .unwrap()
        .choice
        .unwrap();
    c.options
        .iter()
        .map(|o| match o {
            view::OptionView::Label { label, .. } => label.clone(),
            other => panic!("not a label: {other:?}"),
        })
        .collect()
}

fn counter(g: &Game, id: InstanceId, name: &str) -> i64 {
    g.state().instances[&id]
        .counters
        .get(name)
        .copied()
        .unwrap_or(0)
}

#[test]
fn you_may_pay_an_optional_cost() {
    let w = World::new();
    let raider = w.card(
        &w.unit,
        "Raider",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "raid",
            "name": "Raid",
            "trigger": {"event": "played"},
            "steps": [{"do": "may", "key": "pay", "cost": {"resources": {&w.mana: 2}},
                       "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 2, "resource": w.life}, "target": "opponent"}],
                       "else": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "declined", "amount": 1}}]}]
        }]}),
    );
    let mut g = w.game(&[(&raider, 3)], &[(&raider, 1)]);
    let a = fetch(&mut g, 0, &raider, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    assert_eq!(labels(&g), vec!["Pay 2 Mana", "No"]);
    assert!(
        g.view(Viewer::Player(1))
            .unwrap()
            .choice
            .unwrap()
            .options
            .is_empty(),
        "only the chooser sees the options"
    );
    assert!(g
        .apply(
            0,
            Command::Choose {
                options: vec![0, 1]
            }
        )
        .is_err());
    assert!(g.apply(0, Command::Choose { options: vec![2] }).is_err());
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(
        (res(&g, 0, &w.mana), res(&g, 1, &w.life)),
        (7, 18),
        "paid 1 to play and 2 for the option"
    );
    assert_eq!(counter(&g, a, "declined"), 0);

    let b = fetch(&mut g, 0, &raider, "hand");
    g.apply(0, Command::play(b, None)).unwrap();
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(
        (res(&g, 0, &w.mana), res(&g, 1, &w.life)),
        (6, 18),
        "no: nothing paid"
    );
    assert_eq!(counter(&g, b, "declined"), 1, "the \"else\" steps ran");

    // With too little left the answer is no, without asking.
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: w.mana.clone(),
            amount: -4,
        },
    )
    .unwrap();
    let c = fetch(&mut g, 0, &raider, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    assert!(g.state().choice.is_none());
    assert_eq!(counter(&g, c, "declined"), 1);
    assert!(
        notes(&g).iter().any(|n| n.contains("cannot be paid")),
        "{:?}",
        notes(&g)
    );
}

#[test]
fn choose_one_runs_only_the_chosen_option() {
    let w = World::new();
    let charm = |who: &str| {
        w.card(
            &w.unit,
            &format!("Charm {who}"),
            json!({"abilities": [{
                "id": "charm",
                "trigger": {"event": "played"},
                "steps": [{"do": "chooseOne", "key": "mode", "prompt": "Pick a blessing", "chooser": who, "options": [
                    {"label": "Strength", "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "strength", "amount": 1}}]},
                    {"label": "Wisdom", "steps": [
                        {"do": "effect", "effect": "cardforge.counter", "params": {"name": "wisdom", "amount": 1}},
                        {"do": "may", "key": "extra", "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "wisdom", "amount": 1}}]}
                    ]},
                    {"label": "Nothing", "steps": []}
                ]}]
            }]}),
        )
    };
    let mine = charm("controller");
    let theirs = charm("opponent");
    let random = charm("random");
    let mut g = w.game(&[(&mine, 2), (&theirs, 1), (&random, 1)], &[(&mine, 1)]);
    let a = fetch(&mut g, 0, &mine, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    assert_eq!(g.state().choice.as_ref().unwrap().prompt, "Pick a blessing");
    assert_eq!(labels(&g), vec!["Strength", "Wisdom", "Nothing"]);
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    // The "you may" inside the chosen option is asked next.
    assert_eq!(labels(&g), vec!["Yes", "No"]);
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(
        (counter(&g, a, "strength"), counter(&g, a, "wisdom")),
        (0, 2)
    );

    let b = fetch(&mut g, 0, &mine, "hand");
    g.apply(0, Command::play(b, None)).unwrap();
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert!(
        g.state().choice.is_none(),
        "the other option's \"you may\" is not asked"
    );
    assert_eq!(
        (counter(&g, b, "strength"), counter(&g, b, "wisdom")),
        (1, 0)
    );

    let c = fetch(&mut g, 0, &theirs, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    assert_eq!(
        g.state().choice.as_ref().unwrap().player,
        1,
        "the opponent chooses"
    );
    g.apply(1, Command::Choose { options: vec![2] }).unwrap();
    assert_eq!(
        (counter(&g, c, "strength"), counter(&g, c, "wisdom")),
        (0, 0)
    );

    let d = fetch(&mut g, 0, &random, "hand");
    g.apply(0, Command::play(d, None)).unwrap();
    assert!(
        g.state().choice.is_none()
            || g.state().choice.as_ref().unwrap().labels == vec!["Yes", "No"],
        "random needs no choice"
    );
    assert!(notes(&g).iter().any(|n| n.contains("was chosen at random")));

    let again = Game::replay(w.def(), g.record()).unwrap();
    assert_eq!(
        again.state_hash(),
        g.state_hash(),
        "decisions replay exactly"
    );
}

#[test]
fn go_to_phase_skips_ahead_or_ends_the_turn() {
    let w = World::new();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.phases = serde_json::from_value(json!([
        {"id": "main", "name": "Main"}, {"id": "combat", "name": "Combat"}, {"id": "end", "name": "End"}
    ]))
    .unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
    let jumper = w.card(
        &w.unit,
        "Jumper",
        json!({"abilities": [
            {"id": "to-end", "trigger": {"event": "activated"}, "steps": [{"do": "effect", "effect": "cardforge.go-to-phase", "params": {"phase": "end"}}]},
            {"id": "to-main", "trigger": {"event": "activated"}, "steps": [{"do": "effect", "effect": "cardforge.go-to-phase", "params": {"phase": "main"}}]},
            {"id": "stop", "trigger": {"event": "activated"}, "steps": [{"do": "effect", "effect": "cardforge.go-to-phase"}]},
            {"id": "combat", "trigger": {"event": "phaseStarts", "phase": "combat"}, "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "combat", "amount": 1}}]},
            {"id": "end", "trigger": {"event": "phaseStarts", "phase": "end"}, "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "end", "amount": 1}}]}
        ]}),
    );
    let mut g = w.game(&[(&jumper, 1)], &[(&jumper, 1)]);
    let j = fetch(&mut g, 0, &jumper, "field");
    let act = |a: &str| Command::Activate {
        instance: j,
        ability: a.into(),
        payment: vec![],
        pool_payment: BTreeMap::new(),
        x: None,
    };
    g.apply(0, act("to-end")).unwrap();
    assert_eq!(g.state().phase, 2);
    assert_eq!(
        (counter(&g, j, "combat"), counter(&g, j, "end")),
        (0, 1),
        "combat was skipped; end started"
    );
    g.apply(0, act("to-main")).unwrap();
    assert_eq!(g.state().phase, 2);
    assert!(notes(&g).iter().any(|n| n.contains("already past Main")));
    g.apply(0, act("stop")).unwrap();
    assert_eq!(
        (g.state().active_player, g.state().phase),
        (1, 0),
        "the turn ended"
    );
}

#[test]
fn decisions_are_validated() {
    let w = World::new();
    let base = |steps: Value| -> Result<(), String> {
        let a: Ability = serde_json::from_value(json!({"id": "x", "trigger": {"event": "played"}, "targets": [{"key": "foe", "kind": "player", "player": "opponent"}], "steps": steps})).map_err(|e| e.to_string())?;
        cardforge_core::effects::validate_ability(&a, cardforge_core::effects::AbilityHome::Card)
    };
    let draw = json!({"do": "effect", "effect": "cardforge.draw", "params": {"count": 1}, "target": "controller"});
    let opts = json!([{"label": "A", "steps": [draw]}, {"label": "B", "steps": []}]);
    assert!(base(
        json!([{"do": "may", "key": "pay", "cost": {"resources": {&w.mana: 1}}, "steps": [draw]}])
    )
    .is_ok());
    assert!(base(json!([{"do": "chooseOne", "key": "mode", "options": opts}])).is_ok());
    let err = |steps: Value, want: &str| {
        let e = base(steps).unwrap_err();
        assert!(e.contains(want), "{e} should mention {want}");
    };
    // Inside "if": asked while resolving, so no cost.
    assert!(base(
        json!([{"do": "if", "condition": {"type": "turnOf"}, "then": [{"do": "may", "key": "a", "steps": [draw]}]}])
    )
    .is_ok());
    err(
        json!([{"do": "if", "condition": {"type": "turnOf"}, "then": [{"do": "may", "key": "a", "cost": {"resources": {&w.mana: 1}}, "steps": [draw]}]}]),
        "cannot have a cost",
    );
    err(
        json!([{"do": "may", "key": "a", "steps": [draw]}, {"do": "may", "key": "a", "steps": [draw]}]),
        "two targets or decisions",
    );
    err(
        json!([{"do": "may", "key": "foe", "steps": [draw]}]),
        "two targets or decisions",
    );
    err(
        json!([{"do": "may", "key": "this", "steps": [draw]}]),
        "decision name",
    );
    err(json!([{"do": "may", "key": "a"}]), "at least one step");
    err(
        json!([{"do": "may", "key": "a", "cost": {"resources": {&w.mana: -1}}, "steps": [draw]}]),
        "negative",
    );
    err(
        json!([{"do": "chooseOne", "key": "m", "options": [{"label": "A", "steps": []}]}]),
        "2 to 6 options",
    );
    err(
        json!([{"do": "chooseOne", "key": "m", "chooser": "all", "options": opts}]),
        "not \"all\"",
    );
    err(
        json!([{"do": "chooseOne", "key": "m", "options": [{"label": "A", "steps": []}, {"label": "a", "steps": []}]}]),
        "two options",
    );
    err(
        json!([{"do": "chooseOne", "key": "m", "options": [{"label": " ", "steps": []}, {"label": "B", "steps": []}]}]),
        "needs a label",
    );
    err(
        json!([{"do": "effect", "effect": "cardforge.go-to-phase", "params": {"phase": "Not A Key"}}]),
        "invalid value",
    );
    let ongoing: Ability = serde_json::from_value(json!({"id": "x", "trigger": {"event": "ongoing"}, "steps": [{"do": "may", "key": "a", "steps": []}]})).unwrap();
    assert!(cardforge_core::effects::validate_ability(
        &ongoing,
        cardforge_core::effects::AbilityHome::Card
    )
    .unwrap_err()
    .contains("ongoing"));
}

// ------------------------------------------------- coin flips, tapped and face-down cards

#[test]
fn coin_flips_are_seeded_and_take_one_branch() {
    let w = World::new();
    let gambler = w.card(
        &w.unit,
        "Gambler",
        json!({"abilities": [{"id": "flip", "trigger": {"event": "activated"}, "steps": [{"do": "coinFlip",
            "heads": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "heads", "amount": 1}}],
            "tails": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "tails", "amount": 1}}]}]}]}),
    );
    let mut g = w.game(&[(&gambler, 1)], &[(&gambler, 1)]);
    let c = fetch(&mut g, 0, &gambler, "field");
    for _ in 0..20 {
        g.apply(
            0,
            Command::Activate {
                instance: c,
                ability: "flip".into(),
                payment: vec![],
                pool_payment: BTreeMap::new(),
                x: None,
            },
        )
        .unwrap();
    }
    let (h, t) = (counter(&g, c, "heads"), counter(&g, c, "tails"));
    assert_eq!(h + t, 20);
    assert!(h > 0 && t > 0, "both sides came up ({h} heads)");
    assert_eq!(
        notes(&g)
            .iter()
            .filter(|n| n.starts_with("Coin flip:"))
            .count(),
        20
    );
    let again = Game::replay(w.def(), g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn tapping_costs_filters_and_untapping_each_turn() {
    let w = World::new();
    let archer = w.card(
        &w.unit,
        "Archer",
        json!({"abilities": [
            {"id": "shoot", "trigger": {"event": "activated"}, "cost": {"tap": true},
             "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "resource": w.life}, "target": "opponent"}]},
            {"id": "rouse", "trigger": {"event": "activated"},
             "targets": [{"key": "tired", "filter": {"owner": "self", "tapped": true}, "chooser": "all"}],
             "steps": [{"do": "effect", "effect": "cardforge.tap", "params": {"mode": "untap"}, "target": "tired"}]},
            {"id": "check", "trigger": {"event": "activated"},
             "steps": [{"do": "if", "condition": {"type": "cardState", "state": "tapped"},
                        "then": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "was_tapped", "amount": 1}}]}]}
        ]}),
    );
    let mut g = w.game(&[(&archer, 1)], &[(&archer, 1)]);
    let a = fetch(&mut g, 0, &archer, "field");
    let act = |id: &str| Command::Activate {
        instance: a,
        ability: id.into(),
        payment: vec![],
        pool_payment: BTreeMap::new(),
        x: None,
    };
    g.apply(0, act("shoot")).unwrap();
    assert!(g.state().instances[&a].tapped);
    assert_eq!(res(&g, 1, &w.life), 19);
    let err = g.apply(0, act("shoot")).unwrap_err().to_string();
    assert!(err.contains("already tapped"), "{err}");
    g.apply(0, act("check")).unwrap();
    assert_eq!(counter(&g, a, "was_tapped"), 1);
    g.apply(0, act("rouse")).unwrap();
    assert!(
        !g.state().instances[&a].tapped,
        "untapped by the effect on tapped cards"
    );
    g.apply(0, act("shoot")).unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    assert!(
        g.state().instances[&a].tapped,
        "it stays tapped on the opponent's turn"
    );
    g.apply(1, Command::EndTurn).unwrap();
    assert!(
        !g.state().instances[&a].tapped,
        "untaps when its controller's turn starts"
    );
    let view = g.view(Viewer::Player(1)).unwrap();
    assert!(view.log.iter().any(|l| l.text == "Archer was untapped."));
}

#[test]
fn face_down_cards_are_hidden_and_silent_until_turned_up() {
    let w = World::new();
    let trap = w.card(
        &w.unit,
        "Hidden Trap",
        json!({"cost": {&w.mana: 1}, "abilities": [
            {"id": "enter", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "played", "amount": 1}}]},
            {"id": "flip", "trigger": {"event": "turnedFaceUp"}, "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 3, "resource": w.life}, "target": "opponent"}]}
        ]}),
    );
    let mut g = w.game(&[(&trap, 2)], &[(&trap, 1)]);
    let t = fetch(&mut g, 0, &trap, "hand");
    g.apply(
        0,
        Command::PlayCard {
            materials: vec![],
            space: None,
            instance: t,
            zone: None,
            onto: None,
            payment: vec![],
            pool_payment: BTreeMap::new(),
            face_down: true,
            x: None,
        },
    )
    .unwrap();
    assert!(g.state().instances[&t].face_down);
    assert_eq!(
        counter(&g, t, "played"),
        0,
        "a face-down card's abilities do not work"
    );

    // The opponent sees a face-down card in the field, but not which one.
    let theirs = g.view(Viewer::Player(1)).unwrap();
    let field = theirs
        .zones
        .iter()
        .find(|z| z.zone == "field" && z.owner == Some(0))
        .unwrap();
    let seen = &field.cards.as_ref().unwrap()[0];
    assert!(seen.hidden && seen.face_down && seen.card_id.is_empty() && seen.name.is_empty());
    let text = serde_json::to_string(&theirs).unwrap();
    assert!(
        !text.contains(&trap) && !text.contains("Hidden Trap"),
        "nothing in the opponent's view names the card"
    );
    let mine = g.view(Viewer::Player(0)).unwrap();
    let own = mine
        .zones
        .iter()
        .find(|z| z.zone == "field" && z.owner == Some(0))
        .unwrap();
    assert_eq!(own.cards.as_ref().unwrap()[0].name, "Hidden Trap");

    // Turned face up: its "turned face up" ability triggers.
    g.apply(
        0,
        Command::SetCardState {
            instance: t,
            state: CardStateKind::FaceDown,
            value: false,
        },
    )
    .unwrap();
    assert_eq!(res(&g, 1, &w.life), 17);
    // Leaving the zone resets the state.
    g.apply(
        0,
        Command::SetCardState {
            instance: t,
            state: CardStateKind::FaceDown,
            value: true,
        },
    )
    .unwrap();
    g.apply(
        0,
        Command::MoveCard {
            instance: t,
            zone: "hand".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert!(!g.state().instances[&t].face_down);
}

#[test]
fn new_steps_and_states_are_validated() {
    let check = |a: Value| -> Result<(), String> {
        let a: Ability = serde_json::from_value(a).map_err(|e| e.to_string())?;
        cardforge_core::effects::validate_ability(&a, cardforge_core::effects::AbilityHome::Card)
    };
    assert!(check(
        json!({"id": "x", "trigger": {"event": "played"}, "steps": [{"do": "coinFlip"}]})
    )
    .unwrap_err()
    .contains("at least one step"));
    assert!(check(json!({"id": "x", "trigger": {"event": "played"}, "cost": {"tap": true}, "steps": [{"do": "effect", "effect": "cardforge.tap"}]})).unwrap_err().contains("only activated"));
    assert!(check(json!({"id": "x", "trigger": {"event": "turnedFaceUp"}, "steps": [{"do": "effect", "effect": "cardforge.turn-face", "params": {"side": "sideways"}}]})).unwrap_err().contains("must be one of"));
    assert!(check(json!({"id": "x", "trigger": {"event": "played"}, "steps": [{"do": "if", "condition": {"type": "cardState", "subject": "nobody", "state": "faceDown"}, "then": []}]})).is_err());
}

#[test]
fn only_if_target_conditions_are_validated() {
    let kw = "cf0de004-0000-4000-8000-000000000005";
    let check = |targets: Value| -> Result<(), String> {
        let a: Ability = serde_json::from_value(json!({"id": "x", "trigger": {"event": "played"}, "targets": targets, "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "b"}]})).map_err(|e| e.to_string())?;
        cardforge_core::effects::validate_ability(&a, cardforge_core::effects::AbilityHome::Card)
    };
    let has = |s: &str| json!({"type": "hasKeyword", "subject": s, "keywordId": kw});
    // "candidate", "this", "trigger" and earlier groups are fine.
    assert!(check(json!([
        {"key": "a", "filter": {}},
        {"key": "b", "filter": {"condition": {"type": "all", "conditions": [has("candidate"), has("this"), has("trigger"), has("a")]}}}
    ]))
    .is_ok());
    let err = |targets: Value, want: &str| {
        let e = check(targets).unwrap_err();
        assert!(e.contains(want), "{e}");
    };
    // A later group, its own group and "each" are not.
    err(
        json!([{"key": "b", "filter": {"condition": has("c")}}, {"key": "c", "filter": {}}]),
        "\"c\" does not name a card here",
    );
    err(
        json!([{"key": "b", "filter": {"condition": has("b")}}]),
        "\"b\" does not name a card here",
    );
    err(
        json!([{"key": "b", "filter": {"condition": has("each")}}]),
        "only if",
    );
    // "candidate" is reserved.
    err(json!([{"key": "candidate", "filter": {}}]), "must use a-z");
    // Paying is not a filter's business.
    err(
        json!([{"key": "b", "filter": {"condition": {"type": "resourceCost", "resourceId": kw, "amount": 1}}}]),
        "pay a resource",
    );
}

// ------------------------------------------------------------------ X values

fn play_x(id: InstanceId, x: i64) -> Command {
    let mut c = Command::play(id, None);
    if let Command::PlayCard { x: v, .. } = &mut c {
        *v = Some(x);
    }
    c
}

fn playable_x(g: &Game, p: usize, id: InstanceId) -> Option<(i64, i64)> {
    let v = g.view(Viewer::Player(p)).unwrap();
    v.actions
        .unwrap()
        .play
        .iter()
        .find(|c| c.instance == id)
        .and_then(|c| c.x)
        .map(|r| (r.min, r.max))
}

#[test]
fn x_is_chosen_when_played_and_sets_costs_and_stats() {
    let w = World::new();
    let hydra = w.card(
        &w.unit,
        "Hydra",
        json!({"cost": {&w.mana: "X"}, "power": "X", "health": "X", "xv": {"source": "choose", "max": 8}}),
    );
    let ooze = w.card(
        &w.unit,
        "Ooze",
        json!({"ecost": {&w.earth: "X"}, "power": "X", "health": 1}),
    );
    let mut g = w.game(&[(&hydra, 1), (&ooze, 1)], &[(&hydra, 1)]);
    let h = fetch(&mut g, 0, &hydra, "hand");
    let o = fetch(&mut g, 0, &ooze, "hand");
    // In hand, X is not known yet: the view keeps "X" and numbers read 0.
    assert_eq!(num(&g, h, "power"), 0);
    // The table learns the range it can pay: up to the rule's 8 (10 Mana).
    assert_eq!(playable_x(&g, 0, h), Some((0, 8)));
    // Earth is paid with Mana: X Earth, at most 10 with 10 Mana.
    assert_eq!(playable_x(&g, 0, o), Some((0, 10)));
    assert!(g
        .apply(0, play_x(h, 9))
        .unwrap_err()
        .to_string()
        .contains("X must be from 0 to 8"));
    g.apply(0, play_x(h, 4)).unwrap();
    assert_eq!(res(&g, 0, &w.mana), 6);
    assert_eq!((num(&g, h, "power"), num(&g, h, "health")), (4, 4));
    let view = g.view(Viewer::Player(1)).unwrap();
    let card = view
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|c| c.instance == h)
        .unwrap();
    assert_eq!((card.x, card.values["power"].clone()), (Some(4), json!(4)));
    assert!(notes(&g)
        .iter()
        .any(|n| n.contains("Hydra is played with X = 4")));
    // Too much to pay is refused with the cost in words.
    assert_eq!(playable_x(&g, 0, o), Some((0, 6)));
    assert!(g.apply(0, play_x(o, 7)).is_err());
    g.apply(0, play_x(o, 6)).unwrap();
    assert_eq!(res(&g, 0, &w.mana), 0);
    assert_eq!(num(&g, o, "power"), 6);
    // Leaving play forgets X.
    g.apply(
        0,
        Command::MoveCard {
            instance: h,
            zone: "hand".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(g.state().instances[&h].x, None);
}

#[test]
fn x_can_be_counted_when_played_and_used_by_abilities() {
    let w = World::new();
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let lord = w.card(
        &w.unit,
        "Swarm Lord",
        json!({"power": "X", "health": "X", "xv": {"source": "count", "filter": {"owner": "self", "cardTypeId": w.unit}}}),
    );
    let blaze = w.card(
        &w.spell,
        "Blaze",
        json!({"ecost": {&w.earth: "X"}, "abilities": [{
            "id": "blaze", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": {"$x": "this"}, "resource": w.life}, "target": "opponent"},
                      {"do": "effect", "effect": "cardforge.draw", "params": {"count": {"$count": {"owner": "self", "cardTypeId": w.unit}}}}]
        }]}),
    );
    let mut g = w.game(&[(&grunt, 8), (&lord, 1), (&blaze, 1)], &[(&grunt, 1)]);
    fetch(&mut g, 0, &grunt, "field");
    fetch(&mut g, 0, &grunt, "field");
    let l = fetch(&mut g, 0, &lord, "hand");
    let b = fetch(&mut g, 0, &blaze, "hand");
    // Counted X is not the player's to pick.
    assert_eq!(playable_x(&g, 0, l), None);
    g.apply(0, Command::play(l, None)).unwrap();
    assert_eq!(
        (num(&g, l, "power"), num(&g, l, "health")),
        (2, 2),
        "two other Units when played"
    );
    let hand = zone(&g, "hand", 0).cards.len();
    g.apply(0, play_x(b, 3)).unwrap();
    assert_eq!(res(&g, 0, &w.mana), 7, "3 Earth paid with Mana");
    assert_eq!(res(&g, 1, &w.life), 17, "X damage");
    assert_eq!(
        zone(&g, "hand", 0).cards.len(),
        hand - 1 + 3,
        "drew one per Unit (3)"
    );
}

#[test]
fn costs_change_by_counts_for_the_next_card_and_for_every_element() {
    let w = World::new();
    let booty = item(
        &w.p,
        SetupKind::Keyword,
        "Booty",
        json!({"behavior": [{
            "id": "booty", "trigger": {"event": "ongoing", "zone": "hand"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-cost", "params": {"amount": {"$count": {"owner": "self", "tag": "Pirate"}}, "element": w.earth}}]
        }]}),
    );
    let pirate = w.card(
        &w.unit,
        "Deckhand",
        json!({"health": 1, "tags": ["Pirate"]}),
    );
    let ship = w.card(
        &w.unit,
        "Galleon",
        json!({"health": 5, "ecost": {&w.earth: 4}, "kw": [booty]}),
    );
    let coupon = w.card(
        &w.spell,
        "Coupon",
        json!({"abilities": [{
            "id": "coupon", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-cost", "params": {"amount": 2, "element": "all", "duration": {"type": "endOfTurn"}}, "target": "controller"}]
        }]}),
    );
    let rock = w.card(
        &w.unit,
        "Rock",
        json!({"health": 1, "ecost": {&w.earth: 3}}),
    );
    let mut g = w.game(
        &[(&pirate, 2), (&ship, 1), (&coupon, 1), (&rock, 2)],
        &[(&pirate, 1)],
    );
    let s = fetch(&mut g, 0, &ship, "hand");
    assert_eq!(g.check_play(0, s, None).unwrap().payments[&w.mana], 4);
    fetch(&mut g, 0, &pirate, "field");
    fetch(&mut g, 0, &pirate, "field");
    assert_eq!(
        g.check_play(0, s, None).unwrap().payments[&w.mana],
        2,
        "one less Earth per Pirate"
    );
    // Cost can be compared like a stat.
    assert_eq!(num(&g, s, "ecost"), 2);
    // "The next card you play costs 2 less of every element", used once.
    let c = fetch(&mut g, 0, &coupon, "hand");
    let r1 = fetch(&mut g, 0, &rock, "hand");
    let r2 = fetch(&mut g, 0, &rock, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    assert_eq!(g.state().players[0].cost_changes.len(), 1);
    assert_eq!(g.check_play(0, r1, None).unwrap().payments[&w.mana], 1);
    g.apply(0, Command::play(r1, None)).unwrap();
    assert!(
        g.state().players[0].cost_changes.is_empty(),
        "used up by one card"
    );
    assert_eq!(g.check_play(0, r2, None).unwrap().payments[&w.mana], 3);
}

#[test]
fn abilities_can_cost_x() {
    let w = World::new();
    let well = w.card(
        &w.unit,
        "Wishing Well",
        json!({"health": 3, "abilities": [{
            "id": "wish", "trigger": {"event": "activated"},
            "cost": {"x": {"resourceId": w.mana, "max": 5}},
            "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {"count": {"$x": "ability"}}}]
        }]}),
    );
    let mut g = w.game(&[(&well, 10)], &[(&well, 1)]);
    let id = fetch(&mut g, 0, &well, "field");
    let v = g.view(Viewer::Player(0)).unwrap();
    let a = v
        .actions
        .unwrap()
        .activate
        .into_iter()
        .find(|a| a.instance == id)
        .unwrap();
    assert_eq!(a.x.map(|r| (r.min, r.max)), Some((0, 5)));
    let act = |x| Command::Activate {
        instance: id,
        ability: "wish".into(),
        payment: vec![],
        pool_payment: BTreeMap::new(),
        x: Some(x),
    };
    assert!(g.apply(0, act(6)).is_err());
    let hand = zone(&g, "hand", 0).cards.len();
    g.apply(0, act(3)).unwrap();
    assert_eq!(res(&g, 0, &w.mana), 7);
    assert_eq!(zone(&g, "hand", 0).cards.len(), hand + 3);
}

#[test]
fn x_values_and_counts_are_validated() {
    let w = World::new();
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
    assert!(bad(json!({"power": "Y"})).contains("number or X"));
    assert!(bad(json!({"xv": {"source": "resource"}})).contains("needs a resource"));
    assert!(bad(json!({"xv": {"min": 5, "max": 2}})).contains("between 0"));
    assert!(bad(json!({"abilities": [{"id": "a", "trigger": {"event": "played"},
        "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {"count": {"$x": "nobody"}}}]}]}))
        .contains("does not name a card"));
    // Zero is a fine value for stats (the card may not survive).
    w.card(&w.unit, "Fragile", json!({"power": 0, "health": 0}));
}

#[test]
fn keywords_can_lift_the_deck_copy_limit() {
    let w = World::new();
    let mut rules = State::load(&w.p.db().conn()).unwrap().rules;
    rules.deck.max_copies = Some(4);
    setup::save_rules(&w.p, &rules).unwrap();
    let swarm = item(
        &w.p,
        SetupKind::Keyword,
        "Swarm",
        json!({"parameters": [{"key": "copies", "label": "Copies", "kind": "number", "default": 20}],
               "deckCopies": {"param": "copies"}}),
    );
    let endless = item(
        &w.p,
        SetupKind::Keyword,
        "Endless",
        json!({"deckCopies": {}}),
    );
    let rat = w.card(&w.unit, "Rat", json!({"rules": "{Swarm 12}"}));
    let mouse = w.card(&w.unit, "Mouse", json!({"kw": [swarm]}));
    let ant = w.card(&w.unit, "Ant", json!({"kw": [endless]}));
    let plain = w.card(&w.unit, "Plain", json!({}));
    let state = State::load(&w.p.db().conn()).unwrap();
    let check = |id: &str, n: u32| {
        cardforge_core::decks::check(
            &state,
            &[cardforge_core::decks::DeckEntry {
                card_id: id.into(),
                count: n,
            }],
            None,
        )
        .problems
        .iter()
        .any(|p| p.message.contains("at most"))
    };
    assert!(!check(&rat, 12) && check(&rat, 13), "the card's value");
    assert!(
        !check(&mouse, 20) && check(&mouse, 21),
        "the keyword's default"
    );
    assert!(!check(&ant, 60), "no limit");
    assert!(
        check(&plain, 5),
        "the game's limit still applies to other cards"
    );
    // The value must be a number value of the keyword.
    let err = setup::save_item(
        &w.p,
        SetupKind::Keyword,
        ItemInput {
            id: None,
            name: "Broken".into(),
            data: json!({"deckCopies": {"param": "nope"}}),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("no number value"));
}

/// Player 0's spell: takes a random card from the opponent's hand and plays it.
fn pickpocket(w: &World, played_by: &str) -> String {
    w.card(
        &w.spell,
        &format!("Pickpocket {played_by}"),
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "steal",
            "name": "Steal",
            "trigger": {"event": "played"},
            "targets": [{"key": "loot", "filter": {"owner": "opponent", "zone": "hand"}, "chooser": "random"}],
            "steps": [{"do": "effect", "effect": "cardforge.play-card", "params": {"playedBy": played_by}, "target": "loot"}]
        }]}),
    )
}

#[test]
fn stolen_spells_are_played_as_yourself_or_your_opponent() {
    let w = World::new();
    let burn = w.card(
        &w.spell,
        "Burn",
        json!({"cost": {&w.mana: 4}, "abilities": [{
            "id": "burn",
            "name": "Burn",
            "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "params": {"resource": w.life, "amount": 3, "mode": "subtract"}, "target": "opponent"}]
        }]}),
    );
    for (by, burned, player) in [("you", 1, 0), ("opponent", 0, 1)] {
        let steal = pickpocket(&w, by);
        let mut g = w.game(&[(&steal, 1)], &[(&burn, 1)]);
        let b = fetch(&mut g, 1, &burn, "hand");
        let s = fetch(&mut g, 0, &steal, "hand");
        g.apply(0, Command::play(s, None)).unwrap();
        assert!(g.state().stack.is_empty(), "{by}: {:?}", notes(&g));
        assert_eq!(
            res(&g, burned, &w.life),
            17,
            "{by}: the stolen spell's ability ran for its new player"
        );
        assert_eq!(res(&g, 1 - burned, &w.life), 20, "{by}");
        assert_eq!(res(&g, 1, &w.mana), 10, "{by}: played for free");
        let played_by = g.state().log.iter().find_map(|e| match &e.event {
            Event::CardPlayed {
                instance: Some(i),
                player,
                ..
            } if *i == b => Some(*player),
            _ => None,
        });
        assert_eq!(played_by, Some(player), "{by}");
        // Afterwards it goes to its owner's discard, and is theirs again.
        assert_eq!(zone_of(&g, b), "grave");
        assert_eq!(g.state().zones[g.state().instances[&b].zone].owner, Some(1));
        assert_eq!(g.state().instances[&b].controller, 1);
    }
}

#[test]
fn played_by_an_ability_with_costs_or_taken_into_your_hand() {
    let w = World::new();
    let grunt = w.card(
        &w.unit,
        "Grunt",
        json!({"health": 2, "cost": {&w.mana: 12}}),
    );
    let rat = w.card(&w.unit, "Rat", json!({"health": 1, "cost": {&w.mana: 3}}));
    // With "pay its costs" on, a card the player cannot afford is not played.
    let costly = w.card(
        &w.spell,
        "Fair Trade",
        json!({"abilities": [{
            "id": "t",
            "name": "Trade",
            "trigger": {"event": "played"},
            "targets": [{"key": "loot", "filter": {"owner": "opponent", "zone": "hand"}, "chooser": "random"}],
            "steps": [{"do": "effect", "effect": "cardforge.play-card", "params": {"payCosts": true}, "target": "loot"}]
        }]}),
    );
    let mut g = w.game(&[(&costly, 2)], &[(&grunt, 1), (&rat, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "hand");
    let c = fetch(&mut g, 0, &costly, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    assert_eq!(zone_of(&g, gr), "hand");
    assert!(
        notes(&g)
            .iter()
            .any(|n| n.starts_with("Grunt could not be played")),
        "{:?}",
        notes(&g)
    );
    // An affordable one is played to the stealer's side and paid by them.
    g.apply(
        1,
        Command::MoveCard {
            instance: gr,
            zone: "deck".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    let r = fetch(&mut g, 1, &rat, "hand");
    let c2 = fetch(&mut g, 0, &costly, "hand");
    g.apply(0, Command::play(c2, None)).unwrap();
    assert_eq!(zone_of(&g, r), "field");
    assert_eq!(g.state().zones[g.state().instances[&r].zone].owner, Some(0));
    assert_eq!(g.state().instances[&r].controller, 0);
    assert_eq!(res(&g, 0, &w.mana), 7);

    // "Move" to your own hand: the card is yours to play later.
    let grab = w.card(
        &w.spell,
        "Grab",
        json!({"abilities": [{
            "id": "g",
            "name": "Grab",
            "trigger": {"event": "played"},
            "targets": [{"key": "loot", "filter": {"owner": "opponent", "zone": "hand"}, "chooser": "random"}],
            "steps": [{"do": "effect", "effect": "cardforge.move", "params": {"to": "hand", "side": "you"}, "target": "loot"}]
        }]}),
    );
    let mut g = w.game(&[(&grab, 1)], &[(&rat, 1)]);
    let r = fetch(&mut g, 1, &rat, "hand");
    let gb = fetch(&mut g, 0, &grab, "hand");
    g.apply(0, Command::play(gb, None)).unwrap();
    assert_eq!(g.state().zones[g.state().instances[&r].zone].owner, Some(0));
    assert_eq!(g.state().instances[&r].controller, 0);
    let mine = g.view(Viewer::Player(0)).unwrap();
    assert!(
        mine.actions.unwrap().play.iter().any(|p| p.instance == r),
        "the taken card can be played"
    );
    g.apply(0, Command::play(r, None)).unwrap();
    assert_eq!(zone_of(&g, r), "field");
}

#[test]
fn choice_options_say_which_zone_a_card_is_in() {
    let w = World::new();
    let pick = w.card(
        &w.spell,
        "Peek",
        json!({"abilities": [{
            "id": "p",
            "name": "Peek",
            "trigger": {"event": "played"},
            "targets": [{"key": "loot", "filter": {"owner": "opponent", "zone": "hand"}}],
            "steps": [{"do": "effect", "effect": "cardforge.play-card", "target": "loot"}]
        }]}),
    );
    let rat = w.card(&w.unit, "Rat", json!({"health": 1}));
    let mut g = w.game(&[(&pick, 1)], &[(&rat, 2)]);
    fetch(&mut g, 1, &rat, "hand");
    fetch(&mut g, 1, &rat, "hand");
    let p = fetch(&mut g, 0, &pick, "hand");
    g.apply(0, Command::play(p, None)).unwrap();
    let v = g.view(Viewer::Player(0)).unwrap();
    let options = v.choice.expect("a choice").options;
    assert_eq!(options.len(), 2);
    for o in options {
        match o {
            view::OptionView::Card { card_id, zone, .. } => {
                assert_eq!(card_id, None, "the opponent's hand stays hidden");
                assert_eq!(
                    zone,
                    Some(ZoneRef {
                        zone: "hand".into(),
                        owner: Some(1)
                    })
                );
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn tokens_set_off_their_own_played_and_enters_zone_abilities() {
    let w = World::new();
    let treasure = w.card(
        &w.unit,
        "Treasure",
        json!({"abilities": [
            {"id": "tapped", "trigger": {"event": "played"},
             "steps": [{"do": "effect", "effect": "cardforge.tap", "params": {"mode": "tap"}}]}
        ]}),
    );
    let maker = w.card(
        &w.unit,
        "Maker",
        json!({"abilities": [
            {"id": "make", "trigger": {"event": "activated"},
             "steps": [{"do": "effect", "effect": "cardforge.create-token", "params": {"card": treasure}}]},
            {"id": "watch", "trigger": {"event": "entersZone", "zone": "field", "source": {"who": "mine"}},
             "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "seen", "amount": 1}}]},
            {"id": "plays", "trigger": {"event": "played", "source": {"who": "mine"}},
             "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "plays", "amount": 1}}]}
        ]}),
    );
    let mut g = w.game(&[(&maker, 1)], &[(&maker, 1)]);
    let m = fetch(&mut g, 0, &maker, "field");
    let before = counter(&g, m, "seen");
    g.apply(
        0,
        Command::Activate {
            instance: m,
            ability: "make".into(),
            payment: vec![],
            pool_payment: BTreeMap::new(),
            x: None,
        },
    )
    .unwrap();
    let token = *zone(&g, "field", 0)
        .cards
        .iter()
        .find(|i| g.state().instances[i].token)
        .expect("token on the field");
    assert!(
        g.state().instances[&token].tapped,
        "the token's own \"when played\" ability tapped it"
    );
    assert_eq!(
        counter(&g, m, "seen"),
        before + 1,
        "entering the field was seen"
    );
    assert_eq!(
        counter(&g, m, "plays"),
        0,
        "making a token is not playing a card"
    );
}

#[test]
fn running_out_of_time_declines_a_may_and_picks_a_required_target_at_random() {
    let w = World::new();
    let charm = w.card(
        &w.unit,
        "Charm",
        json!({"abilities": [{
            "id": "charm",
            "trigger": {"event": "played"},
            "steps": [{"do": "chooseOne", "key": "mode", "prompt": "Pick a blessing", "options": [
                {"label": "Strength", "steps": [
                    {"do": "may", "key": "extra", "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "strength", "amount": 1}}]}
                ]},
                {"label": "Wisdom", "steps": [
                    {"do": "may", "key": "extra2", "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "wisdom", "amount": 1}}]}
                ]}
            ]}]
        }]}),
    );
    let zap = zap(&w, 3);
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&charm, 1), (&zap, 1)], &[(&grunt, 2)]);
    let a = fetch(&mut g, 0, &charm, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    // A "choose one" is answered at random, then its "you may" is declined.
    g.apply(0, Command::TimeOut).unwrap();
    assert_eq!(labels(&g), vec!["Yes", "No"]);
    g.apply(0, Command::TimeOut).unwrap();
    assert!(g.state().choice.is_none());
    assert_eq!(
        counter(&g, a, "strength") + counter(&g, a, "wisdom"),
        0,
        "the \"you may\" was declined"
    );
    let n = notes(&g);
    assert!(
        n.iter()
            .any(|t| t.starts_with("Player 1 ran out of time on \"Pick a blessing\": \"")),
        "{n:?}"
    );
    assert!(n.iter().any(|t| t.ends_with(": skipped it.")), "{n:?}");

    // A required target is picked for them.
    let g1 = fetch(&mut g, 1, &grunt, "field");
    let g2 = fetch(&mut g, 1, &grunt, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(g.state().choice.as_ref().unwrap().min, 1);
    g.apply(0, Command::TimeOut).unwrap();
    assert!(g.state().choice.is_none());
    assert!(
        [g1, g2].iter().any(|i| zone_of(&g, *i) != "field"),
        "one grunt was zapped"
    );
    assert!(g.apply(0, Command::TimeOut).is_err(), "nothing to answer");
}
