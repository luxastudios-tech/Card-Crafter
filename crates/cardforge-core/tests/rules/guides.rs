//! Puzzles and tutorials in games with lanes and the combat system.

use crate::combat::set_combat;
use crate::spaces::lanes;
use crate::world::*;
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::tutorial::{self, Spot, TutorialState};
use cardforge_core::engine::{puzzle, *};
use cardforge_core::extensions::Registry;
use cardforge_core::setup;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::scenario::ScenarioData;
use cardforge_core::setup::tutorial::{TutorialButton, TutorialMove};
use serde_json::{json, Value};
use std::time::Duration;

const ME: Viewer = Viewer::Player(0);

struct Ring {
    w: World,
    big: String,
    small: String,
    registry: Registry,
}

/// Big (5/5) and Small (2/2) in a game with the combat system.
fn ring(combat: Value, board: Value) -> Ring {
    let w = World::new();
    set_combat(&w, combat, board).unwrap();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.win_conditions = serde_json::from_value(
        json!([{"type": "resourceAtOrBelow", "resourceId": w.life, "value": 0}]),
    )
    .unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
    let big = w.card(&w.unit, "Big", json!({"power": 5, "health": 5}));
    let small = w.card(&w.unit, "Small", json!({"power": 2, "health": 2}));
    let registry = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    Ring {
        w,
        big,
        small,
        registry,
    }
}

impl Ring {
    fn save(&self, name: &str, data: Value) -> String {
        item(&self.w.p, SetupKind::Scenario, name, data)
    }

    fn solve(&self, name: &str, data: Value) -> puzzle::PuzzleCheck {
        let id = self.save(name, data);
        let found = puzzle::prepare(&self.w.p, &self.registry, &id)
            .unwrap()
            .run_for(Duration::from_secs(60))
            .unwrap();
        puzzle::keep(&self.w.p, found).unwrap()
    }

    fn data(&self, id: &str) -> ScenarioData {
        let i = setup::get_item(&self.w.p.db().conn(), SetupKind::Scenario, id)
            .unwrap()
            .unwrap();
        serde_json::from_value(i.data).unwrap()
    }
}

#[test]
fn a_puzzle_is_won_by_attacking_past_every_block() {
    let r = ring(json!({}), Value::Null);
    let board = |life: i64| {
        json!({
            "turn": 5, "phase": "main", "puzzle": {},
            "players": [{}, {"resources": {&r.w.life: life}}],
            "cards": [
                {"cardId": r.big, "player": 0, "zone": "field"},
                {"cardId": r.small, "player": 0, "zone": "field"},
                {"cardId": r.big, "player": 1, "zone": "field"},
            ],
        })
    };
    // Whichever attacker is blocked, the other one is enough.
    let c = r.solve("Two of you", board(2));
    assert_eq!(c.verdict, puzzle::Verdict::Solved, "{c:?}");
    let has = |s: &str| assert!(c.moves.iter().any(|m| m == s), "{:?}", c.moves);
    has("Player 1 attacks Player 2 with Big");
    has("Player 1 attacks Player 2 with Small");
    has("Player 1 sends the attack");
    // With 3 left, blocking Big saves them.
    let c = r.solve("Not enough", board(3));
    assert_eq!(c.verdict, puzzle::Verdict::NoSolution, "{c:?}");
}

#[test]
fn where_a_card_is_put_can_decide_a_puzzle() {
    // Attacks go straight ahead, and only the second lane is open.
    let r = ring(
        json!({"reach": {"kind": "lane"}, "atOnce": true}),
        lanes(2, 1),
    );
    let c = r.solve(
        "The open lane",
        json!({
            "turn": 5, "phase": "main", "puzzle": {},
            "players": [{}, {"resources": {&r.w.life: 5}}],
            "cards": [
                {"cardId": r.big, "player": 0, "zone": "hand"},
                {"cardId": r.small, "player": 1, "zone": "field", "place": {"column": 0, "row": 0, "side": 1}},
            ],
        }),
    );
    assert_eq!(c.verdict, puzzle::Verdict::Solved, "{c:?}");
    assert!(c.moves[0].contains("on Lane 2"), "{:?}", c.moves);
}

#[test]
fn a_tutorial_teaches_attacking_and_blocking() {
    let r = ring(json!({}), lanes(3, 2));
    let id = r.save(
        "Fight",
        json!({
            "turn": 5, "phase": "main", "tutorial": {},
            "players": [{}, {}],
            "cards": [
                {"cardId": r.big, "player": 0, "zone": "field"},
                {"cardId": r.small, "player": 0, "zone": "hand"},
                {"cardId": r.big, "player": 0, "zone": "deck", "copies": 5},
                {"cardId": r.small, "player": 1, "zone": "field"},
                {"cardId": r.big, "player": 1, "zone": "deck", "copies": 5},
            ],
        }),
    );
    // The creator plays both sides.
    let s = tutorial::recording(&r.w.p, &id, false).unwrap();
    let mut b = Bench::start(&r.w.p, &r.registry, s).unwrap();
    let find = |b: &Bench, card: &str, p: usize, zone: &str| {
        let s = b.game().state();
        s.instances
            .values()
            .find(|i| i.owner == p && i.card_id == card && s.zones[i.zone].zone_id == zone)
            .unwrap()
            .id
    };
    let go = |b: &mut Bench, p: usize, c: Command| {
        let developer = b.game().record().setup.developer_mode;
        let viewer = if developer { Viewer::Developer } else { ME };
        let v = b.apply(p, c, viewer).unwrap();
        assert!(v.error.is_none(), "{:?}", v.error);
    };
    let small = find(&b, &r.small, 0, "hand");
    let mut play = Command::play(small, None);
    if let Command::PlayCard { space, .. } = &mut play {
        *space = Some(Space {
            column: 1,
            row: 0,
            side: None,
        });
    }
    let (mine, theirs) = (find(&b, &r.big, 0, "field"), find(&b, &r.small, 1, "field"));
    let attack = |instance, target| Command::Attack { instance, target };
    go(&mut b, 0, play);
    go(
        &mut b,
        0,
        attack(mine, Some(TargetValue::Player { player: 1 })),
    );
    go(&mut b, 0, Command::FightOn);
    go(&mut b, 1, Command::FightOn);
    go(&mut b, 0, Command::EndTurn);
    go(
        &mut b,
        1,
        attack(theirs, Some(TargetValue::Player { player: 0 })),
    );
    go(&mut b, 1, Command::FightOn);
    let block = Command::Block {
        instance: small,
        attacker: Some(theirs),
    };
    go(&mut b, 0, block);
    go(&mut b, 0, Command::FightOn);
    assert_eq!(tutorial::keep_recording(&r.w.p, &b).unwrap(), 6);

    let t = r.data(&id).tutorial.unwrap();
    let texts: Vec<_> = t.steps.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Play Small on Lane 2, space 1.",
            "Attack Player 2 with Big.",
            "Send the attack.",
            "End your turn.",
            "Block Small with Small.",
            "Finish blocking.",
        ]
    );
    assert!(t.script.iter().any(|m| m.action == TutorialMove::FightOn));
    let c = tutorial::prepare(&r.w.p, &r.registry, &id)
        .unwrap()
        .run(true);
    assert!(c.problem.is_none() && c.asides.is_empty(), "{c:?}");

    // The player: only that space, then only that attack.
    let s = tutorial::setup(&r.w.p, &id, "Kim").unwrap();
    let mut b = Bench::start(&r.w.p, &r.registry, s).unwrap();
    let v = b.view(ME, None).unwrap().view;
    let spaces = &v.actions.unwrap().play[0].spaces;
    assert_eq!(
        spaces.iter().map(|s| (s.column, s.row)).collect::<Vec<_>>(),
        [(1, 0)]
    );
    assert!(v.combat.unwrap().attack.is_empty());
    let small = find(&b, &r.small, 0, "hand");
    let elsewhere = Command::play(small, None);
    assert!(b.apply(0, elsewhere, ME).unwrap().error.is_some());
    let mut play = Command::play(small, None);
    if let Command::PlayCard { space, .. } = &mut play {
        *space = Some(spaces[0]);
    }
    go(&mut b, 0, play);
    let v = b.view(ME, None).unwrap();
    let c = v.view.combat.unwrap();
    let big = find(&b, &r.big, 0, "field");
    assert_eq!((c.attack.len(), c.attack[0].instance), (1, big));
    assert_eq!(c.attack[0].targets, [TargetValue::Player { player: 1 }]);
    let t = v.tutorial.unwrap();
    assert_eq!(t.state, TutorialState::Move);
    assert_eq!(t.point, Some(Spot::Card { instance: big }));
    assert_eq!(t.to, Some(Spot::Player { player: 1 }));
    go(
        &mut b,
        0,
        attack(big, Some(TargetValue::Player { player: 1 })),
    );
    let v = b.view(ME, None).unwrap();
    assert!(v.view.combat.unwrap().fight_on);
    let on = Some(Spot::Button {
        button: TutorialButton::FightOn,
    });
    assert_eq!(v.tutorial.unwrap().point, on);
}

#[test]
fn a_block_no_step_is_about_does_not_hold_a_tutorial_up() {
    let r = ring(json!({}), Value::Null);
    let id = r.save(
        "Two turns",
        json!({
            "turn": 5, "phase": "main", "players": [{}, {}],
            "cards": [
                {"cardId": r.small, "player": 0, "zone": "field"},
                {"cardId": r.big, "player": 0, "zone": "deck", "copies": 5},
                {"cardId": r.big, "player": 1, "zone": "field"},
                {"cardId": r.big, "player": 1, "zone": "deck", "copies": 5},
            ],
            "tutorial": {
                "steps": [
                    {"text": "End it.", "wait": {"type": "endTurn"}},
                    {"text": "Again.", "wait": {"type": "endTurn"}},
                ],
                "script": [
                    {"turn": 6, "action": {"type": "attack", "cardId": r.big}},
                    {"turn": 6, "action": {"type": "fightOn"}},
                    {"turn": 6, "action": {"type": "endTurn"}},
                ],
            },
        }),
    );
    let c = tutorial::prepare(&r.w.p, &r.registry, &id)
        .unwrap()
        .run(true);
    assert!(c.problem.is_none(), "{c:?}");
    assert_eq!(c.asides, [1]);
}
