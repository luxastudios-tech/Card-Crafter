//! Lanes and grids: where cards stand, moving, and what stands near what.

use crate::world::*;
use cardforge_core::engine::*;
use cardforge_core::setup;
use cardforge_core::setup::model::*;
use serde_json::{json, Value};

pub fn set_board(w: &World, board: Value) -> Result<(), String> {
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.board = serde_json::from_value(board).map_err(|e| e.to_string())?;
    setup::save_rules(&w.p, &rules)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn lanes(columns: u32, rows: u32) -> Value {
    json!({"layout": "lanes", "zone": "field", "columns": columns, "rows": rows})
}

pub fn grid(columns: u32, rows: u32) -> Value {
    json!({"layout": "grid", "zone": "field", "columns": columns, "rows": rows})
}

pub fn at(g: &Game, id: InstanceId) -> Option<(u32, u32)> {
    g.state().instances[&id].place.map(|p| (p.column, p.row))
}

/// Play a card from the hand to a space.
pub fn play_at(
    g: &mut Game,
    p: usize,
    card: &str,
    column: u32,
    row: u32,
) -> Result<InstanceId, EngineError> {
    let id = fetch(g, p, card, "hand");
    let mut c = Command::play(id, None);
    if let Command::PlayCard { space, .. } = &mut c {
        *space = Some(Space {
            column,
            row,
            side: None,
        });
    }
    g.apply(p, c).map(|_| id)
}

fn mover(w: &World, name: &str, step: Value) -> String {
    w.card(
        &w.unit,
        name,
        json!({"health": 3, "power": 1, "abilities": [
            {"id": "go", "trigger": {"event": "activated"}, "steps": [step]}
        ]}),
    )
}

#[test]
fn cards_take_spaces_in_lanes_and_a_full_side_takes_no_more() {
    let w = World::new();
    set_board(&w, lanes(2, 1)).unwrap();
    let c = w.card(&w.unit, "Guard", json!({"health": 2}));
    let maker = w.card(
        &w.unit,
        "Maker",
        json!({"health": 1, "abilities": [{"id": "make", "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.create-token", "target": "controller", "params": {"card": c}}]}]}),
    );
    let mut g = w.game(&[(&c, 4), (&maker, 2)], &[(&c, 4)]);
    let a = play_at(&mut g, 0, &c, 1, 0).unwrap();
    assert_eq!(at(&g, a), Some((1, 0)));
    assert_eq!(g.state().instances[&a].place.unwrap().side, Some(0));
    // That space is taken now, and there is no third lane.
    for column in [1, 2] {
        let e = play_at(&mut g, 0, &c, column, 0).unwrap_err().to_string();
        assert!(e.contains("can't go to"), "{e}");
    }
    let view = g.view(Viewer::Player(0)).unwrap();
    assert_eq!(view.board.as_ref().unwrap().names, ["Lane 1", "Lane 2"]);
    let play = &view.actions.unwrap().play[0];
    assert_eq!(play.spaces.len(), 1);
    // Without a pick a card takes the first free space.
    let b = fetch(&mut g, 0, &maker, "hand");
    g.apply(0, Command::play(b, None)).unwrap();
    assert_eq!(at(&g, b), Some((0, 0)));
    let extra = fetch(&mut g, 0, &c, "hand");
    let e = g.apply(0, Command::play(extra, None)).unwrap_err();
    assert!(e.to_string().contains("no free space"), "{e}");
    // The other side has spaces of its own.
    let o = fetch(&mut g, 1, &c, "field");
    assert_eq!(at(&g, o), Some((0, 0)));
    // A token made with every space taken waits, and takes the next one.
    activate(&mut g, 0, b, "make");
    let token = *g.state().instances.iter().find(|(_, i)| i.token).unwrap().0;
    assert_eq!(at(&g, token), None);
    g.apply(
        0,
        Command::MoveCard {
            instance: a,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!((at(&g, token), at(&g, a)), (Some((1, 0)), None));
    let lines: Vec<String> = g
        .view(Viewer::Player(1))
        .unwrap()
        .log
        .into_iter()
        .map(|l| l.text)
        .collect();
    assert!(
        lines.iter().any(|l| l == "Guard takes Lane 2."),
        "{lines:?}"
    );
    check_replay(&g);
}

#[test]
fn cards_move_as_far_as_their_ability_says() {
    let w = World::new();
    set_board(&w, lanes(4, 1)).unwrap();
    let c = mover(&w, "Runner", json!({"do": "moveOnBoard", "spaces": 1}));
    let swapper = mover(
        &w,
        "Swapper",
        json!({"do": "moveOnBoard", "swap": true, "optional": true}),
    );
    let watcher = w.card(
        &w.unit,
        "Watcher",
        json!({"health": 1, "abilities": [
            {"id": "seen", "trigger": {"event": "movedOnBoard", "source": {"who": "mine"}}, "steps": [counts("seen", json!(1))]}
        ]}),
    );
    let mut g = w.game(&[(&c, 3), (&swapper, 1), (&watcher, 1)], &[(&c, 1)]);
    let a = play_at(&mut g, 0, &c, 0, 0).unwrap();
    let b = play_at(&mut g, 0, &c, 1, 0).unwrap();
    // Boxed in at the edge: the ability is not offered.
    assert!(try_activate(&mut g, 0, a, "go")
        .unwrap_err()
        .to_string()
        .contains("no free space"));
    activate(&mut g, 0, b, "go");
    // Only one free space next to it: still the player's pick to make.
    let choice = g.state().choice.clone().unwrap();
    assert_eq!(choice.labels, ["Lane 3"]);
    let view = g.view(Viewer::Player(0)).unwrap().choice.unwrap();
    assert_eq!(view.spaces[0].unwrap().column, 2);
    assert!(g
        .view(Viewer::Player(1))
        .unwrap()
        .choice
        .unwrap()
        .spaces
        .is_empty());
    pick(&mut g, "Lane 3");
    assert_eq!(at(&g, b), Some((2, 0)));
    let s = play_at(&mut g, 0, &swapper, 3, 0).unwrap();
    let w2 = play_at(&mut g, 0, &watcher, 1, 0).unwrap();
    activate(&mut g, 0, s, "go");
    pick(&mut g, "Lane 1 (change places)");
    assert_eq!((at(&g, s), at(&g, a)), (Some((0, 0)), Some((3, 0))));
    // Both of them moved.
    assert_eq!(counter(&g, w2, "seen"), 2);
    activate(&mut g, 0, s, "go");
    pick(&mut g, "Leave it there");
    assert_eq!(at(&g, s), Some((0, 0)));
    check_replay(&g);
}

#[test]
fn filters_know_what_stands_near() {
    let w = World::new();
    set_board(&w, lanes(3, 2)).unwrap();
    let hit = |id: &str, filter: Value| {
        json!({"id": id, "trigger": {"event": "activated"},
            "targets": [{"key": "t", "chooser": "all", "filter": filter, "count": {"min": 0, "max": 20}}],
            "steps": [{"do": "effect", "effect": "cardforge.counter", "target": "t", "params": {"name": id, "amount": 1}}]})
    };
    let c = w.card(
        &w.unit,
        "Scout",
        json!({"health": 9, "abilities": [
            hit("lane", json!({"near": {"how": "sameLane"}})),
            hit("row", json!({"near": {"how": "sameRow"}})),
            hit("opposite", json!({"near": {"how": "opposite"}})),
            hit("next", json!({"near": {"how": "nextTo"}})),
            hit("within", json!({"near": {"how": "within", "spaces": 2}})),
            hit("third", json!({"lane": 3})),
            {"id": "buff", "trigger": {"event": "ongoing"},
             "targets": [{"key": "n", "chooser": "all", "filter": {"near": {"how": "nextTo"}}, "count": {"min": 0, "max": 20}}],
             "steps": [{"do": "effect", "effect": "cardforge.modify-value", "target": "n", "params": {"field": "health", "amount": 1}}]},
            {"id": "alone", "trigger": {"event": "activated"},
             "condition": {"type": "matching", "filter": {"near": {"how": "nextTo"}}, "comparison": "exactly", "count": 0},
             "steps": [counts("alone", json!(1))]}
        ]}),
    );
    let mut g = w.game(&[(&c, 5)], &[(&c, 5)]);
    let me = play_at(&mut g, 0, &c, 0, 0).unwrap();
    activate(&mut g, 0, me, "alone");
    let behind = play_at(&mut g, 0, &c, 0, 1).unwrap();
    let beside = play_at(&mut g, 0, &c, 1, 0).unwrap();
    let far = play_at(&mut g, 0, &c, 2, 1).unwrap();
    assert!(try_activate(&mut g, 0, me, "alone").is_err());
    // "Next to" gives each neighbor 1 health.
    assert_eq!((num(&g, me, "health"), num(&g, far, "health")), (11, 9));
    to_turn(&mut g, 2);
    let across_back = play_at(&mut g, 1, &c, 0, 1).unwrap();
    let across_front = play_at(&mut g, 1, &c, 0, 0).unwrap();
    to_turn(&mut g, 3);
    for a in ["lane", "row", "opposite", "next", "within", "third"] {
        activate(&mut g, 0, me, a);
    }
    let got = |name: &str| -> Vec<InstanceId> {
        [behind, beside, far, across_back, across_front, me]
            .into_iter()
            .filter(|i| counter(&g, *i, name) > 0)
            .collect()
    };
    assert_eq!(got("lane"), [behind, across_back, across_front]);
    assert_eq!(got("row"), [beside]);
    assert_eq!(got("opposite"), [across_front]);
    assert_eq!(got("next"), [behind, beside]);
    assert_eq!(got("within"), [behind, beside, across_back, across_front]);
    assert_eq!(got("third"), [far]);
    check_replay(&g);
}

#[test]
fn a_grid_is_shared_and_says_where_cards_can_be_put() {
    let w = World::new();
    let mut b = grid(3, 4);
    b["placement"] = json!({"kind": "ownRows", "rows": 1});
    set_board(&w, b.clone()).unwrap();
    let c = mover(&w, "Pawn", json!({"do": "moveOnBoard", "spaces": 3}));
    let ahead = w.card(
        &w.unit,
        "Lancer",
        json!({"health": 1, "abilities": [{"id": "poke", "trigger": {"event": "activated"},
            "targets": [{"key": "t", "filter": {"near": {"how": "opposite"}}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "target": "t", "params": {"field": "health", "amount": 1}}]}]}),
    );
    let mut g = w.game(&[(&c, 4), (&ahead, 1)], &[(&c, 4)]);
    // Player 1 sits at the bottom edge, Player 2 at the top.
    assert!(play_at(&mut g, 0, &c, 0, 0).is_err());
    let l = play_at(&mut g, 0, &ahead, 1, 3).unwrap();
    assert!(try_activate(&mut g, 0, l, "poke").is_err());
    to_turn(&mut g, 2);
    // An effect's card takes the middle of its own edge.
    let e = fetch(&mut g, 1, &c, "field");
    assert_eq!(at(&g, e), Some((1, 0)));
    activate(&mut g, 1, e, "go");
    pick(&mut g, "column 2, row 3");
    to_turn(&mut g, 3);
    activate(&mut g, 0, l, "poke");
    assert_eq!(num(&g, e, "health"), 2);
    check_replay(&g);

    // Next to a card of your own; the first one goes to your edge.
    b["placement"] = json!({"kind": "nextToOwn"});
    set_board(&w, b).unwrap();
    let mut g = w.game(&[(&c, 4)], &[(&c, 4)]);
    assert!(play_at(&mut g, 0, &c, 1, 2).is_err());
    play_at(&mut g, 0, &c, 1, 3).unwrap();
    assert!(
        play_at(&mut g, 0, &c, 0, 2).is_err(),
        "only a corner touches"
    );
    play_at(&mut g, 0, &c, 1, 2).unwrap();
}

#[test]
fn a_card_put_on_another_takes_its_space_and_stolen_cards_change_sides() {
    let w = World::new();
    set_board(&w, lanes(3, 1)).unwrap();
    let base = w.card(&w.unit, "Base", json!({"health": 2}));
    let evolve = item(
        &w.p,
        SetupKind::Requirement,
        "Evolve",
        json!({"condition": {"type": "placeOn", "filter": {"owner": "self", "cardId": base}}}),
    );
    let grown = item(
        &w.p,
        SetupKind::CardType,
        "Grown",
        json!({"fields": unit_fields(), "requirementIds": [evolve], "restrictions": {"playZones": ["field"]}}),
    );
    let big = w.card(&grown, "Big", json!({"health": 5}));
    let thief = w.card(
        &w.unit,
        "Thief",
        json!({"health": 1, "abilities": [{"id": "steal", "trigger": {"event": "activated"},
            "targets": [{"key": "t", "filter": {"owner": "opponent"}}],
            "steps": [{"do": "effect", "effect": "cardforge.gain-control", "target": "t", "params": {"duration": {"type": "endOfTurn"}}}]}]}),
    );
    let mut g = w.game(&[(&base, 2), (&big, 1), (&thief, 1)], &[(&base, 3)]);
    let b = play_at(&mut g, 0, &base, 2, 0).unwrap();
    let up = fetch(&mut g, 0, &big, "hand");
    let mut c = Command::play(up, None);
    if let Command::PlayCard { onto, .. } = &mut c {
        *onto = Some(b);
    }
    g.apply(0, c).unwrap();
    assert_eq!((at(&g, up), at(&g, b)), (Some((2, 0)), None));

    let theirs = fetch(&mut g, 1, &base, "field");
    let t = play_at(&mut g, 0, &thief, 0, 0).unwrap();
    activate(&mut g, 0, t, "steal");
    let p = g.state().instances[&theirs].place.unwrap();
    assert_eq!((p.side, p.column), (Some(0), 1));
    to_turn(&mut g, 2);
    let p = g.state().instances[&theirs].place.unwrap();
    assert_eq!((p.side, p.column), (Some(1), 0));
    check_replay(&g);
}

#[test]
fn boards_are_checked_and_old_games_have_none() {
    let w = World::new();
    let text = serde_json::to_string(&setup::get_rules(w.p.db()).unwrap()).unwrap();
    assert!(!text.contains("\"board\"") && !text.contains("\"system\""));
    let c = w.card(&w.unit, "Card", json!({"health": 1}));
    let g = w.game(&[(&c, 3)], &[(&c, 3)]);
    let state = serde_json::to_string(g.state()).unwrap();
    for word in ["\"place\"", "\"arrived\"", "\"fight\"", "\"spaces\""] {
        assert!(!state.contains(word), "{word}");
    }
    for (board, want) in [
        (json!({"zone": "nope"}), "needs a zone"),
        (json!({"zone": "hand"}), "Play role"),
        (lanes(8, 1), "2 to 7 lanes"),
        (lanes(3, 5), "1 to 4 spaces"),
        (grid(9, 4), "2 to 8 columns"),
    ] {
        let e = set_board(&w, board).unwrap_err();
        assert!(e.contains(want), "{e}");
    }
    let mut b = lanes(3, 1);
    b["cardTypes"] = json!([w.unit]);
    set_board(&w, b).unwrap();
    // Spells use no space, so they are never kept out by a full board.
    let s = w.card(&w.spell, "Bolt", json!({}));
    let mut g = w.game(&[(&s, 2), (&c, 2)], &[(&c, 2)]);
    let id = fetch(&mut g, 0, &s, "field");
    assert_eq!(at(&g, id), None);
    let id = fetch(&mut g, 0, &c, "field");
    assert_eq!(at(&g, id), Some((0, 0)));
    // The rules keep the card type and the zone from being deleted.
    assert!(setup::delete_item(&w.p, SetupKind::CardType, &w.unit, false).is_err());

    invalid(
        json!({"id": "x", "trigger": {"event": "ongoing"}, "steps": [{"do": "moveOnBoard"}]}),
        "ongoing",
    );
    invalid(
        json!({"id": "x", "trigger": {"event": "activated"}, "steps": [{"do": "moveOnBoard", "target": "who"}]}),
        "does not name a card",
    );
}
