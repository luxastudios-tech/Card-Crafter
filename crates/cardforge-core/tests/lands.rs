//! Card types with innate abilities, plays per turn, "tap after it
//! resolves", "using an ability taps the card" and "one of this card's
//! elements": together they make lands that tap for their element and pay
//! element costs, with one land per turn.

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
    fire: String,
    water: String,
    land: String,
    unit: String,
    golem: String,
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

/// The Land type's innate ability: tap to add 1 of this card's element.
fn tap_for_element() -> Value {
    json!({
        "id": "mana", "name": "Tap for mana",
        "trigger": {"event": "activated"},
        "cost": {"tap": true},
        "steps": [{"do": "effect", "effect": "cardforge.modify-pool", "target": "controller",
                   "params": {"element": {"$element": "this"}, "amount": 1}}]
    })
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Lands", "").unwrap();
        let rules: GameRules = serde_json::from_value(json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "lands", "name": "Lands", "role": "play"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"}
            ],
            "phases": [{"id": "main", "name": "Main"}, {"id": "end", "name": "End"}],
            "setup": {"startingHand": 0}
        }))
        .unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let pool = json!({"starting": 0, "max": null, "emptyAtPhase": "end"});
        let fire = item(
            &p,
            SetupKind::Element,
            "Fire",
            json!({"color": "#ff0000", "pool": pool}),
        );
        let water = item(
            &p,
            SetupKind::Element,
            "Water",
            json!({"color": "#0000ff", "pool": pool}),
        );
        let land = item(
            &p,
            SetupKind::CardType,
            "Land",
            json!({
                "fields": [{"id": "element", "label": "Element", "kind": "element", "multiple": true}],
                "restrictions": {"playZones": ["lands"], "maxPlaysPerTurn": 1},
                "abilities": [tap_for_element()]
            }),
        );
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({
                "fields": [
                    {"id": "cost", "label": "Cost", "kind": "elementCost"},
                    {"id": "abilities", "label": "Abilities", "kind": "abilities"}
                ],
                "restrictions": {"playZones": ["field"]}
            }),
        );
        // Every activated ability of a Golem taps it.
        let golem = item(
            &p,
            SetupKind::CardType,
            "Golem",
            json!({
                "fields": [{"id": "abilities", "label": "Abilities", "kind": "abilities"}],
                "restrictions": {"playZones": ["field"]},
                "abilitiesTap": true
            }),
        );
        World {
            _dir: dir,
            p,
            fire,
            water,
            land,
            unit,
            golem,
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

    fn game(&self, a: &[(&str, usize)]) -> Game {
        let state = State::load(&self.p.db().conn()).unwrap();
        let def = Arc::new(GameDef::from_state(&state).unwrap());
        let list = |d: &[(&str, usize)]| {
            d.iter()
                .flat_map(|(c, n)| vec![c.to_string(); *n])
                .collect::<Vec<_>>()
        };
        Game::new(
            def,
            MatchSetup {
                board: None,
                format: None,
                secondary: vec![],
                seed: 3,
                decks: vec![list(a), list(a)],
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

fn fetch(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
    let id = *g
        .state()
        .zones
        .iter()
        .find(|z| z.zone_id == "deck" && z.owner == Some(p))
        .unwrap()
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

fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

fn activate(id: InstanceId, ability: &str) -> Command {
    Command::Activate {
        instance: id,
        ability: ability.into(),
        payment: vec![],
        pool_payment: BTreeMap::new(),
        x: None,
    }
}

/// A card anywhere in a match view.
fn find_card(v: &Value, id: InstanceId) -> Option<&Value> {
    match v {
        Value::Object(m)
            if m.get("instance") == Some(&json!(id)) && m.contains_key("activated") =>
        {
            Some(v)
        }
        Value::Object(m) => m.values().find_map(|x| find_card(x, id)),
        Value::Array(l) => l.iter().find_map(|x| find_card(x, id)),
        _ => None,
    }
}

fn pool(g: &Game, p: usize, e: &str) -> i64 {
    g.state().players[p].pools.get(e).copied().unwrap_or(0)
}

#[test]
fn a_land_taps_for_its_element_and_pays_for_a_card() {
    let w = World::new();
    let mountain = w.card(&w.land, "Mountain", json!({"element": [w.fire]}));
    let imp = w.card(&w.unit, "Imp", json!({"cost": {(w.fire.clone()): 1}}));
    let mut g = w.game(&[(&mountain, 2), (&imp, 2)]);
    let l = fetch(&mut g, 0, &mountain, "hand");
    let i = fetch(&mut g, 0, &imp, "hand");

    // No Fire yet: the Imp cannot be played.
    let err = g.apply(0, Command::play(i, None)).unwrap_err().to_string();
    assert!(err.contains("element cost"), "{err}");

    // In the hand its ability is shown, but cannot be used there.
    let only_in = |g: &Game| {
        let view = serde_json::to_value(g.view(Viewer::Developer).unwrap()).unwrap();
        find_card(&view, l).unwrap()["activated"][0]["onlyIn"].clone()
    };
    assert_eq!(only_in(&g), json!("play"));
    let err = g.apply(0, activate(l, "mana")).unwrap_err().to_string();
    assert_eq!(
        err,
        "cannot use this ability: it can only be used while the card is in play"
    );

    g.apply(0, Command::play(l, None)).unwrap();
    assert_eq!(zone_of(&g, l), "lands", "lands go to their own zone");
    assert_eq!(only_in(&g), Value::Null);
    // The ability comes from the card type, not the card.
    let view = g.view(Viewer::Developer).unwrap();
    assert!(
        serde_json::to_string(&view)
            .unwrap()
            .contains("Tap for mana"),
        "the land shows its innate ability"
    );
    g.apply(0, activate(l, "mana")).unwrap();
    assert_eq!(pool(&g, 0, &w.fire), 1);
    assert_eq!(pool(&g, 0, &w.water), 0);
    assert!(g.state().instances[&l].tapped, "tapping was the cost");
    let err = g.apply(0, activate(l, "mana")).unwrap_err().to_string();
    assert!(err.contains("already tapped"), "{err}");

    g.apply(0, Command::play(i, None)).unwrap();
    assert_eq!(zone_of(&g, i), "field");
    assert_eq!(pool(&g, 0, &w.fire), 0, "the Fire was spent");
}

#[test]
fn one_land_per_turn() {
    let w = World::new();
    let mountain = w.card(&w.land, "Mountain", json!({"element": [w.fire]}));
    let mut g = w.game(&[(&mountain, 3)]);
    let a = fetch(&mut g, 0, &mountain, "hand");
    let b = fetch(&mut g, 0, &mountain, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    let err = g.apply(0, Command::play(b, None)).unwrap_err().to_string();
    assert!(
        err.contains("you can play 1 Land card per turn, and you already did this turn"),
        "{err}"
    );
    // The actions list agrees.
    let view = g.view(Viewer::Player(0)).unwrap();
    let json = serde_json::to_value(&view.actions).unwrap();
    assert!(
        !json.to_string().contains(&format!("\"instance\":{b},")),
        "the second land is not offered: {json}"
    );
    // Next turn (after the opponent's) it can be played.
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    g.apply(0, Command::play(b, None)).unwrap();
    assert_eq!(zone_of(&g, b), "lands");
}

#[test]
fn a_dual_land_asks_which_element() {
    let w = World::new();
    let delta = w.card(&w.land, "Delta", json!({"element": [w.fire, w.water]}));
    let mut g = w.game(&[(&delta, 1)]);
    let d = fetch(&mut g, 0, &delta, "lands");
    g.apply(0, activate(d, "mana")).unwrap();
    let choice = g.state().choice.clone().expect("asked for an element");
    assert_eq!(choice.labels, vec!["Fire".to_string(), "Water".to_string()]);
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(pool(&g, 0, &w.water), 1);
    assert_eq!(pool(&g, 0, &w.fire), 0);
    // The pool empties at the End phase.
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(pool(&g, 0, &w.water), 0);
}

#[test]
fn tap_after_it_resolves() {
    let w = World::new();
    // Triggered: taps itself after its "when played" ability.
    let sleepy = w.card(
        &w.unit,
        "Sleepy",
        json!({"abilities": [{
            "id": "arrive", "name": "Arrive", "trigger": {"event": "played"}, "tapAfter": true,
            "steps": [{"do": "effect", "effect": "cardforge.draw", "target": "controller"}]
        }]}),
    );
    // Activated with no tap cost: usable while tapped, and taps after.
    let pinger = w.card(
        &w.unit,
        "Pinger",
        json!({"abilities": [{
            "id": "ping", "name": "Ping", "trigger": {"event": "activated"}, "tapAfter": true,
            "steps": [{"do": "effect", "effect": "cardforge.draw", "target": "controller"}]
        }]}),
    );
    let mut g = w.game(&[(&sleepy, 2), (&pinger, 2)]);
    let s = fetch(&mut g, 0, &sleepy, "hand");
    let p = fetch(&mut g, 0, &pinger, "field");
    g.apply(0, Command::play(s, None)).unwrap();
    assert!(g.state().instances[&s].tapped, "tapped after arriving");
    assert!(!g.state().instances[&p].tapped);
    g.apply(0, activate(p, "ping")).unwrap();
    assert!(g.state().instances[&p].tapped);
    g.apply(0, activate(p, "ping"))
        .expect("tapping after is not a cost, so it can be used again");
}

#[test]
fn a_card_type_can_make_every_ability_tap_the_card() {
    let w = World::new();
    let g1 = w.card(
        &w.golem,
        "Crusher",
        json!({"abilities": [{
            "id": "smash", "name": "Smash", "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.draw", "target": "controller"}]
        }]}),
    );
    let mut g = w.game(&[(&g1, 2)]);
    let c = fetch(&mut g, 0, &g1, "field");
    g.apply(0, activate(c, "smash")).unwrap();
    assert!(g.state().instances[&c].tapped);
    let err = g.apply(0, activate(c, "smash")).unwrap_err().to_string();
    assert!(err.contains("already tapped"), "{err}");
    // Untapped at the start of its next turn.
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    assert!(!g.state().instances[&c].tapped);
}

#[test]
fn innate_abilities_are_validated_and_do_not_block_deleting_the_type() {
    let w = World::new();
    // Card types have no keyword values.
    let err = setup::save_item(
        &w.p,
        SetupKind::CardType,
        ItemInput {
            id: None,
            name: "Bad".into(),
            data: json!({"abilities": [{
                "id": "x", "trigger": {"event": "activated"},
                "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {"count": {"$param": "n"}}}]
            }]}),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("innate abilities"), "{err}");
    // "One of a card's elements" is only for elements.
    let err = setup::save_item(
        &w.p,
        SetupKind::CardType,
        ItemInput {
            id: None,
            name: "Bad".into(),
            data: json!({"abilities": [{
                "id": "x", "trigger": {"event": "activated"},
                "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {"count": {"$element": "this"}}}]
            }]}),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("only an element"), "{err}");
    // A type whose own ability names it (Units attacking Units) can still be
    // deleted when no card uses it.
    let fighter = item(&w.p, SetupKind::CardType, "Fighter", json!({}));
    let mut data = json!({"abilities": [{
        "id": "hit", "trigger": {"event": "activated"},
        "targets": [{"key": "foe", "filter": {"owner": "opponent"}}],
        "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "foe"}]
    }]});
    data["abilities"][0]["targets"][0]["filter"]["cardTypeId"] = json!(fighter);
    setup::save_item(
        &w.p,
        SetupKind::CardType,
        ItemInput {
            id: Some(fighter.clone()),
            name: "Fighter".into(),
            data,
        },
    )
    .unwrap();
    setup::delete_item(&w.p, SetupKind::CardType, &fighter, true).unwrap();
}

/// Turn on "tap automatically" for the pool payment method.
fn auto_tap(w: &World) {
    let mut rules = State::load(&w.p.db().conn()).unwrap().rules;
    rules.element_payment = ElementPayment::Pool { auto_tap: true };
    setup::save_rules(&w.p, &rules).unwrap();
}

#[test]
fn auto_tap_pays_with_untapped_lands() {
    let w = World::new();
    auto_tap(&w);
    let mountain = w.card(&w.land, "Mountain", json!({"element": [w.fire]}));
    let lake = w.card(&w.land, "Lake", json!({"element": [w.water]}));
    let delta = w.card(&w.land, "Delta", json!({"element": [w.fire, w.water]}));
    let imp = w.card(
        &w.unit,
        "Imp",
        json!({"cost": {(w.fire.clone()): 1, "any": 1}}),
    );
    let mut g = w.game(&[(&mountain, 2), (&lake, 1), (&delta, 1), (&imp, 2)]);
    let m = fetch(&mut g, 0, &mountain, "lands");
    let d = fetch(&mut g, 0, &delta, "lands");
    let l = fetch(&mut g, 0, &lake, "lands");
    let i = fetch(&mut g, 0, &imp, "hand");

    // The actions list offers the Imp although the pools are empty.
    let view = g.view(Viewer::Player(0)).unwrap();
    assert!(
        view.actions
            .as_ref()
            .unwrap()
            .play
            .iter()
            .any(|p| p.instance == i),
        "the Imp can be played by tapping lands"
    );
    g.apply(0, Command::play(i, None)).unwrap();
    assert_eq!(zone_of(&g, i), "field");
    // Fire comes from the Mountain (single-element first); "any" from the
    // next single-element land, so the flexible Delta stays untapped.
    assert!(g.state().instances[&m].tapped);
    assert!(g.state().instances[&l].tapped);
    assert!(!g.state().instances[&d].tapped, "the dual land is kept");
    assert_eq!(pool(&g, 0, &w.fire), 0);
    assert_eq!(pool(&g, 0, &w.water), 0);
    let log = serde_json::to_string(&g.view(Viewer::Developer).unwrap()).unwrap();
    assert!(log.contains("was tapped automatically for 1 Fire"), "{log}");
}

#[test]
fn auto_tap_uses_the_pool_first_and_refuses_when_short() {
    let w = World::new();
    auto_tap(&w);
    let mountain = w.card(&w.land, "Mountain", json!({"element": [w.fire]}));
    let imp = w.card(&w.unit, "Imp", json!({"cost": {(w.fire.clone()): 2}}));
    let mut g = w.game(&[(&mountain, 3), (&imp, 2)]);
    let a = fetch(&mut g, 0, &mountain, "lands");
    let b = fetch(&mut g, 0, &mountain, "lands");
    let i = fetch(&mut g, 0, &imp, "hand");
    let j = fetch(&mut g, 0, &imp, "hand");
    // One Fire is in the pool already (tapped by hand).
    g.apply(0, activate(a, "mana")).unwrap();
    assert_eq!(pool(&g, 0, &w.fire), 1);
    g.apply(0, Command::play(i, None)).unwrap();
    assert!(
        g.state().instances[&b].tapped,
        "only the missing Fire was tapped for"
    );
    assert_eq!(pool(&g, 0, &w.fire), 0);
    // Nothing left: refused with the usual reason, and nothing was tapped.
    let err = g.apply(0, Command::play(j, None)).unwrap_err().to_string();
    assert!(err.contains("element cost"), "{err}");
}

#[test]
fn auto_tap_is_off_by_default_and_skips_lands_with_other_costs() {
    let w = World::new();
    let mountain = w.card(&w.land, "Mountain", json!({"element": [w.fire]}));
    let imp = w.card(&w.unit, "Imp", json!({"cost": {(w.fire.clone()): 1}}));
    // A unit whose ability adds Fire but also has a condition is never tapped for you.
    let shrine = w.card(
        &w.unit,
        "Shrine",
        json!({"abilities": [{
            "id": "pray", "name": "Pray", "trigger": {"event": "activated"},
            "cost": {"tap": true},
            "condition": {"type": "custom", "description": "Only at night"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-pool", "target": "controller",
                       "params": {"element": w.fire, "amount": 1}}]
        }]}),
    );
    let mut g = w.game(&[(&mountain, 1), (&imp, 1), (&shrine, 1)]);
    fetch(&mut g, 0, &mountain, "lands");
    let i = fetch(&mut g, 0, &imp, "hand");
    let err = g.apply(0, Command::play(i, None)).unwrap_err().to_string();
    assert!(err.contains("element cost"), "off by default: {err}");

    auto_tap(&w);
    let mut g = w.game(&[(&shrine, 1), (&imp, 1)]);
    fetch(&mut g, 0, &shrine, "field");
    let i = fetch(&mut g, 0, &imp, "hand");
    let err = g.apply(0, Command::play(i, None)).unwrap_err().to_string();
    assert!(
        err.contains("element cost"),
        "the Shrine is left alone: {err}"
    );
}

#[test]
fn a_colorless_land_fills_the_colorless_pool_which_pays_only_any() {
    let w = World::new();
    let wastes = w.card(&w.land, "Wastes", json!({}));
    let imp = w.card(&w.unit, "Imp", json!({"cost": {(w.fire.clone()): 1}}));
    let golem = w.card(&w.unit, "Golem", json!({"cost": {"any": 1}}));
    let mut g = w.game(&[(&wastes, 2), (&imp, 1), (&golem, 1)]);
    let l = fetch(&mut g, 0, &wastes, "lands");
    let i = fetch(&mut g, 0, &imp, "hand");
    let c = fetch(&mut g, 0, &golem, "hand");

    g.apply(0, activate(l, "mana")).unwrap();
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 1, "no element: colorless");
    assert!(g.state().choice.is_none(), "nothing to choose");
    // The view names it.
    let view = g.view(Viewer::Developer).unwrap();
    let names: Vec<&str> = view.players[0]
        .pools
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names, vec!["Fire", "Water", "Colorless"]);

    // Colorless cannot pay Fire, but pays "any".
    let err = g.apply(0, Command::play(i, None)).unwrap_err().to_string();
    assert!(err.contains("element cost"), "{err}");
    g.apply(0, Command::play(c, None)).unwrap();
    assert_eq!(zone_of(&g, c), "field");
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 0);
}

#[test]
fn effects_change_the_colorless_pool_and_it_follows_its_rules() {
    let w = World::new();
    let mut rules = State::load(&w.p.db().conn()).unwrap().rules;
    rules.colorless_pool = PoolSettings {
        starting: 1,
        max: Some(3),
        empty_at_phase: "end".into(),
    };
    rules.terms.colorless = "Neutral".into();
    setup::save_rules(&w.p, &rules).unwrap();
    let crystal = w.card(
        &w.unit,
        "Crystal",
        json!({"abilities": [{
            "id": "grow", "name": "Grow", "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-pool", "target": "controller",
                       "params": {"element": "any", "amount": 5}}]
        }]}),
    );
    let ogre = w.card(
        &w.unit,
        "Ogre",
        json!({"cost": {(w.fire.clone()): 1, "any": 2}}),
    );
    let mut g = w.game(&[(&crystal, 1), (&ogre, 1)]);
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 1, "starting amount");
    let c = fetch(&mut g, 0, &crystal, "field");
    let o = fetch(&mut g, 0, &ogre, "hand");
    g.apply(0, activate(c, "grow")).unwrap();
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 3, "capped at its maximum");
    let log = serde_json::to_string(&g.view(Viewer::Developer).unwrap()).unwrap();
    assert!(log.contains("Neutral pool went from 1 to 3"), "{log}");

    // Developer tools adjust it too; the generic part spends colorless first.
    g.apply(
        0,
        Command::AdjustPool {
            player: 0,
            element: w.fire.clone(),
            amount: 2,
        },
    )
    .unwrap();
    g.apply(0, Command::play(o, None)).unwrap();
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 1);
    assert_eq!(pool(&g, 0, &w.fire), 1, "Fire kept for what only it pays");

    g.apply(
        0,
        Command::AdjustPool {
            player: 0,
            element: ANY_ELEMENT.into(),
            amount: 1,
        },
    )
    .unwrap();
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 2);
    // It empties at its phase.
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 0);
}

#[test]
fn a_chosen_pool_payment_can_use_colorless() {
    let w = World::new();
    let ogre = w.card(&w.unit, "Ogre", json!({"cost": {"any": 2}}));
    let mut g = w.game(&[(&ogre, 1)]);
    let o = fetch(&mut g, 0, &ogre, "hand");
    for (e, n) in [
        (ANY_ELEMENT.to_string(), 1),
        (w.fire.clone(), 1),
        (w.water.clone(), 1),
    ] {
        g.apply(
            0,
            Command::AdjustPool {
                player: 0,
                element: e,
                amount: n,
            },
        )
        .unwrap();
    }
    let split = BTreeMap::from([(ANY_ELEMENT.to_string(), 1), (w.water.clone(), 1)]);
    let mut cmd = Command::play(o, None);
    if let Command::PlayCard { pool_payment, .. } = &mut cmd {
        *pool_payment = split;
    }
    g.apply(0, cmd).unwrap();
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 0);
    assert_eq!(pool(&g, 0, &w.water), 0);
    assert_eq!(pool(&g, 0, &w.fire), 1);
}

#[test]
fn auto_tap_uses_colorless_lands_for_any_first() {
    let w = World::new();
    auto_tap(&w);
    let mountain = w.card(&w.land, "Mountain", json!({"element": [w.fire]}));
    let wastes = w.card(&w.land, "Wastes", json!({}));
    let imp = w.card(
        &w.unit,
        "Imp",
        json!({"cost": {(w.fire.clone()): 1, "any": 1}}),
    );
    let mut g = w.game(&[(&mountain, 2), (&wastes, 1), (&imp, 1)]);
    let m1 = fetch(&mut g, 0, &mountain, "lands");
    let m2 = fetch(&mut g, 0, &mountain, "lands");
    let x = fetch(&mut g, 0, &wastes, "lands");
    let i = fetch(&mut g, 0, &imp, "hand");
    g.apply(0, Command::play(i, None)).unwrap();
    assert!(
        g.state().instances[&x].tapped,
        "the colorless land paid \"any\""
    );
    assert_eq!(
        [m1, m2]
            .iter()
            .filter(|m| g.state().instances[m].tapped)
            .count(),
        1,
        "one Mountain is kept"
    );
    let log = serde_json::to_string(&g.view(Viewer::Developer).unwrap()).unwrap();
    assert!(
        log.contains("was tapped automatically for 1 Colorless"),
        "{log}"
    );
}

/// A Unit whose ability taps it to add 1 of an element picked from `list`,
/// whatever the card's own element is.
fn prism(w: &World, name: &str, list: Value) -> Result<String, String> {
    cards::save(
        &w.p,
        CardInput::values_only(
            None,
            w.unit.clone(),
            name.into(),
            json!({"abilities": [{
                "id": "shine", "name": "Shine", "trigger": {"event": "activated"},
                "cost": {"tap": true},
                "steps": [{"do": "effect", "effect": "cardforge.modify-pool", "target": "controller",
                           "params": {"element": {"$chooseElement": list}, "amount": 1}}]
            }]})
            .as_object()
            .cloned()
            .unwrap(),
        ),
    )
    .map(|c| c.id)
    .map_err(|e| e.to_string())
}

#[test]
fn an_ability_offers_a_choice_of_listed_elements() {
    let w = World::new();
    let earth = item(
        &w.p,
        SetupKind::Element,
        "Earth",
        json!({"color": "#885500", "pool": {"starting": 0, "max": null}}),
    );
    let p = prism(&w, "Prism", json!([w.fire, w.water, earth])).unwrap();
    let mut g = w.game(&[(&p, 1)]);
    let c = fetch(&mut g, 0, &p, "field");
    g.apply(0, activate(c, "shine")).unwrap();
    let choice = g.state().choice.clone().expect("asked for an element");
    assert_eq!(
        choice.labels,
        vec!["Fire".to_string(), "Water".to_string(), "Earth".to_string()]
    );
    g.apply(0, Command::Choose { options: vec![2] }).unwrap();
    assert_eq!(pool(&g, 0, &earth), 1);
    assert_eq!(pool(&g, 0, &w.fire), 0);
    assert_eq!(pool(&g, 0, &w.water), 0);

    // A list of one element does not ask.
    let single = prism(&w, "Ember", json!([w.fire])).unwrap();
    let mut g = w.game(&[(&single, 1)]);
    let c = fetch(&mut g, 0, &single, "field");
    g.apply(0, activate(c, "shine")).unwrap();
    assert!(g.state().choice.is_none());
    assert_eq!(pool(&g, 0, &w.fire), 1);

    // The colorless pool can be one of the choices.
    let shard = prism(&w, "Shard", json!([w.water, ANY_ELEMENT])).unwrap();
    let mut g = w.game(&[(&shard, 1)]);
    let c = fetch(&mut g, 0, &shard, "field");
    g.apply(0, activate(c, "shine")).unwrap();
    let choice = g.state().choice.clone().expect("asked for an element");
    assert_eq!(
        choice.labels,
        vec!["Water".to_string(), "Colorless".to_string()]
    );
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(pool(&g, 0, ANY_ELEMENT), 1);
}

#[test]
fn listed_elements_are_validated_and_tapped_automatically() {
    let w = World::new();
    let err = prism(&w, "Empty", json!([])).unwrap_err();
    assert!(err.contains("pick at least one element"), "{err}");
    let err = prism(&w, "Odd", json!(["not-an-element"])).unwrap_err();
    assert!(err.contains("elements of the game"), "{err}");

    auto_tap(&w);
    let p = prism(&w, "Prism", json!([w.fire, w.water])).unwrap();
    let imp = w.card(&w.unit, "Imp", json!({"cost": {(w.water.clone()): 1}}));
    let mut g = w.game(&[(&p, 1), (&imp, 1)]);
    let c = fetch(&mut g, 0, &p, "field");
    let i = fetch(&mut g, 0, &imp, "hand");
    g.apply(0, Command::play(i, None)).unwrap();
    assert_eq!(zone_of(&g, i), "field");
    assert!(g.state().instances[&c].tapped, "the Prism paid the Water");
}
