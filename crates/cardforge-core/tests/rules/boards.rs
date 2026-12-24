//! Scenario boards with markets, match-wide states, memories and steps that
//! wait for later.

use crate::combat::set_combat;
use crate::markets::{market, save, shared};
use crate::spaces::{at, lanes};
use crate::world::*;
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::board::capture;
use cardforge_core::engine::card_tests::{differences, outcomes};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::setup;
use cardforge_core::setup::scenario::{ScenarioData, ScenarioSnapshot};
use serde_json::{json, Value};

pub fn from_board(w: &World, data: ScenarioData) -> Game {
    let def = w.def();
    let players = def.rules.players as usize;
    Game::new(
        def,
        MatchSetup {
            format: None,
            secondary: vec![],
            seed: 3,
            decks: vec![vec![]; players],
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
            background: Default::default(),
        },
    )
    .unwrap()
}

pub fn read(data: Value) -> ScenarioData {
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

/// Lanes and the combat system, with a card ready to attack in lane 3 and
/// one that came into play this turn.
fn lane_fight(w: &World) -> (String, Value) {
    set_combat(w, json!({}), lanes(3, 1)).unwrap();
    let c = w.card(&w.unit, "Guard", json!({"power": 2, "health": 3}));
    let board = json!({"phase": "main", "turn": 5, "cards": [
        {"cardId": c, "zone": "field", "place": {"column": 2, "row": 0, "side": 0}},
        {"cardId": c, "zone": "field", "justArrived": true},
        // These spaces are not on the board, or taken: the first free ones.
        {"cardId": c, "zone": "field", "player": 1, "place": {"column": 7, "row": 0, "side": 1}},
        {"cardId": c, "zone": "field", "player": 1, "place": {"column": 2, "row": 0, "side": 0}},
    ]});
    (c, board)
}

#[test]
fn cards_stand_where_the_scenario_puts_them() {
    let w = World::new();
    let (_, board) = lane_fight(&w);
    let mut g = from_board(&w, read(board));
    let ids = |g: &Game, p| zone(g, "field", p).cards.clone();
    let (mine, theirs) = (ids(&g, 0), ids(&g, 1));
    assert_eq!(
        [mine[0], mine[1], theirs[0], theirs[1]].map(|i| at(&g, i)),
        [Some((2, 0)), Some((0, 0)), Some((0, 0)), Some((1, 0))]
    );
    let hit = |instance| Command::Attack {
        instance,
        target: Some(TargetValue::Player { player: 1 }),
    };
    let saved = capture(g.def(), g.state()).unwrap();
    assert_eq!(
        saved
            .cards
            .iter()
            .map(|c| c.just_arrived)
            .collect::<Vec<_>>(),
        [false, true, false, false]
    );
    // The saved board stands the same way.
    let again = from_board(&w, saved);
    for p in 0..2 {
        let place = |g: &Game| ids(g, p).into_iter().map(|i| at(g, i)).collect::<Vec<_>>();
        assert_eq!(place(&again), place(&g));
    }
    let e = g.apply(0, hit(mine[1])).unwrap_err().to_string();
    assert!(e.contains("arrived this turn"), "{e}");
    let before = outcomes(&g);
    g.apply(0, hit(mine[0])).unwrap();
    assert!(capture(g.def(), g.state())
        .unwrap_err()
        .contains("an attack"));
    check_replay(&g);

    // A card test notices a card that stands somewhere else.
    let mut moved = before.clone();
    moved.cards.get_mut(&mine[0]).unwrap().place = Some(Space {
        column: 1,
        row: 0,
        side: Some(0),
    });
    assert_eq!(
        differences(g.def(), &moved, &before),
        ["Guard (Player 1) stands on Lane 3, not Lane 2."]
    );
}

#[test]
fn the_coach_helps_with_attacks_and_blocks() {
    let w = World::new();
    let (_, mut board) = lane_fight(&w);
    board["cards"].as_array_mut().unwrap().truncate(1);
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.win_conditions = serde_json::from_value(
        json!([{"type": "resourceAtOrBelow", "resourceId": w.life, "value": 0}]),
    )
    .unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
    let id = item(&w.p, setup::model::SetupKind::Scenario, "Lane fight", board);
    let mut b = Bench::start(
        &w.p,
        &Registry {
            effects: vec![],
            conflicts: vec![],
        },
        BenchSetup {
            scenario: Some(id),
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![vec![]; 2],
            seed: Some(3),
            first_player: None,
            developer: false,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    let mut said = vec![];
    for _ in 0..3 {
        let Some(job) = b.coach_job(0) else { break };
        let tip = b.coach_tip(job.run()).unwrap();
        said.push(tip.text);
        b.apply(0, tip.command, Viewer::Player(0)).unwrap();
    }
    assert_eq!(said[0], "Attack Player 2 with Guard", "{said:?}");
    assert_eq!(said[1], "Attack with the cards picked so far", "{said:?}");
}
