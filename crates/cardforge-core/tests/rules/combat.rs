//! The combat system: attackers, blockers, splits, first strike, reach.

use crate::spaces::{at, grid, lanes, play_at};
use crate::world::*;
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::*;
use cardforge_core::setup;
use cardforge_core::setup::model::*;
use serde_json::{json, Value};

pub fn set_combat(w: &World, extra: Value, board: Value) -> Result<(), String> {
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    let mut c = json!({"attack": "power", "health": "health", "resource": w.life});
    for (k, v) in extra.as_object().unwrap() {
        c[k] = v.clone();
    }
    rules.combat.system = serde_json::from_value(c).map_err(|e| e.to_string())?;
    rules.board = serde_json::from_value(board).unwrap();
    setup::save_rules(&w.p, &rules)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn fighter(w: &World, name: &str, power: i64, health: i64, kw: &[&str]) -> String {
    let list: Vec<Value> = kw.iter().map(|k| json!({"id": k})).collect();
    w.card(
        &w.unit,
        name,
        json!({"power": power, "health": health, "kw": list}),
    )
}

fn keyword(w: &World, name: &str, effect: &str, params: Value) -> String {
    item(
        &w.p,
        SetupKind::Keyword,
        name,
        json!({"behavior": [{"id": name.to_lowercase().replace(' ', "_"), "trigger": {"event": "ongoing"},
            "steps": [{"do": "effect", "effect": effect, "params": params}]}]}),
    )
}

fn attack(g: &mut Game, p: usize, id: InstanceId, on: TargetValue) -> Result<(), String> {
    g.apply(
        p,
        Command::Attack {
            instance: id,
            target: Some(on),
        },
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn block(g: &mut Game, p: usize, id: InstanceId, attacker: InstanceId) -> Result<(), String> {
    g.apply(
        p,
        Command::Block {
            instance: id,
            attacker: Some(attacker),
        },
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn on(g: &mut Game, p: usize) {
    g.apply(p, Command::FightOn).unwrap();
}

fn at_player(player: usize) -> TargetValue {
    TargetValue::Player { player }
}

fn at_card(instance: InstanceId) -> TargetValue {
    TargetValue::Card { instance }
}

fn waits(g: &Game) -> Option<usize> {
    g.view(Viewer::Spectator)
        .unwrap()
        .fight
        .and_then(|f| f.waits_for)
}

#[test]
fn several_cards_attack_and_blockers_split_the_damage() {
    let w = World::new();
    set_combat(&w, json!({}), Value::Null).unwrap();
    let big = fighter(&w, "Big", 5, 5, &[]);
    let small = fighter(&w, "Small", 2, 2, &[]);
    let mut g = w.game(&[(&big, 2), (&small, 3)], &[(&big, 2), (&small, 4)]);
    let a = fetch(&mut g, 0, &big, "field");
    let b = fetch(&mut g, 0, &small, "field");
    let e = attack(&mut g, 0, a, at_player(1)).unwrap_err();
    assert!(e.contains("arrived this turn"), "{e}");
    let d: Vec<InstanceId> = (0..3).map(|_| fetch(&mut g, 1, &small, "field")).collect();
    to_turn(&mut g, 3);

    let can = g.view(Viewer::Player(0)).unwrap().combat.unwrap().attack;
    assert_eq!(can.len(), 2);
    assert_eq!(can[0].targets.len(), 4);
    attack(&mut g, 0, a, at_player(1)).unwrap();
    attack(&mut g, 0, b, at_player(1)).unwrap();
    // Changed its mind twice: another target, then it stays home.
    attack(&mut g, 0, b, at_card(d[2])).unwrap();
    assert!(g.apply(0, Command::EndTurn).is_err());
    g.apply(
        0,
        Command::Attack {
            instance: b,
            target: None,
        },
    )
    .unwrap();
    assert!(!g.state().instances[&a].tapped);
    on(&mut g, 0);
    assert!(g.state().instances[&a].tapped);
    assert_eq!(waits(&g), Some(1));
    assert!(block(&mut g, 0, b, a).is_err());
    let blocks = g.view(Viewer::Player(1)).unwrap().combat.unwrap();
    assert_eq!((blocks.block.len(), blocks.fight_on), (3, true));
    block(&mut g, 1, d[0], a).unwrap();
    block(&mut g, 1, d[1], a).unwrap();
    on(&mut g, 1);

    // The attacker splits 5 damage over the two; an automatic split is ready.
    assert_eq!(waits(&g), Some(0));
    let f = g.view(Viewer::Player(0)).unwrap().fight.unwrap();
    assert_eq!(
        (f.attacks[0].power, f.attacks[0].split.clone()),
        (5, vec![2, 3])
    );
    let split = |amounts: Vec<i64>| Command::SplitDamage {
        attacker: a,
        amounts,
    };
    assert!(g.apply(0, split(vec![5, 1])).is_err());
    assert!(g.apply(0, split(vec![6, -1])).is_err());
    g.apply(0, split(vec![1, 4])).unwrap();
    on(&mut g, 0);
    assert!(g.state().fight.is_none());
    assert_eq!(num(&g, d[0], "health"), 1);
    assert_eq!(zone_of(&g, d[1]), "grave");
    assert_eq!(num(&g, a, "health"), 1);
    assert_eq!(res(&g, 1, &w.life), 20);
    // Once each turn, and the others can still go.
    assert!(attack(&mut g, 0, a, at_player(1)).is_err());
    attack(&mut g, 0, b, at_player(1)).unwrap();
    on(&mut g, 0);
    on(&mut g, 1);
    assert_eq!(res(&g, 1, &w.life), 18);
    check_replay(&g);
}

#[test]
fn strikes_first_twice_tramples_flies_and_attacks_at_once() {
    let w = World::new();
    set_combat(&w, json!({}), Value::Null).unwrap();
    let trait_ = |n: &str, t: &str| keyword(&w, n, "cardforge.combat-trait", json!({"trait": t}));
    let first = trait_("First strike", "firstStrike");
    let double = trait_("Double strike", "doubleStrike");
    let haste = trait_("Haste", "attacksAtOnce");
    let vigil = trait_("Vigilance", "staysUntapped");
    let trample = keyword(
        &w,
        "Trample",
        "cardforge.trample",
        json!({"resource": w.life}),
    );
    let sneaky = keyword(
        &w,
        "Sneaky",
        "cardforge.restrict",
        json!({"what": "beBlocked"}),
    );
    let f = fighter(&w, "First", 3, 1, &[&first, &haste]);
    let d = fighter(&w, "Double", 2, 9, &[&double, &haste, &vigil]);
    let t = fighter(&w, "Trampler", 6, 6, &[&trample, &haste]);
    let s = fighter(&w, "Sneak", 1, 1, &[&sneaky, &haste]);
    let wall = fighter(&w, "Wall", 3, 3, &[]);
    let mut g = w.game(&[(&f, 1), (&d, 1), (&t, 1), (&s, 1)], &[(&wall, 6)]);
    let [f, d, t, s] = [&f, &d, &t, &s].map(|c| fetch(&mut g, 0, c, "field"));
    let x: Vec<InstanceId> = (0..3).map(|_| fetch(&mut g, 1, &wall, "field")).collect();
    for i in [f, d, t, s] {
        attack(&mut g, 0, i, at_player(1)).unwrap();
    }
    on(&mut g, 0);
    assert!(!g.state().instances[&d].tapped && g.state().instances[&f].tapped);
    assert!(block(&mut g, 1, x[0], s)
        .unwrap_err()
        .contains("can't block"));
    block(&mut g, 1, x[0], f).unwrap();
    block(&mut g, 1, x[1], d).unwrap();
    block(&mut g, 1, x[2], t).unwrap();
    on(&mut g, 1);
    assert!(g.state().fight.is_none());
    // First strike kills before it is hit back.
    assert_eq!(
        (zone_of(&g, x[0]), num(&g, f, "health")),
        ("grave".into(), 1)
    );
    // Twice 2 beats 3 health; the blocker still hits once.
    assert_eq!(
        (zone_of(&g, x[1]), num(&g, d, "health")),
        ("grave".into(), 6)
    );
    // 3 past lethal from the trampler, 1 from the sneak.
    assert_eq!(res(&g, 1, &w.life), 16);
    assert_eq!(num(&g, t, "health"), 3);
    check_replay(&g);
}

#[test]
fn cards_attack_cards_and_the_settings_change_the_rules() {
    let w = World::new();
    set_combat(
        &w,
        json!({"phase": "main", "atOnce": true, "taps": false, "once": true, "excess": true, "maxBlockers": 1, "defense": "level"}),
        Value::Null,
    )
    .unwrap();
    let c = w.card(
        &w.unit,
        "Hitter",
        json!({"power": 5, "health": 4, "level": 1, "abilities": [
            {"id": "old", "trigger": {"event": "activated"}, "combat": "attackPlayer", "steps": [counts("x", json!(1))]},
            {"id": "won", "trigger": {"event": "attacks"}, "steps": [counts("attacks", json!(1))]}
        ]}),
    );
    let mut g = w.game(&[(&c, 3)], &[(&c, 3)]);
    let a = fetch(&mut g, 0, &c, "field");
    let b = fetch(&mut g, 0, &c, "field");
    let d: Vec<InstanceId> = (0..3).map(|_| fetch(&mut g, 1, &c, "field")).collect();
    // Attack abilities are out of use while the system is on.
    assert!(try_activate(&mut g, 0, a, "old").is_err());
    attack(&mut g, 0, a, at_card(d[0])).unwrap();
    attack(&mut g, 0, b, at_player(1)).unwrap();
    on(&mut g, 0);
    assert_eq!(counter(&g, a, "attacks"), 1);
    assert!(block(&mut g, 1, d[0], a)
        .unwrap_err()
        .contains("under attack"));
    block(&mut g, 1, d[1], b).unwrap();
    assert!(block(&mut g, 1, d[2], b).unwrap_err().contains("at most 1"));
    // It goes to the other attacker instead, and back out.
    block(&mut g, 1, d[1], a).unwrap();
    block(&mut g, 1, d[2], b).unwrap();
    g.apply(
        1,
        Command::Block {
            instance: d[1],
            attacker: None,
        },
    )
    .unwrap();
    on(&mut g, 1);
    assert_eq!(
        (zone_of(&g, d[0]), zone_of(&g, d[2])),
        ("grave".into(), "grave".into())
    );
    // Hit back with their other number, 1; excess of 1 each goes through.
    assert_eq!((num(&g, a, "health"), num(&g, b, "health")), (3, 3));
    assert_eq!(res(&g, 1, &w.life), 18);
    assert!(!g.state().instances[&a].tapped);
    let again = fetch(&mut g, 0, &c, "field");
    assert!(attack(&mut g, 0, again, at_player(1))
        .unwrap_err()
        .contains("already attacked"));
    g.apply(0, Command::NextPhase).unwrap();
    assert!(attack(&mut g, 0, again, at_player(1))
        .unwrap_err()
        .contains("Main phase"));
}

#[test]
fn attacks_follow_lanes_and_distances() {
    let w = World::new();
    let c = fighter(&w, "Foot", 2, 9, &[]);
    set_combat(
        &w,
        json!({"atOnce": true, "reach": {"kind": "lane"}}),
        lanes(3, 1),
    )
    .unwrap();
    let mut g = w.game(&[(&c, 3)], &[(&c, 3)]);
    let a = play_at(&mut g, 0, &c, 1, 0).unwrap();
    let left = fetch(&mut g, 1, &c, "field");
    let mid = fetch(&mut g, 1, &c, "field");
    assert_eq!((at(&g, left), at(&g, mid)), (Some((0, 0)), Some((1, 0))));
    assert!(attack(&mut g, 0, a, at_card(left)).is_err());
    attack(&mut g, 0, a, at_player(1)).unwrap();
    on(&mut g, 0);
    assert!(block(&mut g, 1, left, a).unwrap_err().contains("too far"));
    block(&mut g, 1, mid, a).unwrap();
    on(&mut g, 1);

    // Without blocking, a card in the lane shields the player.
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.combat.blocking = false;
    setup::save_rules(&w.p, &rules).unwrap();
    let mut g = w.game(&[(&c, 3)], &[(&c, 3)]);
    let a = play_at(&mut g, 0, &c, 0, 0).unwrap();
    let b = play_at(&mut g, 0, &c, 1, 0).unwrap();
    fetch(&mut g, 1, &c, "field");
    assert!(attack(&mut g, 0, a, at_player(1)).is_err());
    attack(&mut g, 0, b, at_player(1)).unwrap();
    on(&mut g, 0);
    assert!(
        g.state().fight.is_none(),
        "nobody can block, so nobody is asked"
    );
    assert_eq!(res(&g, 1, &w.life), 18);

    set_combat(
        &w,
        json!({"atOnce": true, "reach": {"kind": "within", "spaces": 2}}),
        grid(3, 4),
    )
    .unwrap();
    let mut g = w.game(&[(&c, 3)], &[(&c, 3)]);
    let a = play_at(&mut g, 0, &c, 0, 3).unwrap();
    let b = play_at(&mut g, 0, &c, 1, 1).unwrap();
    let e = fetch(&mut g, 1, &c, "field");
    assert_eq!(at(&g, e), Some((1, 0)));
    assert!(attack(&mut g, 0, a, at_card(e)).is_err());
    assert!(attack(&mut g, 0, a, at_player(1)).is_err());
    attack(&mut g, 0, b, at_card(e)).unwrap();
    attack(&mut g, 0, b, at_player(1)).unwrap();
}

#[test]
fn responses_and_leaving_cards_change_an_attack() {
    let w = World::new();
    set_combat(&w, json!({"atOnce": true}), Value::Null).unwrap();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.turn.responses = serde_json::from_value(json!({"enabled": true})).unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
    let c = w.card(
        &w.unit,
        "Trickster",
        json!({"power": 3, "health": 3, "abilities": [
            {"id": "bolt", "trigger": {"event": "activated", "speed": "response", "oncePerTurn": true},
             "targets": [{"key": "t", "filter": {"owner": "opponent"}}],
             "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "t", "params": {}}]}
        ]}),
    );
    let plain = fighter(&w, "Plain", 4, 4, &[]);
    let mut g = w.game(&[(&plain, 3)], &[(&c, 1), (&plain, 2)]);
    let a = fetch(&mut g, 0, &plain, "field");
    let b = fetch(&mut g, 0, &plain, "field");
    let t = fetch(&mut g, 1, &c, "field");
    let d = fetch(&mut g, 1, &plain, "field");
    attack(&mut g, 0, a, at_player(1)).unwrap();
    attack(&mut g, 0, b, at_player(1)).unwrap();
    on(&mut g, 0);
    // The defender may respond before picking blockers.
    assert_eq!(g.state().priority.as_ref().map(|p| p.player), Some(1));
    assert!(block(&mut g, 1, d, a).is_err());
    activate(&mut g, 1, t, "bolt");
    target(&mut g, &[b]);
    assert_eq!(zone_of(&g, b), "grave");
    assert_eq!(waits(&g), Some(1));
    assert_eq!(g.state().fight.as_ref().unwrap().attacks.len(), 1);
    block(&mut g, 1, d, a).unwrap();
    // The blocker leaves: the attack stays blocked and hits nobody.
    g.apply(
        1,
        Command::MoveCard {
            instance: d,
            zone: "hand".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert!(g.state().fight.as_ref().unwrap().attacks[0]
        .blockers
        .is_empty());
    block(&mut g, 1, t, a).unwrap();
    on(&mut g, 1);
    assert!(g.state().fight.is_none());
    assert_eq!(zone_of(&g, t), "grave");
    assert_eq!(res(&g, 1, &w.life), 20);
    check_replay(&g);
}

#[test]
fn the_combat_system_is_checked() {
    let w = World::new();
    for (extra, want) in [
        (json!({"attack": ""}), "card number for attack"),
        (json!({"health": ""}), "card number for health"),
        (json!({"resource": ""}), "resource"),
        (json!({"reach": {"kind": "lane"}}), "with a board"),
        (json!({"phase": "nope"}), "nope"),
    ] {
        let e = set_combat(&w, extra, Value::Null).unwrap_err();
        assert!(e.contains(want), "{e}");
    }
    set_combat(&w, json!({"phase": "main"}), Value::Null).unwrap();
    assert!(setup::delete_item(&w.p, SetupKind::Resource, &w.life, false).is_err());
}

/// Let the computer act for `p` until it is someone else's turn to act.
fn computer(g: &mut Game, p: usize, decks: &[Vec<String>]) -> Vec<Command> {
    let ai = AiPlayer::new(g.def(), p, AiLevel::Normal, decks);
    let mut done = vec![];
    for _ in 0..12 {
        let acts = waits(g).unwrap_or(g.state().active_player);
        if g.state().status != Status::Playing || acts != p {
            break;
        }
        let Some(m) = ai.choose(g) else { break };
        g.apply(p, m.command.clone()).unwrap();
        done.push(m.command);
    }
    done
}

#[test]
fn the_computer_attacks_and_blocks_sensibly() {
    let w = World::new();
    set_combat(&w, json!({}), Value::Null).unwrap();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.win_conditions = serde_json::from_value(
        json!([{"type": "resourceAtOrBelow", "resourceId": w.life, "value": 0}]),
    )
    .unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
    let big = fighter(&w, "Big", 5, 5, &[]);
    let small = fighter(&w, "Small", 2, 2, &[]);
    let decks = vec![vec![big.clone(); 4], vec![small.clone(); 4]];
    let life = |g: &mut Game, p: usize, to: i64| {
        let amount = to - res(g, p, &w.life);
        g.apply(
            p,
            Command::AdjustResource {
                player: p,
                resource: w.life.clone(),
                amount,
            },
        )
        .unwrap();
    };
    let start = || w.game(&[(&big, 4), (&small, 4)], &[(&big, 4), (&small, 4)]);

    // Two attackers, one possible blocker: the second one wins.
    let mut g = start();
    for _ in 0..2 {
        fetch(&mut g, 0, &big, "field");
    }
    let d = fetch(&mut g, 1, &small, "field");
    life(&mut g, 1, 5);
    to_turn(&mut g, 3);
    let did = computer(&mut g, 0, &decks);
    assert_eq!(waits(&g), Some(1), "{did:?}");
    assert_eq!(g.state().fight.as_ref().unwrap().attacks.len(), 2);

    // The computer in the other seat has to block, even though it can't win.
    life(&mut g, 1, 10);
    let did = computer(&mut g, 1, &decks);
    assert!(
        did.iter()
            .any(|c| matches!(c, Command::Block { instance, attacker: Some(_) } if *instance == d)),
        "{did:?}"
    );
    assert_eq!(g.state().status, Status::Playing);
    assert_eq!(res(&g, 1, &w.life), 5);

    // A small card stays home when only a bigger one waits for it.
    let mut g = start();
    let a = fetch(&mut g, 0, &small, "field");
    fetch(&mut g, 1, &big, "field");
    to_turn(&mut g, 3);
    let did = computer(&mut g, 0, &decks);
    assert!(
        !did.iter().any(|c| matches!(c, Command::Attack { .. })),
        "{did:?}"
    );
    assert!(g.state().instances.contains_key(&a));
}
