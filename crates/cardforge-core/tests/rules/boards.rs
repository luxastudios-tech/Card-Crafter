//! Scenario boards with markets, match-wide states, memories and steps that
//! wait for later.

use crate::markets::{market, save, shared};
use crate::world::*;
use cardforge_core::engine::board::capture;
use cardforge_core::engine::*;
use cardforge_core::setup;
use cardforge_core::setup::scenario::{ScenarioData, ScenarioSnapshot};
use serde_json::{json, Value};

fn from_board(w: &World, data: ScenarioData) -> Game {
    Game::new(
        w.def(),
        MatchSetup {
            format: None,
            secondary: vec![],
            seed: 3,
            decks: vec![vec![]; 2],
            first_player: None,
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            board: Some(Box::new(ScenarioSnapshot {
                id: String::new(),
                name: "Board".into(),
                data,
            })),
        },
    )
    .unwrap()
}

fn read(data: Value) -> ScenarioData {
    serde_json::from_value(data).unwrap()
}

fn with_weather(w: &World) {
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.states = serde_json::from_value(json!([
        {"id": "weather", "name": "Weather", "values": [{"id": "sun", "name": "Sun"}, {"id": "rain", "name": "Rain"}]}
    ]))
    .unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
}

#[test]
fn a_market_opens_on_a_board_unless_its_cards_are_placed() {
    let w = World::new();
    let gem = w.card(&w.unit, "Gem", json!({"power": 3}));
    save(
        &w,
        json!([market(&w, json!({"cards": [{"cardId": gem, "count": 5}]}))]),
    )
    .unwrap();
    let g = from_board(&w, read(json!({"phase": "main"})));
    assert_eq!(
        (shared(&g, "row").len(), shared(&g, "supply").len()),
        (3, 2)
    );
    check_replay(&g);

    let mut g = from_board(
        &w,
        read(json!({"phase": "main", "cards": [{"cardId": gem, "zone": "row", "player": 1}]})),
    );
    let row = shared(&g, "row");
    assert_eq!((row.len(), shared(&g, "supply").len()), (1, 0));
    assert!(g.state().instances[&row[0]].common, "it is for sale");
    let saved = capture(g.def(), g.state()).unwrap();
    assert_eq!(saved.cards.len(), 1);
    g.apply(0, Command::Buy { instance: row[0] }).unwrap();
    assert_eq!(g.state().instances[&row[0]].owner, 0);
    assert_eq!(zone_of(&g, row[0]), "grave");
    check_replay(&g);
}

#[test]
fn states_and_memories_come_along_with_a_saved_board() {
    let w = World::new();
    with_weather(&w);
    let friend = w.card(&w.unit, "Friend", json!({"health": 5}));
    let keeper = w.card(
        &w.unit,
        "Keeper",
        json!({"abilities": [
            {"id": "hold", "trigger": {"event": "activated"}, "targets": [{"key": "it", "filter": {"cardId": friend}}],
             "steps": [{"do": "remember", "key": "held", "what": {"kind": "targets", "of": "it"}}]},
            {"id": "mark", "trigger": {"event": "activated"},
             "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "held", "amount": 1}, "target": "memory:held"}]},
            {"id": "wait", "trigger": {"event": "activated"},
             "steps": [{"do": "later", "when": {"event": "turnEnds", "whose": "any"}, "steps": [counts("waited", json!(1))]}]}
        ]}),
    );
    let mut g = w.game(&[(&keeper, 1), (&friend, 3)], &[(&friend, 1)]);
    let k = fetch(&mut g, 0, &keeper, "field");
    let f = fetch(&mut g, 0, &friend, "field");
    fetch(&mut g, 0, &friend, "field");
    g.apply(
        0,
        Command::SetState {
            state: "weather".into(),
            value: 1,
        },
    )
    .unwrap();
    activate(&mut g, 0, k, "hold");
    if let Some(c) = g.state().choice.clone() {
        let n = c
            .options
            .iter()
            .position(|o| *o == TargetValue::Card { instance: f });
        g.apply(
            0,
            Command::Choose {
                options: vec![n.unwrap()],
            },
        )
        .unwrap();
    }
    let board = capture(g.def(), g.state()).unwrap();
    let mut again = from_board(&w, read(serde_json::to_value(&board).unwrap()));
    assert_eq!(again.state().states["weather"], 1);
    let of = |g: &Game, card: &str| -> Vec<InstanceId> {
        zone(g, "field", 0)
            .cards
            .iter()
            .copied()
            .filter(|i| g.state().instances[i].card_id == card)
            .collect()
    };
    let k2 = of(&again, &keeper)[0];
    activate(&mut again, 0, k2, "mark");
    let marked: Vec<i64> = of(&again, &friend)
        .iter()
        .map(|i| counter(&again, *i, "held"))
        .collect();
    let mut want: Vec<i64> = of(&g, &friend).iter().map(|i| (*i == f) as i64).collect();
    assert_eq!(marked, want);
    want.sort_unstable();
    assert_eq!(want, [0, 1]);
    check_replay(&again);

    // A step that waits belongs to this match, not to a board.
    activate(&mut g, 0, k, "wait");
    let e = capture(g.def(), g.state()).unwrap_err();
    assert!(e.contains("to do later"), "{e}");
    to_turn(&mut g, 2);
    assert!(capture(g.def(), g.state()).is_ok());
}
