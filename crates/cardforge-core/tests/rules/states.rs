//! Match-wide states: weather, day and night, a threat level.

use crate::world::*;
use cardforge_core::engine::*;
use cardforge_core::setup;
use cardforge_core::setup::model::*;
use serde_json::{json, Value};

fn with_states(w: &World, states: Value) -> Result<GameRules, String> {
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.states = serde_json::from_value(states).unwrap();
    setup::save_rules(&w.p, &rules).map_err(|e| e.to_string())
}

fn all_units(who: &str) -> Value {
    json!([{"key": "all", "kind": "card", "chooser": "all", "filter": {"owner": who}}])
}

fn on_all(effect: &str, params: Value) -> Value {
    json!({"do": "effect", "effect": effect, "params": params, "target": "all"})
}

fn weather(w: &World) -> Value {
    json!([
        {"id": "weather", "name": "Weather", "description": "Hits everyone.",
         "values": [
            {"id": "sun", "name": "Sunny"},
            {"id": "rain", "name": "Rain", "color": "#3366ff", "description": "Everyone is wet.", "abilities": [
                {"id": "wet", "trigger": {"event": "ongoing"}, "targets": all_units("any"),
                 "steps": [on_all("cardforge.modify-value", json!({"field": "power", "amount": -1}))]},
                {"id": "puddle", "trigger": {"event": "turnStarts", "whose": "any"},
                 "steps": [{"do": "effect", "effect": "cardforge.modify-resource",
                    "params": {"resource": w.life, "amount": -2}, "target": "controller"}]}
            ]},
            {"id": "storm", "name": "Storm", "abilities": [
                {"id": "strike", "trigger": {"event": "stateChanged", "state": "weather", "value": "storm"},
                 "targets": all_units("any"), "steps": [on_all("cardforge.damage", json!({"amount": 1, "field": "health"}))]}
            ]}
         ]},
        {"id": "threat", "name": "Threat", "start": 1, "min": 0, "max": 5,
         "advance": {"every": "round"},
         "abilities": [
            {"id": "arrive", "trigger": {"event": "entersZone", "zone": "field", "source": {"who": "any"}},
             "steps": [{"do": "effect", "effect": "cardforge.modify-resource",
                "params": {"resource": w.mana, "amount": {"$state": "threat"}}, "target": "controller"}]}
         ]}
    ])
}

fn shaman(w: &World) -> String {
    let set = |id: &str, state: &str, change: Value| {
        json!({"id": id, "name": id, "trigger": {"event": "activated"},
               "steps": [{"do": "setState", "state": state, "change": change}]})
    };
    w.card(
        &w.unit,
        "Shaman",
        json!({"health": 5, "power": 3, "abilities": [
            set("rain", "weather", json!({"kind": "value", "value": "rain"})),
            set("next", "weather", json!({"kind": "next"})),
            set("any", "weather", json!({"kind": "random"})),
            set("third", "weather", json!({"kind": "number", "value": 3})),
            set("up", "threat", json!({"kind": "add", "amount": 2})),
            set("much", "threat", json!({"kind": "number", "value": 99})),
            {"id": "watch", "trigger": {"event": "stateChanged", "state": "threat", "reaches": 3},
             "steps": [counts("watch", json!(1))]},
            {"id": "wetonly", "name": "wetonly", "trigger": {"event": "stateChanged", "state": "weather"},
             "condition": {"type": "matchState", "state": "weather", "value": "rain"},
             "steps": [counts("rainy", json!(1))]},
            {"id": "big", "trigger": {"event": "stateChanged", "state": "threat"},
             "condition": {"type": "matchState", "state": "threat", "comparison": "atLeast", "amount": 5},
             "steps": [counts("big", json!(1))]}
        ]}),
    )
}

fn at(g: &Game, id: &str) -> i64 {
    g.state().states[id]
}

#[test]
fn states_change_and_their_abilities_work_for_everyone() {
    let w = World::new();
    with_states(&w, weather(&w)).unwrap();
    let c = shaman(&w);
    let mut g = w.game(&[(&c, 3)], &[(&c, 3)]);
    assert_eq!((at(&g, "weather"), at(&g, "threat")), (0, 1));
    let a = fetch(&mut g, 0, &c, "field");
    let b = fetch(&mut g, 1, &c, "field");
    // The one whose card arrives is "you", not the player whose turn it is.
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (11, 11));

    activate(&mut g, 0, a, "rain");
    assert_eq!((num(&g, a, "power"), num(&g, b, "power")), (2, 2));
    assert_eq!((counter(&g, a, "rainy"), counter(&g, b, "rainy")), (1, 1));
    // Setting it to what it already is changes nothing.
    activate(&mut g, 0, a, "rain");
    assert_eq!(counter(&g, a, "rainy"), 1);
    let view = g.view(Viewer::Player(1)).unwrap();
    assert_eq!(view.states[0].text, "Rain");
    assert_eq!(view.states[0].color.as_deref(), Some("#3366ff"));
    assert_eq!(
        view.states[0].description,
        "Hits everyone.\nEveryone is wet."
    );
    assert_eq!(view.states[1].text, "1");
    assert!(view.log.iter().any(|l| l.text == "Weather is now Rain."));

    to_turn(&mut g, 2);
    assert_eq!((res(&g, 0, &w.life), res(&g, 1, &w.life)), (20, 18));
    assert_eq!(at(&g, "threat"), 1, "the round is not over");
    to_turn(&mut g, 3);
    assert_eq!((res(&g, 0, &w.life), res(&g, 1, &w.life)), (18, 18));
    assert_eq!(at(&g, "threat"), 2);

    // Storm: rain stops working, and what happens "when it becomes Storm" does.
    activate(&mut g, 0, a, "next");
    assert_eq!((num(&g, a, "power"), num(&g, a, "health")), (3, 4));
    assert_eq!(num(&g, b, "health"), 4);
    // After the last value comes the first.
    activate(&mut g, 0, a, "next");
    assert_eq!(at(&g, "weather"), 0);
    activate(&mut g, 0, a, "third");
    assert_eq!(at(&g, "weather"), 2);

    // The number passes 3 on its way to 4, and stops at its largest.
    activate(&mut g, 0, a, "up");
    assert_eq!((at(&g, "threat"), counter(&g, a, "watch")), (4, 1));
    activate(&mut g, 0, a, "much");
    assert_eq!((at(&g, "threat"), counter(&g, a, "watch")), (5, 1));
    assert_eq!(counter(&g, a, "big"), 1);
    for _ in 0..5 {
        activate(&mut g, 0, a, "any");
    }
    g.apply(
        0,
        Command::SetState {
            state: "threat".into(),
            value: -4,
        },
    )
    .unwrap();
    assert_eq!(at(&g, "threat"), 0);
    assert!(g
        .apply(
            0,
            Command::SetState {
                state: "nope".into(),
                value: 1
            }
        )
        .is_err());
    check_replay(&g);
}

#[test]
fn a_state_decides_costs_filters_and_who_wins() {
    let w = World::new();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.states = serde_json::from_value(json!([
        {"id": "doom", "name": "Doom", "max": 3, "advance": {"every": "turn", "by": 1}}
    ]))
    .unwrap();
    rules.win_conditions = serde_json::from_value(json!([
        {"type": "condition", "result": "lose", "condition": {"type": "all", "conditions": [
            {"type": "matchState", "state": "doom", "amount": 3},
            {"type": "turnOf", "owner": "self"}
        ]}}
    ]))
    .unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
    let c = w.card(&w.unit, "Bear", json!({"health": 1}));
    let mut g = w.game(&[(&c, 3)], &[(&c, 3)]);
    to_turn(&mut g, 3);
    assert_eq!((at(&g, "doom"), &g.state().status), (2, &Status::Playing));
    g.apply(0, Command::EndTurn).unwrap();
    assert!(matches!(&g.state().status, Status::Finished { winners, .. } if winners == &[0]));
    check_replay(&g);
}

#[test]
fn games_without_states_do_not_change() {
    let w = World::new();
    let c = w.card(&w.unit, "Bear", json!({"health": 1}));
    let g = w.game(&[(&c, 3)], &[(&c, 3)]);
    let rules = serde_json::to_value(&g.def().rules).unwrap();
    assert!(rules.get("states").is_none());
    assert!(serde_json::to_value(g.state())
        .unwrap()
        .get("states")
        .is_none());
    let view = serde_json::to_value(g.view(Viewer::Player(0)).unwrap()).unwrap();
    assert!(view.get("states").is_none());
}

#[test]
fn states_are_checked_and_protected() {
    let w = World::new();
    let one = |extra: Value| {
        let mut s = json!({"id": "s", "name": "S"});
        s.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        json!([s])
    };
    let ability = |a: Value| one(json!({"abilities": [a]}));
    for (states, want) in [
        (one(json!({"id": "No"})), "must start with a letter"),
        (one(json!({"name": " "})), "needs 1 to 40"),
        (one(json!({"min": 5, "max": 1})), "above the largest"),
        (one(json!({"max": 1, "start": 2})), "cannot be"),
        (
            one(json!({"values": [{"id": "a", "name": "A"}, {"id": "a", "name": "B"}]})),
            "two values",
        ),
        (
            json!([{"id": "a", "name": "A"}, {"id": "b", "name": "a"}]),
            "two states",
        ),
        (
            ability(json!({"id": "x", "trigger": {"event": "activated"}, "steps": []})),
            "pick a trigger",
        ),
        (
            ability(
                json!({"id": "x", "trigger": {"event": "played"}, "steps": [counts("a", json!(1))]}),
            ),
            "about any card",
        ),
        (
            ability(
                json!({"id": "x", "trigger": {"event": "turnStarts"}, "steps": [counts("a", json!(1))]}),
            ),
            "not a card",
        ),
        (
            ability(
                json!({"id": "x", "trigger": {"event": "turnStarts"}, "steps": [
                {"do": "setState", "state": "gone", "change": {"kind": "next"}}]}),
            ),
            "gone",
        ),
    ] {
        let e = with_states(&w, states).unwrap_err();
        assert!(e.contains(want), "{e} (wanted {want})");
    }

    with_states(&w, weather(&w)).unwrap();
    shaman(&w);
    let mut fewer = weather(&w);
    fewer.as_array_mut().unwrap().truncate(1);
    let e = with_states(&w, fewer).unwrap_err();
    assert!(e.contains("Shaman"), "{e}");
    let mut dry = weather(&w);
    dry[0]["values"].as_array_mut().unwrap().remove(1);
    let e = with_states(&w, dry).unwrap_err();
    assert!(e.contains("Shaman"), "{e}");
}
