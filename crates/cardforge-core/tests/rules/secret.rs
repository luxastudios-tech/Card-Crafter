//! Secret picks in an ability, and the secret phase of a turn.

use crate::world::*;
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::*;
use cardforge_core::setup;
use cardforge_core::setup::refs;
use serde_json::{json, Value};

fn used(id: &str, steps: Value) -> Value {
    json!({"id": id, "trigger": {"event": "activated"}, "steps": steps})
}

fn on(effect: &str, params: Value, target: &str) -> Value {
    json!({"do": "effect", "effect": effect, "params": params, "target": target})
}

fn gain(w: &World, amount: Value, who: &str) -> Value {
    on(
        "cardforge.modify-resource",
        json!({"resource": w.life, "amount": amount}),
        who,
    )
}

fn asked(g: &Game) -> usize {
    g.state().choice.as_ref().unwrap().player
}

fn text(g: &Game, p: usize) -> String {
    serde_json::to_string(&g.view(Viewer::Player(p)).unwrap()).unwrap()
}

#[test]
fn options_picked_in_secret_happen_for_whoever_picked_them() {
    let w = World::new();
    let c = w.card(
        &w.unit,
        "Oracle",
        json!({"abilities": [used("ask", json!([
            {"do": "secretPick", "key": "plan", "pick": {"kind": "option", "options": [
                {"label": "Rest", "steps": [gain(&w, json!(3), "each")]},
                {"label": "Fight", "steps": [gain(&w, json!(-2), "each")]}]},
             "then": [counts("kinds", json!({"$result": "plan"}))]}
        ]))]}),
    );
    let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    activate(&mut g, 0, a, "ask");
    assert_eq!(asked(&g), 0);
    pick(&mut g, "Rest");
    assert_eq!(asked(&g), 1);
    // The second player is not told, in the log or anywhere else.
    assert!(!notes(&g).iter().any(|n| n.contains("Rest")));
    let other = {
        let mut o = w.game(&[(&c, 1)], &[(&c, 1)]);
        let a = fetch(&mut o, 0, &c, "field");
        activate(&mut o, 0, a, "ask");
        pick(&mut o, "Fight");
        text(&o, 1)
    };
    assert_eq!(text(&g, 1), other, "the pick shows");
    pick(&mut g, "Fight");
    assert_eq!((res(&g, 0, &w.life), res(&g, 1, &w.life)), (23, 18));
    assert_eq!(counter(&g, a, "kinds"), 2);
    assert!(notes(&g).contains(&"Player 2 picked \"Fight\".".to_string()));
    activate(&mut g, 0, a, "ask");
    pick(&mut g, "Rest");
    pick(&mut g, "Rest");
    assert_eq!((res(&g, 0, &w.life), res(&g, 1, &w.life)), (26, 21));
    assert_eq!(counter(&g, a, "kinds"), 3, "everyone picked the same");
    check_replay(&g);
}

#[test]
fn numbers_and_cards_are_picked_in_secret() {
    let w = World::new();
    let small = w.card(&w.unit, "Small", json!({"cost": {&w.mana: 1}, "power": 1}));
    let big = w.card(&w.unit, "Big", json!({"cost": {&w.mana: 5}, "power": 5}));
    let c = w.card(
        &w.unit,
        "Oracle",
        json!({"abilities": [
            used("number", json!([
                {"do": "secretPick", "key": "n", "pick": {"kind": "number", "min": 1, "max": 5, "lowest": true},
                 "each": [gain(&w, json!({"$result": "n"}), "each")],
                 "then": [counts("total", json!({"$result": "n"})), gain(&w, json!(10), "n"), gain(&w, json!(-1), "n_others")]}
            ])),
            used("card", json!([
                {"do": "secretPick", "key": "c", "pick": {"kind": "card", "optional": true},
                 "each": [on("cardforge.move", json!({"to": "field"}), "each")],
                 "then": [on("cardforge.counter", json!({"name": "shown", "amount": 1}), "c")]}
            ])),
        ]}),
    );
    let mut g = w.game(&[(&c, 1), (&small, 2)], &[(&big, 2)]);
    let a = fetch(&mut g, 0, &c, "field");
    activate(&mut g, 0, a, "number");
    pick(&mut g, "4");
    pick(&mut g, "2");
    assert_eq!(counter(&g, a, "total"), 6);
    assert_eq!((res(&g, 0, &w.life), res(&g, 1, &w.life)), (23, 32));

    // Nobody has a card: nobody is asked.
    activate(&mut g, 0, a, "card");
    assert!(g.state().choice.is_none());
    let s = fetch(&mut g, 0, &small, "hand");
    let b = fetch(&mut g, 1, &big, "hand");
    activate(&mut g, 0, a, "card");
    pick(&mut g, "Small");
    assert!(!text(&g, 1).contains("Small"));
    pick(&mut g, "Big");
    assert_eq!(
        (zone_of(&g, s), zone_of(&g, b)),
        ("field".into(), "field".into())
    );
    assert_eq!((counter(&g, s, "shown"), counter(&g, b, "shown")), (1, 1));
    let b = fetch(&mut g, 1, &big, "hand");
    activate(&mut g, 0, a, "card");
    pick(&mut g, "No card");
    assert_eq!(zone_of(&g, b), "hand");
    check_replay(&g);
}

#[test]
fn secret_picks_are_checked() {
    let one = |step: Value| json!({"id": "a", "trigger": {"event": "activated"}, "steps": [step]});
    let pick = |p: Value| json!({"do": "secretPick", "key": "k", "pick": p});
    invalid(
        one(pick(
            json!({"kind": "option", "options": [{"label": "A", "steps": []}]}),
        )),
        "2 to",
    );
    invalid(
        one(pick(json!({"kind": "number", "min": 5, "max": 1}))),
        "smallest and a largest",
    );
    invalid(
        one(pick(json!({"kind": "number", "min": 0, "max": 500}))),
        "at most",
    );
    let mut wrong = pick(json!({"kind": "number", "min": 0, "max": 5}));
    wrong["then"] = json!([on("cardforge.draw", json!({}), "each")]);
    invalid(one(wrong), "each");
    let mut options = pick(json!({"kind": "option", "options": [
        {"label": "A", "steps": []}, {"label": "B", "steps": []}]}));
    options["each"] = json!([counts("x", json!(1))]);
    invalid(one(options), "steps for each option");
}

/// The test game with a secret phase between main and end.
fn secret_rules(w: &World, secret: Value) -> Result<(), String> {
    let rules = setup::get_rules(w.p.db()).unwrap();
    let mut v = serde_json::to_value(&rules).unwrap();
    v["phases"] = json!([{"id": "main", "name": "Main"},
        {"id": "clash", "name": "Clash", "secret": secret}, {"id": "end", "name": "End"}]);
    setup::save_rules(&w.p, &serde_json::from_value(v).unwrap())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn place(g: &mut Game, p: usize, id: u32) -> Result<(), String> {
    g.apply(p, Command::play(id, None))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn say(g: &mut Game, p: usize, c: Command) -> Result<(), String> {
    g.apply(p, c).map(|_| ()).map_err(|e| e.to_string())
}

#[test]
fn a_secret_phase_hides_the_cards_until_everyone_is_ready() {
    let w = World::new();
    secret_rules(&w, json!({"cards": 0})).unwrap();
    let card = |name: &str, cost: i64| {
        w.card(
            &w.unit,
            name,
            json!({"cost": {&w.mana: cost}, "power": 1, "health": 3}),
        )
    };
    let (a, b, c) = (card("Ant", 4), card("Bee", 4), card("Cat", 9));
    let mut g = w.game(&[(&a, 2), (&b, 2)], &[(&c, 2), (&a, 2)]);
    let ant = fetch(&mut g, 0, &a, "hand");
    let bee = fetch(&mut g, 0, &b, "hand");
    let ant2 = fetch(&mut g, 0, &a, "hand");
    let cat = fetch(&mut g, 1, &c, "hand");
    let cat2 = fetch(&mut g, 1, &c, "hand");
    // Ending the turn stops here, because everyone gets to place cards.
    say(&mut g, 0, Command::EndTurn).unwrap();
    assert_eq!(g.state().phase, 1);
    assert!(say(&mut g, 0, Command::NextPhase)
        .unwrap_err()
        .contains("place cards"));
    assert!(say(&mut g, 1, Command::TakeBack { instance: cat }).is_err());
    // Both may go at any time, and pay for all of their cards together.
    place(&mut g, 1, cat).unwrap();
    assert!(place(&mut g, 1, cat).unwrap_err().contains("already"));
    assert!(place(&mut g, 1, cat2).is_err(), "9 and 9 of 10 mana");
    place(&mut g, 0, ant).unwrap();
    place(&mut g, 0, bee).unwrap();
    assert!(place(&mut g, 0, ant2).is_err());
    say(&mut g, 0, Command::TakeBack { instance: ant }).unwrap();
    place(&mut g, 0, ant2).unwrap();
    // The other player knows how many, not which.
    let v = g.view(Viewer::Player(1)).unwrap().secret.unwrap();
    assert_eq!((v.placed, v.cards), (vec![2, 1], vec![cat]));
    assert!(!text(&g, 1).contains(&b));
    assert_eq!(res(&g, 0, &w.mana), 10, "nothing is paid yet");
    say(&mut g, 0, Command::Pass).unwrap();
    assert!(say(&mut g, 0, Command::Pass).is_err());
    assert!(place(&mut g, 0, ant).is_err(), "already ready");
    say(&mut g, 1, Command::Pass).unwrap();
    assert!(g.state().secret.is_none());
    for id in [bee, ant2, cat] {
        assert_eq!(zone_of(&g, id), "field");
    }
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (2, 1));
    assert!(notes(&g).contains(&"Player 1 shows Bee, Ant.".to_string()));
    // Cards are only played by placing them in this phase.
    assert!(place(&mut g, 0, ant).unwrap_err().contains("placing"));
    say(&mut g, 0, Command::EndTurn).unwrap();
    assert_eq!(g.state().turn, 2);
    check_replay(&g);
}

#[test]
fn placed_cards_are_played_in_turn_or_by_a_number() {
    for (rule, want) in [
        (json!({"cards": 2}), ["Ant", "Cat", "Bee", "Dog"]),
        (
            json!({"cards": 2, "order": "power"}),
            ["Dog", "Bee", "Cat", "Ant"],
        ),
        (
            json!({"cards": 2, "order": "power", "lowest": true}),
            ["Ant", "Bee", "Cat", "Dog"],
        ),
    ] {
        let w = World::new();
        secret_rules(&w, rule).unwrap();
        let card = |name: &str, power: i64| {
            w.card(
                &w.unit,
                name,
                json!({"cost": {&w.mana: 1}, "power": power, "health": 3, "abilities": [
                    {"id": "in", "trigger": {"event": "played"}, "steps": [counts("came", json!(1))]}]}),
            )
        };
        let (a, b, c, d) = (
            card("Ant", 1),
            card("Bee", 5),
            card("Cat", 5),
            card("Dog", 7),
        );
        let mut g = w.game(&[(&a, 1), (&b, 1)], &[(&c, 1), (&d, 1)]);
        let ids = [
            (0, fetch(&mut g, 0, &a, "hand")),
            (0, fetch(&mut g, 0, &b, "hand")),
            (1, fetch(&mut g, 1, &c, "hand")),
            (1, fetch(&mut g, 1, &d, "hand")),
        ];
        say(&mut g, 0, Command::NextPhase).unwrap();
        for (p, id) in ids {
            place(&mut g, p, id).unwrap();
        }
        for p in [1, 0] {
            say(&mut g, p, Command::Pass).unwrap();
        }
        let order: Vec<String> = g
            .state()
            .log
            .iter()
            .filter_map(|e| match &e.event {
                Event::CardPlayed {
                    card_id: Some(id), ..
                } => Some(g.def().card_name(id)),
                _ => None,
            })
            .collect();
        assert_eq!(order, want);
        check_replay(&g);
    }
}

#[test]
fn a_card_that_can_no_longer_be_played_stays_in_the_hand() {
    let w = World::new();
    secret_rules(&w, json!({})).unwrap();
    let thief = w.card(
        &w.unit,
        "Thief",
        json!({"cost": {&w.mana: 1}, "power": 1, "health": 3, "abilities": [
            {"id": "steal", "trigger": {"event": "played"}, "steps": [
                on("cardforge.modify-resource", json!({"resource": w.mana, "amount": -10}), "opponent")]}]}),
    );
    let cat = w.card(
        &w.unit,
        "Cat",
        json!({"cost": {&w.mana: 5}, "power": 1, "health": 3}),
    );
    let mut g = w.game(&[(&thief, 2)], &[(&cat, 2)]);
    let t = fetch(&mut g, 0, &thief, "hand");
    let t2 = fetch(&mut g, 0, &thief, "hand");
    let c = fetch(&mut g, 1, &cat, "hand");
    say(&mut g, 0, Command::NextPhase).unwrap();
    place(&mut g, 0, t).unwrap();
    assert!(place(&mut g, 0, t2).unwrap_err().contains("1 card"));
    place(&mut g, 1, c).unwrap();
    say(&mut g, 0, Command::TimeOut).unwrap();
    say(&mut g, 1, Command::Pass).unwrap();
    assert_eq!(
        (zone_of(&g, t), zone_of(&g, c)),
        ("field".into(), "hand".into())
    );
    assert!(notes(&g)
        .iter()
        .any(|n| n.contains("Player 2 cannot play Cat")));
    assert!(g.state().secret.is_none());
    // Somebody with an empty hand is not waited for.
    check_replay(&g);
    let mut g = w.game(&[(&thief, 2)], &[(&cat, 2)]);
    say(&mut g, 0, Command::NextPhase).unwrap();
    assert!(g.state().secret.is_none());
}

#[test]
fn a_secret_phase_with_responses_and_a_player_giving_up() {
    let w = World::new();
    secret_rules(&w, json!({})).unwrap();
    let rules = setup::get_rules(w.p.db()).unwrap();
    let mut v = serde_json::to_value(&rules).unwrap();
    v["turn"]["responses"] = json!({"enabled": true});
    setup::save_rules(&w.p, &serde_json::from_value(v).unwrap()).unwrap();
    let ant = w.card(
        &w.unit,
        "Ant",
        json!({"cost": {&w.mana: 1}, "power": 1, "health": 3}),
    );
    let mut g = w.game(&[(&ant, 2)], &[(&ant, 2)]);
    let a = fetch(&mut g, 0, &ant, "hand");
    let b = fetch(&mut g, 1, &ant, "hand");
    say(&mut g, 0, Command::EndTurn).unwrap();
    assert!(g.state().secret.is_some());
    place(&mut g, 0, a).unwrap();
    place(&mut g, 1, b).unwrap();
    say(&mut g, 1, Command::Pass).unwrap();
    say(&mut g, 0, Command::Pass).unwrap();
    for _ in 0..20 {
        let Some(p) = g.state().priority.clone() else {
            break;
        };
        say(&mut g, p.player, Command::Pass).unwrap();
    }
    assert_eq!(
        (zone_of(&g, a), zone_of(&g, b)),
        ("field".into(), "field".into())
    );
    assert_eq!(g.state().turn, 2, "the turn goes on ending afterwards");
    check_replay(&g);
    let mut g = w.game(&[(&ant, 2)], &[(&ant, 2)]);
    fetch(&mut g, 0, &ant, "hand");
    fetch(&mut g, 1, &ant, "hand");
    say(&mut g, 0, Command::NextPhase).unwrap();
    say(&mut g, 1, Command::Concede).unwrap();
    assert_ne!(g.state().status, Status::Playing);
}

#[test]
fn the_computer_places_cards_without_knowing_yours() {
    let w = World::new();
    secret_rules(&w, json!({})).unwrap();
    let rules = setup::get_rules(w.p.db()).unwrap();
    let mut v = serde_json::to_value(&rules).unwrap();
    v["winConditions"] = json!([{"type": "resourceAtOrBelow", "resourceId": w.life, "value": 0}]);
    setup::save_rules(&w.p, &serde_json::from_value(v).unwrap()).unwrap();
    let card = |name: &str, p: i64| {
        w.card(
            &w.unit,
            name,
            json!({"cost": {&w.mana: 1}, "power": p, "health": p}),
        )
    };
    let (weak, strong) = (card("Weak", 1), card("Strong", 6));
    let decks = vec![
        [vec![weak.clone(); 6], vec![strong.clone(); 6]].concat(),
        [vec![weak.clone(); 6], vec![strong.clone(); 6]].concat(),
    ];
    for level in [AiLevel::Easy, AiLevel::Normal] {
        let mut answers = vec![];
        for mine in [&weak, &strong] {
            let mut g = w.game(&[(&weak, 6), (&strong, 6)], &[(&weak, 6), (&strong, 6)]);
            let ids = [
                fetch(&mut g, 0, &weak, "hand"),
                fetch(&mut g, 0, &strong, "hand"),
            ];
            for c in [&weak, &strong] {
                fetch(&mut g, 1, c, "hand");
            }
            say(&mut g, 0, Command::NextPhase).unwrap();
            let ai = AiPlayer::new(g.def(), 1, level, &decks);
            assert!(ai.to_act(g.state()));
            place(&mut g, 0, ids[usize::from(mine == &strong)]).unwrap();
            say(&mut g, 0, Command::Pass).unwrap();
            let m = ai.choose(&g).unwrap();
            assert!(!m.reason.contains("Strong") && m.weighed.is_empty());
            answers.push(format!("{:?}", m.command));
            if level == AiLevel::Normal {
                let Command::PlayCard { instance, .. } = m.command else {
                    panic!("it places a card: {:?}", m.command)
                };
                assert_eq!(g.state().instances[&instance].card_id, strong);
            }
        }
        answers.dedup();
        assert_eq!(answers.len(), 1, "it knows what was placed: {answers:?}");
    }
}

#[test]
fn a_secret_phase_is_checked_and_protects_its_number() {
    let w = World::new();
    assert!(secret_rules(&w, json!({"cards": 50}))
        .unwrap_err()
        .contains("at most"));
    assert!(secret_rules(&w, json!({"order": "No Good"}))
        .unwrap_err()
        .contains("card number"));
    secret_rules(&w, json!({"order": "power"})).unwrap();
    let state = refs::State::load(&w.p.db().conn()).unwrap();
    assert!(state.rules.phases[1].secret.is_some());
}

#[test]
fn a_board_can_start_in_a_secret_phase() {
    use crate::boards::{from_board, read};
    use cardforge_core::engine::board::capture;
    let w = World::new();
    let c = w.card(&w.unit, "Scout", json!({"power": 1, "health": 1}));
    secret_rules(&w, json!({"cards": 1})).unwrap();
    let hand = |p: usize| json!({"cardId": c, "zone": "hand", "player": p, "copies": 2});
    let mut g = from_board(
        &w,
        read(json!({"phase": "clash", "cards": [hand(0), hand(1)]})),
    );
    assert_eq!(g.state().secret.as_ref().unwrap().picking, [0, 1]);
    let e = capture(g.def(), g.state()).unwrap_err();
    assert!(e.contains("placing cards"), "{e}");
    for p in 0..2 {
        let id = zone(&g, "hand", p).cards[0];
        place(&mut g, p, id).unwrap();
        if g.state().secret.is_some() {
            say(&mut g, p, Command::Pass).unwrap();
        }
    }
    assert_eq!(zone(&g, "field", 1).cards.len(), 1);
    // Once it is over, a saved board does not start it again.
    if g.def().phase_ids()[g.state().phase] == "clash" {
        let again = from_board(&w, capture(g.def(), g.state()).unwrap());
        assert!(again.state().secret.is_none());
    }
}
