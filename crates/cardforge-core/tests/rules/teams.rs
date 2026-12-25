//! Team play: turn order, shared turns and amounts, allies in abilities, and
//! winning together.

use crate::world::*;
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::*;
use cardforge_core::setup;
use cardforge_core::setup::model::*;
use serde_json::{json, Value};

fn set_teams(w: &World, players: u32, teams: Value, more: Value) -> Result<GameRules, String> {
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.players = players;
    rules.win_conditions = serde_json::from_value(
        json!([{"type": "resourceAtOrBelow", "resourceId": w.life, "value": 0}]),
    )
    .unwrap();
    let mut v = serde_json::to_value(&rules).unwrap();
    v["teams"] = teams;
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    setup::save_rules(&w.p, &serde_json::from_value(v).unwrap()).map_err(|e| e.to_string())
}

fn table(w: &World, players: usize, card: &str, dev: bool) -> Game {
    Game::new(
        w.def(),
        MatchSetup {
            secondary: vec![],
            seed: 5,
            decks: vec![vec![card.to_string(); 20]; players],
            first_player: Some(0),
            developer_mode: dev,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            board: None,
            format: None,
            background: Default::default(),
        },
    )
    .unwrap()
}

fn unit(w: &World, abilities: Value) -> String {
    w.card(
        &w.unit,
        "Soldier",
        json!({"power": 2, "health": 3, "abilities": abilities}),
    )
}

fn order(g: &mut Game, turns: usize) -> Vec<usize> {
    (0..turns)
        .map(|_| {
            let p = g.state().active_player;
            g.apply(p, Command::EndTurn).unwrap();
            p
        })
        .collect()
}

fn hurt(g: &mut Game, w: &World, p: usize, amount: i64) {
    g.apply(
        p,
        Command::AdjustResource {
            player: p,
            resource: w.life.clone(),
            amount,
        },
    )
    .unwrap();
}

#[test]
fn teams_take_turns_and_win_together() {
    let w = World::new();
    let c = unit(&w, json!([]));
    set_teams(&w, 4, json!({"seats": [0, 0, 1, 1]}), json!({})).unwrap();
    let mut g = table(&w, 4, &c, true);
    // Side by side at the table, but the teams still alternate.
    assert_eq!(order(&mut g, 6), [0, 2, 1, 3, 0, 2]);
    // Knocked out: stays out, and the team goes on without that player.
    hurt(&mut g, &w, 2, -20);
    assert_eq!(g.state().status, Status::Playing);
    assert_eq!(order(&mut g, 4), [1, 3, 0, 3]);
    hurt(&mut g, &w, 0, -20);
    hurt(&mut g, &w, 3, -20);
    let Status::Finished { winners, reason } = &g.state().status else {
        panic!("the second team is out")
    };
    assert_eq!(
        (winners.as_slice(), reason.as_str()),
        (&[0, 1][..], "every other team lost")
    );
    check_replay(&g);

    // One against three: the one has every second turn.
    set_teams(&w, 4, json!({"seats": [0, 1, 1, 1]}), json!({})).unwrap();
    let mut g = table(&w, 4, &c, true);
    assert_eq!(order(&mut g, 8), [0, 1, 0, 2, 0, 3, 0, 1]);
    // Leaving in the middle of the own turn does not hold up the others.
    let p = g.state().active_player;
    assert_eq!(p, 0);
    order(&mut g, 1);
    assert_eq!(g.state().active_player, 2);
    g.apply(2, Command::Concede).unwrap();
    assert_eq!(
        (g.state().active_player, &g.state().status),
        (0, &Status::Playing)
    );
    check_replay(&g);
}

#[test]
fn a_team_can_have_its_turn_together() {
    let w = World::new();
    let start = json!([{"id": "s", "trigger": {"event": "turnStarts", "whose": "self"},
        "steps": [{"do": "effect", "effect": "cardforge.modify-resource",
                   "params": {"resource": w.mana, "amount": 1}, "target": "controller"}]}]);
    let c = unit(&w, start);
    set_teams(
        &w,
        4,
        json!({"seats": [0, 1, 0, 1], "turns": "together"}),
        json!({"turn": {"drawPerTurn": 1, "drawPhase": "main"}}),
    )
    .unwrap();
    let mut g = table(&w, 4, &c, true);
    let hand = |g: &Game, p| zone(g, "hand", p).cards.len();
    // Both drew for their turn (the first turn draws nothing by default for
    // the whole team, or a card for the whole team).
    assert_eq!(hand(&g, 0), hand(&g, 2));
    for p in 0..4 {
        fetch(&mut g, p, &c, "field");
    }
    assert_eq!(g.state().active_player, 0);
    assert_eq!(g.view(Viewer::Player(1)).unwrap().hand_over, [2]);

    // Player 1 is done with the phase, then player 3: the phase moves on.
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!((g.state().active_player, g.state().phase), (2, 0));
    g.apply(2, Command::HandOver { player: 0 }).unwrap();
    assert_eq!(g.state().active_player, 0);
    assert!(g.apply(0, Command::HandOver { player: 1 }).is_err());
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!((g.state().active_player, g.state().phase), (2, 0));
    g.apply(2, Command::NextPhase).unwrap();
    assert_eq!((g.state().active_player, g.state().phase), (2, 1));
    assert!(
        g.apply(2, Command::HandOver { player: 0 }).is_err(),
        "they ended the turn"
    );
    let before = [hand(&g, 1), hand(&g, 3)];
    g.apply(2, Command::EndTurn).unwrap();
    // The other team's turn: both draw, and both cards say "your turn".
    assert_eq!((g.state().active_player, g.state().turn), (1, 2));
    assert_eq!([hand(&g, 1), hand(&g, 3)], [before[0] + 1, before[1] + 1]);
    assert_eq!(res(&g, 1, &w.mana), 11);
    assert_eq!(res(&g, 3, &w.mana), 11);
    assert_eq!(res(&g, 0, &w.mana), 10);

    // Whoever acts drops out: the teammate carries on.
    g.apply(1, Command::Concede).unwrap();
    assert_eq!((g.state().active_player, g.state().turn), (3, 2));
    g.apply(3, Command::EndTurn).unwrap();
    assert_eq!((g.state().active_player, g.state().turn), (0, 3));
    check_replay(&g);
}

#[test]
fn a_match_states_turn_abilities_are_for_every_member_of_a_shared_turn() {
    let w = World::new();
    let c = unit(&w, json!([]));
    let states = json!([{"id": "supply", "name": "Supply", "start": 3, "min": 0, "max": 9, "abilities": [
        {"id": "fill", "trigger": {"event": "turnStarts", "whose": "any"}, "steps": [
            {"do": "effect", "effect": "cardforge.modify-resource", "target": "controller",
             "params": {"resource": w.mana, "mode": "set", "amount": {"$state": "supply"}}}]},
        // Not about "you": once for each turn, however many share it.
        {"id": "tick", "trigger": {"event": "turnStarts", "whose": "any"}, "steps": [
            {"do": "setState", "state": "doom", "change": {"kind": "add", "amount": 1}}]},
        {"id": "burn", "trigger": {"event": "turnStarts", "whose": "any"},
         "targets": [{"key": "all", "kind": "player", "chooser": "all"}], "steps": [
            {"do": "effect", "effect": "cardforge.damage", "target": "all",
             "params": {"amount": 1, "resource": w.life}}]}]},
        {"id": "doom", "name": "Doom", "start": 0, "min": 0, "max": 9}]);
    let teams = json!({"seats": [0, 1, 0, 1], "turns": "together"});
    set_teams(&w, 4, teams, json!({ "states": states })).unwrap();
    let mut g = table(&w, 4, &c, true);
    let mana = |g: &Game| [0, 1, 2, 3].map(|p| res(g, p, &w.mana));
    let had = mana(&g)[1];
    assert_ne!(had, 3);
    assert_eq!(mana(&g), [3, had, 3, had]);
    let start = res(&g, 0, &w.life);
    for p in [0, 2] {
        g.apply(p, Command::EndTurn).unwrap();
    }
    assert_eq!(mana(&g), [3; 4]);
    assert_eq!(g.state().states["doom"], 2);
    assert_eq!(res(&g, 0, &w.life), start - 1);
    check_replay(&g);

    // Turns of their own: only for the player whose turn it is.
    set_teams(
        &w,
        4,
        json!({"seats": [0, 1, 0, 1]}),
        json!({ "states": states }),
    )
    .unwrap();
    let g = table(&w, 4, &c, true);
    assert_eq!(mana(&g), [3, had, had, had]);
}

#[test]
fn a_full_hand_never_locks_a_shared_turn() {
    let w = World::new();
    let c = unit(&w, json!([]));
    set_teams(
        &w,
        4,
        json!({"seats": [0, 1, 0, 1], "turns": "together"}),
        json!({"turn": {"drawPerTurn": 0, "maxHandSize": 2}}),
    )
    .unwrap();
    let mut g = table(&w, 4, &c, true);
    g.apply(0, Command::EndTurn).unwrap();
    // Player 1 ended the turn, then a teammate's card fills their hand.
    let extra: Vec<_> = (0..3).map(|_| fetch(&mut g, 0, &c, "hand")).collect();
    g.apply(2, Command::EndTurn).unwrap();
    assert_eq!((g.state().active_player, g.state().turn), (0, 1));
    assert!(g.apply(0, Command::EndTurn).is_err());
    g.apply(
        0,
        Command::MoveCard {
            instance: extra[0],
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!((g.state().active_player, g.state().turn), (1, 2));
    check_replay(&g);
}

#[test]
fn abilities_know_allies_and_teams_share_what_the_rules_say() {
    let w = World::new();
    let on = |id: &str, target: &str, amount: i64| {
        json!({"id": id, "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource",
                "params": {"resource": w.mana, "amount": amount}, "target": target}]})
    };
    let c = unit(
        &w,
        json!([
            on("allies", "yourAllies", 1),
            on("team", "yourTeam", 10),
            on("enemies", "opponent", 100),
            {"id": "bless", "trigger": {"event": "activated"},
             "targets": [{"key": "t", "kind": "card", "chooser": "all", "filter": {"owner": "ally"}}],
             "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "power", "amount": 5}, "target": "t"}]},
            {"id": "strike", "trigger": {"event": "activated"},
             "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"resource": w.life, "amount": 3}, "target": "opponent"}]}
        ]),
    );
    set_teams(
        &w,
        4,
        json!({"seats": [0, 1, 0, 1], "shared": [w.life], "seeHands": true}),
        json!({}),
    )
    .unwrap();
    let mut g = table(&w, 4, &c, true);
    let ids: Vec<_> = (0..4).map(|p| fetch(&mut g, p, &c, "field")).collect();
    for a in ["allies", "team", "enemies", "bless"] {
        activate(&mut g, 0, ids[0], a);
    }
    let mana: Vec<i64> = (0..4).map(|p| res(&g, p, &w.mana)).collect();
    assert_eq!(mana, [20, 110, 21, 110]);
    let power: Vec<i64> = ids.iter().map(|i| num(&g, *i, "power")).collect();
    assert_eq!(power, [2, 2, 7, 2]);
    // Both enemies are hit, and both hits come off the one Life they share.
    activate(&mut g, 0, ids[0], "strike");
    let life: Vec<i64> = (0..4).map(|p| res(&g, p, &w.life)).collect();
    assert_eq!(life, [20, 14, 20, 14]);

    // Teammates see each other's hands here, the other team sees neither.
    for p in 0..4 {
        fetch(&mut g, p, &c, "hand");
    }
    let sees = |v: usize, of: usize| {
        g.view(Viewer::Player(v))
            .unwrap()
            .zones
            .iter()
            .find(|z| z.zone == "hand" && z.owner == Some(of))
            .unwrap()
            .cards
            .is_some()
    };
    assert!(sees(0, 2) && sees(2, 0));
    assert!(!sees(0, 1) && !sees(1, 2) && !sees(3, 0));

    hurt(&mut g, &w, 3, -14);
    assert!(matches!(&g.state().status, Status::Finished { winners, .. } if *winners == [0, 2]));
    check_replay(&g);
}

#[test]
fn team_rules_are_checked_and_stay_out_of_other_games() {
    let w = World::new();
    let bad = |players, teams, want: &str| {
        let e = set_teams(&w, players, teams, json!({})).unwrap_err();
        assert!(e.contains(want), "{e}");
    };
    bad(4, json!({"seats": [0, 1]}), "every player needs a team");
    bad(2, json!({"seats": [1, 1]}), "at least two");
    bad(5, json!({"seats": [0, 1, 0, 1, 0]}), "up to 4 players");
    bad(
        2,
        json!({"seats": [0, 1], "shared": [w.life, w.life]}),
        "twice",
    );

    let c = unit(&w, json!([]));
    set_teams(&w, 2, Value::Null, json!({})).unwrap();
    let mut g = table(&w, 2, &c, true);
    order(&mut g, 3);
    let state = serde_json::to_value(g.state()).unwrap();
    assert!(state.get("teams").is_none());
    let view = serde_json::to_value(g.view(Viewer::Player(0)).unwrap()).unwrap();
    assert!(view.get("teams").is_none() && view.get("handOver").is_none());
    let rules = serde_json::to_value(setup::get_rules(w.p.db()).unwrap()).unwrap();
    assert!(rules.get("teams").is_none());
    // A resource a team shares can't be deleted unnoticed.
    set_teams(
        &w,
        2,
        json!({"seats": [0, 1], "shared": [w.mana]}),
        json!({}),
    )
    .unwrap();
    let uses = setup::usages(w.p.db(), SetupKind::Resource, &w.mana).unwrap();
    assert!(uses.iter().any(|u| u.detail == "teams"), "{uses:?}");
}

#[test]
fn computer_players_help_their_team() {
    for turns in ["alternate", "together"] {
        let w = World::new();
        let c = unit(&w, json!([]));
        let mut combat = json!({"attack": "power", "health": "health", "resource": w.life});
        combat["taps"] = json!(true);
        set_teams(
            &w,
            4,
            json!({"seats": [0, 1, 0, 1], "turns": turns}),
            json!({"winConditions": [{"type": "resourceAtOrBelow", "resourceId": w.life, "value": 14}],
                   "combat": {"system": combat, "blocking": false}, "setup": {"startingHand": 3},
                   "turn": {"drawPerTurn": 1, "drawPhase": "main", "untapEachTurn": true}}),
        )
        .unwrap();
        let mut g = table(&w, 4, &c, false);
        let decks = vec![vec![c.clone(); 20]; 4];
        let ai: Vec<_> = (0..4)
            .map(|p| AiPlayer::new(g.def(), p, AiLevel::Easy, &decks))
            .collect();
        for _ in 0..900 {
            if g.state().status != Status::Playing {
                break;
            }
            let one = ai
                .iter()
                .find(|a| a.to_act(g.state()))
                .expect("someone acts");
            let m = one.hurried().choose(&g).expect("a move");
            if let Command::Attack {
                target: Some(TargetValue::Player { player }),
                ..
            } = &m.command
            {
                assert_ne!(player % 2, one.player % 2, "attacked a teammate");
            }
            g.apply(one.player, m.command.clone())
                .unwrap_or_else(|e| panic!("{turns}: {:?}: {e}", m.command));
        }
        let Status::Finished { winners, .. } = &g.state().status else {
            panic!("{turns}: still playing in turn {}", g.state().turn)
        };
        assert_eq!(winners.len(), 2, "{turns}");
        check_replay(&g);
    }
}

#[test]
fn teams_start_from_a_board_and_can_be_saved_as_one() {
    use crate::boards::{from_board, read};
    use cardforge_core::engine::board::capture;
    let w = World::new();
    let teams = json!({"seats": [0, 1, 0, 1], "shared": [w.life]});
    set_teams(&w, 4, teams, json!({})).unwrap();
    let life = |g: &Game| (0..4).map(|p| res(g, p, &w.life)).collect::<Vec<_>>();
    // One member's amount is the whole team's.
    let mut g = from_board(
        &w,
        read(json!({"phase": "main", "turn": 7, "activePlayer": 2,
                    "players": [{}, {}, {"resources": {&w.life: 6}}, {}]})),
    );
    assert_eq!(life(&g), [6, 20, 6, 20]);
    assert_eq!(order(&mut g, 5), [2, 1, 0, 3, 2]);
    // Saved in the middle of a match, it goes on the same way.
    let mut again = from_board(&w, capture(g.def(), g.state()).unwrap());
    assert_eq!(life(&again), life(&g));
    assert_eq!(order(&mut again, 6), order(&mut g, 6));
    check_replay(&again);
}

#[test]
fn a_shared_turn_goes_on_from_a_saved_board() {
    use crate::boards::from_board;
    use cardforge_core::engine::board::capture;
    let w = World::new();
    let c = unit(&w, json!([]));
    let teams = json!({"seats": [0, 1, 0, 1], "turns": "together"});
    set_teams(&w, 4, teams, json!({})).unwrap();
    let mut g = table(&w, 4, &c, true);
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!((g.state().active_player, g.state().turn), (2, 1));
    let mut again = from_board(&w, capture(g.def(), g.state()).unwrap());
    again.apply(2, Command::EndTurn).unwrap();
    // Player 1 was done before it was saved.
    assert_eq!((again.state().active_player, again.state().turn), (1, 2));
}

#[test]
fn what_a_seat_brings_counts_for_its_team() {
    let w = World::new();
    let teams = json!({"seats": [1, 2, 1], "shared": [w.life]});
    set_teams(&w, 3, teams, json!({})).unwrap();
    let card = unit(&w, json!([]));
    let mut setup = table(&w, 3, &card, true).record().setup.clone();
    setup.seats = vec![Seat::default(); 3];
    setup.seats[2].start.insert(w.life.clone(), 4);
    let g = Game::new(w.def(), setup.clone()).unwrap();
    let life = |g: &Game, p: usize| g.state().players[p].resources[&w.life];
    assert_eq!((life(&g, 0), life(&g, 2)), (4, 4));
    assert!(life(&g, 1) > 4);
}

#[test]
fn a_change_to_a_shared_amount_is_every_members() {
    let w = World::new();
    let when = |id: &str, whose: &str| {
        json!({"id": id, "trigger": {"event": "resourceChanged", "resourceId": w.life, "whose": whose},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource",
                       "params": {"resource": w.mana, "amount": 1}, "target": "controller"}]})
    };
    for (shared, whose, want) in [
        (json!([w.life]), "self", [1, 0, 1, 0]),
        (json!([w.life]), "opponent", [0, 1, 0, 1]),
        (json!([w.life]), "any", [1, 1, 1, 1]),
        (json!([]), "self", [0, 0, 1, 0]),
    ] {
        let c = unit(&w, json!([when("a", whose)]));
        set_teams(
            &w,
            4,
            json!({"seats": [0, 1, 0, 1], "shared": shared}),
            json!({}),
        )
        .unwrap();
        let mut g = table(&w, 4, &c, true);
        for p in 0..4 {
            fetch(&mut g, p, &c, "field");
        }
        let before: Vec<i64> = (0..4).map(|p| res(&g, p, &w.mana)).collect();
        hurt(&mut g, &w, 2, -1);
        let got: Vec<i64> = (0..4).map(|p| res(&g, p, &w.mana) - before[p]).collect();
        assert_eq!(got, want, "{shared} {whose}");
        check_replay(&g);
    }
}
