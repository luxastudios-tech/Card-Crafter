//! Creator-made computer opponents (the AI Opponents section): stored as a
//! setup kind, checked, copied into a match's seats with their handicap and
//! deck, and played by the AI with their goals, winning intent, mistakes and
//! card preferences.

use cardforge_core::engine::ai::{AiLevel, AiPlayer, StageState};
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::opponents::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo, ItemInput};
use serde_json::json;
use std::sync::Arc;

fn demo_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Opponents", "").unwrap();
    demo::add(&p).unwrap();
    (dir, p)
}

fn def_of(p: &Project) -> Arc<GameDef> {
    let state = State::load(&p.db().conn()).unwrap();
    Arc::new(GameDef::from_state(&state).unwrap())
}

fn snapshot(name: &str, data: AiOpponentData) -> OpponentSnapshot {
    OpponentSnapshot {
        id: format!("test-{name}"),
        name: name.into(),
        data,
    }
}

fn resource_id(p: &Project, name: &str) -> String {
    setup::snapshot(p.db())
        .unwrap()
        .resources
        .into_iter()
        .find(|r| r.name == name)
        .unwrap()
        .id
}

#[test]
fn old_medium_and_hard_seats_read_as_normal() {
    for old in ["medium", "hard", "normal"] {
        let seat: Seat = serde_json::from_value(json!({"ai": old})).unwrap();
        assert_eq!(seat.ai, Some(AiLevel::Normal), "{old}");
    }
    let seat: Seat = serde_json::from_value(json!({"ai": "easy"})).unwrap();
    assert_eq!(seat.ai, Some(AiLevel::Easy));
    // A record saved with the old names still loads.
    let rec: MatchRecord = serde_json::from_value(json!({
        "setup": {"seed": 1, "decks": [[], []], "seats": [{"ai": "hard"}, {}]},
        "commands": []
    }))
    .unwrap();
    assert_eq!(rec.setup.seats[0].ai, Some(AiLevel::Normal));
}

#[test]
fn the_demo_brings_fire_devotee_and_the_tutorial_bot() {
    let (_d, p) = demo_project();
    let snap = setup::snapshot(p.db()).unwrap();
    let names: Vec<&str> = snap.ai_opponents.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Fire Devotee", "Tutorial Bot"]);
    for o in &snap.ai_opponents {
        let d: AiOpponentData = serde_json::from_value(o.data.clone()).unwrap();
        validate(&d).unwrap();
        assert!(o.is_demo);
    }
    let bot: AiOpponentData = serde_json::from_value(snap.ai_opponents[1].data.clone()).unwrap();
    assert_eq!(
        (bot.base, bot.win, bot.avoid_losing),
        (BaseSkill::Easy, WinIntent::AvoidWin, false)
    );
    // Fire Devotee's favorites are the demo's Fire cards.
    let def = def_of(&p);
    let o = snapshot(
        "Fire Devotee",
        serde_json::from_value(snap.ai_opponents[0].data.clone()).unwrap(),
    );
    let decks: Vec<Vec<String>> = demo::decks().iter().take(2).map(|d| d.card_ids()).collect();
    let ai = AiPlayer::with_opponent(&def, 1, &o, &decks);
    let text = ai.summary().join("\n");
    assert!(
        text.contains("Plays to win.") && text.contains("Favors"),
        "{text}"
    );
    assert_eq!(ai.opponent_name(), Some("Fire Devotee"));
    // Removing the demo removes its opponents too.
    demo::remove(&p, true).unwrap();
    assert!(setup::snapshot(p.db()).unwrap().ai_opponents.is_empty());
}

#[test]
fn bad_settings_and_missing_references_are_refused() {
    let (_d, p) = demo_project();
    let save = |data: serde_json::Value| {
        setup::save_item(
            &p,
            SetupKind::AiOpponent,
            ItemInput {
                id: None,
                name: "Odd".into(),
                data,
            },
        )
    };
    let e = save(json!({"mistakes": {"on": true, "rate": 3.0}}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("mistake rate"), "{e}");
    let e = save(json!({"staged": [{"resourceId": "x", "checkpoints": [{"round": 5, "value": 1}, {"round": 3, "value": 2}]}]}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("in order of round"), "{e}");
    let e =
        save(json!({"goals": [{"type": "reach", "resourceId": "no-such-resource", "value": 3}]}))
            .unwrap_err()
            .to_string();
    assert!(e.to_lowercase().contains("resource"), "{e}");
    let e = save(json!({"surprise": 1})).unwrap_err().to_string();
    assert!(e.contains("surprise"), "{e}");
    // A resource an opponent's goal uses lists the opponent among its uses.
    let health = resource_id(&p, "Health");
    let o = save(json!({"goals": [{"type": "reach", "resourceId": health, "value": 40}]})).unwrap();
    let uses = setup::usages(p.db(), SetupKind::Resource, &health).unwrap();
    assert!(
        uses.iter()
            .any(|u| u.source_kind == "aiOpponent" && u.source_name == "Odd"),
        "{uses:?}"
    );
    setup::delete_item(&p, SetupKind::AiOpponent, &o.id, true).unwrap();
}

#[test]
fn a_bench_match_seats_the_opponent_with_its_handicap_and_deck() {
    let (_d, p) = demo_project();
    cardforge_core::decks::add_demo(&p).unwrap();
    let decks = cardforge_core::decks::list(p.db()).unwrap();
    let (fire, earth) = (
        decks.iter().find(|d| d.name == "Fire demo deck").unwrap(),
        decks.iter().find(|d| d.name == "Earth demo deck").unwrap(),
    );
    let (health, energy) = (resource_id(&p, "Health"), resource_id(&p, "Energy"));
    let o = setup::save_item(
        &p,
        SetupKind::AiOpponent,
        ItemInput {
            id: None,
            name: "Boss".into(),
            data: json!({
                "deck": {"type": "always", "deckId": earth.id},
                "handicap": {"start": {health.clone(): 5}, "startCards": 2, "perTurn": {energy.clone(): 1}}
            }),
        },
    )
    .unwrap();
    let def = def_of(&p);
    let start_health = def.resource(&health).unwrap().data.starting_value;
    let fire_ids = fire.card_ids();
    let b = Bench::start(
        &p,
        &Registry::default(),
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![fire_ids.clone(), fire_ids.clone()],
            seed: Some(4),
            first_player: Some(0),
            developer: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![None, Some(o.id.clone())],
            background: Default::default(),
        },
    )
    .unwrap();
    let v = b.view(Viewer::Developer, None).unwrap();
    // The opponent always plays the Earth deck.
    assert_eq!(v.decks[1], earth.card_ids());
    let rec = b.game().record();
    let seat = &rec.setup.seats[1];
    assert_eq!(
        seat.opponent.as_ref().map(|o| o.name.as_str()),
        Some("Boss")
    );
    assert_eq!(seat.ai, Some(AiLevel::Normal));
    assert_eq!(seat.name, "Boss");
    assert_eq!(v.ai.len(), 1);
    assert_eq!(v.ai[0].name.as_deref(), Some("Boss"));
    // Handicap: 5 more Health and 2 more cards at the start.
    let s = b.game().state();
    assert_eq!(s.players[1].resources[&health], start_health + 5);
    assert_eq!(s.players[0].resources[&health], start_health);
    let hand = |q: usize| {
        s.zones
            .iter()
            .find(|z| z.zone_id == def.hand_zone && z.owner == Some(q))
            .unwrap()
            .cards
            .len()
    };
    assert_eq!(
        hand(1),
        hand(0) + 2 + def.rules.setup.later_player_cards as usize
    );
    // Deleting the deck it always plays is reported when a match starts.
    cardforge_core::decks::delete(&p, &earth.id, true).unwrap();
    let e = Bench::start(
        &p,
        &Registry::default(),
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![fire_ids.clone(), fire_ids],
            seed: Some(4),
            first_player: Some(0),
            developer: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![None, Some(o.id)],
            background: Default::default(),
        },
    )
    .err()
    .expect("refused")
    .to_string();
    assert!(e.contains("Boss") && e.contains("deck"), "{e}");
}

#[test]
fn per_turn_handicaps_start_in_their_round_and_survive_resets() {
    let (_d, p) = demo_project();
    let def = def_of(&p);
    let energy = resource_id(&p, "Energy");
    let deck = demo::decks()[0].card_ids();
    let mut seats = vec![Seat::default(), Seat::default()];
    seats[1].handicap = Some(Handicap {
        per_turn: [(energy.clone(), 3)].into_iter().collect(),
        cards_per_turn: 1,
        from_round: Some(2),
        ..Handicap::default()
    });
    let setup = MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 2,
        decks: vec![deck.clone(), deck.clone()],
        first_player: Some(0),
        developer_mode: true,
        seats,
        always_ask: false,
        leaders: vec![],
        background: Default::default(),
    };
    let plain = {
        let mut s = setup.clone();
        s.seats = vec![];
        s
    };
    let mut a = Game::new(def.clone(), setup).unwrap();
    let mut b = Game::new(def.clone(), plain).unwrap();
    let energy_of = |g: &Game| g.state().players[1].resources[&energy];
    let hand = |g: &Game| {
        g.state()
            .zones
            .iter()
            .find(|z| z.zone_id == def.hand_zone && z.owner == Some(1))
            .unwrap()
            .cards
            .len()
    };
    // Round 1: Player 2's first turn, no extras yet.
    for g in [&mut a, &mut b] {
        g.apply(0, Command::EndTurn).unwrap();
    }
    assert_eq!((energy_of(&a), hand(&a)), (energy_of(&b), hand(&b)));
    // Round 2: three more Energy (after the turn's own Energy) and a card.
    for g in [&mut a, &mut b] {
        g.apply(1, Command::EndTurn).unwrap();
        g.apply(0, Command::EndTurn).unwrap();
    }
    assert_eq!(energy_of(&a), energy_of(&b) + 3);
    assert_eq!(hand(&a), hand(&b) + 1);
    assert!(a
        .state()
        .log
        .iter()
        .any(|l| view::describe(&def, &l.event).contains("extra (handicap)")));
    // The record replays the same.
    let again = Game::replay(def.clone(), a.record()).unwrap();
    assert_eq!(again.state().players, a.state().players);
}

// ------------------------------------------------------------ behaviour

/// A points race (first to 6 Points wins; a Gem gives 2), with Player 1
/// at 4 Points and a Gem in hand: one play wins.
fn race_at_four() -> (tempfile::TempDir, Arc<GameDef>, Game, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Race", "").unwrap();
    let points = setup::save_item(
        &p,
        SetupKind::Resource,
        ItemInput {
            id: None,
            name: "Points".into(),
            data: json!({"startingValue": 0, "minValue": 0}),
        },
    )
    .unwrap();
    let rules = serde_json::from_value(json!({
        "players": 2,
        "zones": [
            {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
            {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
            {"id": "table", "name": "Table", "role": "play"},
            {"id": "discard", "name": "Discard", "role": "discard"}
        ],
        "setup": {"startingHand": 3},
        "turn": {"drawPerTurn": 1},
        "winConditions": [{"type": "resourceAtOrAbove", "resourceId": points.id, "value": 6}]
    }))
    .unwrap();
    setup::save_rules(&p, &rules).unwrap();
    let t = setup::save_item(
        &p,
        SetupKind::CardType,
        ItemInput {
            id: None,
            name: "Thing".into(),
            data: json!({"fields": [{"id": "abilities", "label": "Abilities", "kind": "abilities"}], "afterPlay": "discard"}),
        },
    )
    .unwrap();
    let card = |name: &str, abilities: Option<serde_json::Value>| {
        let mut values = serde_json::Map::new();
        if let Some(a) = abilities {
            values.insert("abilities".into(), a);
        }
        cardforge_core::setup::cards::save(
            &p,
            cardforge_core::setup::cards::CardInput::values_only(
                None,
                t.id.clone(),
                name.into(),
                values,
            ),
        )
        .unwrap()
        .id
    };
    let gem = card(
        "Gem",
        Some(json!([{
            "abilityVersion": 1, "id": "a0000000-0000-4000-8000-000000000001", "name": "Score",
            "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": "controller",
                        "params": {"resource": points.id, "amount": 2, "mode": "add"}}]
        }])),
    );
    let def = def_of(&p);
    let setup = MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 1,
        decks: vec![vec![gem.clone(); 8], vec![gem.clone(); 8]],
        first_player: Some(0),
        developer_mode: true,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        background: Default::default(),
    };
    let mut g = Game::new(def.clone(), setup).unwrap();
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: points.id.clone(),
            amount: 4,
        },
    )
    .unwrap();
    drop(p);
    (dir, def, g, points.id, gem)
}

fn first_move(def: &GameDef, g: &Game, data: AiOpponentData) -> Command {
    let ai = AiPlayer {
        time_limit: false,
        ..AiPlayer::with_opponent(def, 0, &snapshot("T", data), &g.record().setup.decks)
    };
    ai.choose(g).expect("its move").command
}

#[test]
fn win_intent_decides_whether_it_takes_a_winning_move() {
    let (_d, def, g, points, _) = race_at_four();
    let plays = |c: &Command| matches!(c, Command::PlayCard { .. });
    // Playing to win, or for its own goals with the win taken when there.
    for win in [WinIntent::PlayToWin, WinIntent::GoalsFirst] {
        let mut d = AiOpponentData {
            win,
            ..Default::default()
        };
        d.goals.push(CustomGoal {
            kind: GoalKind::KeepAbove {
                resource_id: points.clone(),
                value: 0,
            },
            target: GoalTarget::Me,
            weight: 1.0,
            from_round: None,
            to_round: None,
        });
        assert!(plays(&first_move(&def, &g, d)), "{win:?} takes the win");
    }
    // Avoiding the win, it does not play the Gem, with or without mistakes.
    for mistakes in [
        None,
        Some(Mistakes {
            on: true,
            rate: Some(1.0),
            size: Some(1.0),
            fewer_when_losing: false,
            never_blunder_the_game: true,
        }),
    ] {
        let d = AiOpponentData {
            win: WinIntent::AvoidWin,
            mistakes,
            ..Default::default()
        };
        assert_eq!(first_move(&def, &g, d), Command::EndTurn);
    }
    // Ignoring the win with a goal of keeping its Points low.
    let mut d = AiOpponentData {
        win: WinIntent::IgnoreWin,
        ..Default::default()
    };
    d.goals.push(CustomGoal {
        kind: GoalKind::KeepBelow {
            resource_id: points.clone(),
            value: 4,
        },
        target: GoalTarget::Me,
        weight: 1.0,
        from_round: None,
        to_round: None,
    });
    assert_eq!(first_move(&def, &g, d), Command::EndTurn);
}

#[test]
fn it_never_plays_cards_it_is_told_never_to_play() {
    let (_d, def, g, _, gem) = race_at_four();
    let mut d = AiOpponentData::default();
    d.cards.avoid.card_ids.push(gem);
    d.cards.never_play_avoided = true;
    assert_eq!(first_move(&def, &g, d), Command::EndTurn);
}

#[test]
fn staged_goals_follow_their_checkpoints() {
    let (_d, def, mut g, points, _) = race_at_four();
    let staged = |if_missed, after_last| StagedGoal {
        resource_id: points.clone(),
        target: GoalTarget::Me,
        checkpoints: vec![
            Checkpoint {
                round: 3,
                value: 10,
                weight: 1.0,
            },
            Checkpoint {
                round: 5,
                value: 20,
                weight: 2.0,
            },
        ],
        if_missed,
        after_last,
        count: RoundCount::Rounds,
    };
    let ai = AiPlayer::with_opponent(
        &def,
        0,
        &snapshot("Healer", AiOpponentData::default()),
        &g.record().setup.decks,
    );
    let stage = |g: &Game, goal: &StagedGoal| ai.plan.stage(g.state(), goal, 0, 0);
    // Round 1 of 3: a third of the way to 10, and 4 Points is ahead of that.
    match stage(&g, &staged(IfMissed::MoveOn, AfterLast::Hold)) {
        StageState::Active {
            target,
            checkpoint,
            round,
            ahead,
            ..
        } => {
            assert!((target - 10.0 / 3.0).abs() < 1e-9, "{target}");
            assert_eq!((checkpoint, round, ahead), (10, 3, true));
        }
        s => panic!("{s:?}"),
    }
    // Move to round 4 with 4 Points: the first checkpoint was missed.
    for _ in 0..3 {
        g.apply(0, Command::EndTurn).unwrap();
        g.apply(1, Command::EndTurn).unwrap();
    }
    assert_eq!(g.state().turn, 7);
    assert!(matches!(
        stage(&g, &staged(IfMissed::GiveUp, AfterLast::Hold)),
        StageState::Off
    ));
    assert!(matches!(
        stage(&g, &staged(IfMissed::SwitchToWinning, AfterLast::Hold)),
        StageState::SwitchToWinning
    ));
    match stage(&g, &staged(IfMissed::MoveOn, AfterLast::Hold)) {
        StageState::Active {
            target, checkpoint, ..
        } => {
            assert!(
                (target - 15.0).abs() < 1e-9,
                "halfway from 10 to 20: {target}"
            );
            assert_eq!(checkpoint, 20);
        }
        s => panic!("{s:?}"),
    }
    match stage(&g, &staged(IfMissed::KeepTrying, AfterLast::Hold)) {
        StageState::Active { target, .. } => assert!((target - 15.0).abs() < 1e-9),
        s => panic!("{s:?}"),
    }
    // Reaching the last target: after the last checkpoint it switches.
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: points.clone(),
            amount: 16,
        },
    )
    .unwrap();
    assert!(matches!(
        stage(&g, &staged(IfMissed::MoveOn, AfterLast::SwitchToWinning)),
        StageState::SwitchToWinning
    ));
    assert!(matches!(
        stage(&g, &staged(IfMissed::MoveOn, AfterLast::Hold)),
        StageState::Met { value: 20, .. }
    ));
    assert!(matches!(
        stage(&g, &staged(IfMissed::MoveOn, AfterLast::Stop)),
        StageState::Off
    ));
}

#[test]
fn a_staged_goal_that_switches_to_winning_takes_the_win() {
    let (_d, def, g, points, _) = race_at_four();
    // Ignoring the win, with a staged goal already met that then switches
    // it to playing to win: it plays the winning Gem.
    let d = AiOpponentData {
        win: WinIntent::IgnoreWin,
        staged: vec![StagedGoal {
            resource_id: points.clone(),
            target: GoalTarget::Me,
            checkpoints: vec![Checkpoint {
                round: 1,
                value: 3,
                weight: 1.0,
            }],
            if_missed: IfMissed::MoveOn,
            after_last: AfterLast::SwitchToWinning,
            count: RoundCount::Rounds,
        }],
        ..Default::default()
    };
    assert!(matches!(first_move(&def, &g, d), Command::PlayCard { .. }));
}

#[test]
fn with_mistakes_off_easy_never_slips() {
    let (_d, p) = demo_project();
    let def = def_of(&p);
    let decks: Vec<Vec<String>> = demo::decks().iter().take(2).map(|d| d.card_ids()).collect();
    let d = AiOpponentData {
        base: BaseSkill::Easy,
        mistakes: Some(Mistakes {
            on: false,
            rate: None,
            size: None,
            fewer_when_losing: false,
            never_blunder_the_game: true,
        }),
        ..Default::default()
    };
    let steady = AiPlayer {
        time_limit: false,
        ..AiPlayer::with_opponent(&def, 0, &snapshot("Steady", d), &decks)
    };
    let other = AiPlayer {
        time_limit: false,
        ..AiPlayer::new(&def, 1, AiLevel::Easy, &decks)
    };
    let setup = MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 12,
        decks,
        first_player: Some(0),
        developer_mode: false,
        seats: vec![],
        always_ask: false,
        leaders: demo::decks()
            .iter()
            .take(2)
            .map(|d| d.leader_id.clone())
            .collect(),
        background: Default::default(),
    };
    let mut g = Game::new(def.clone(), setup).unwrap();
    let mut moves = 0;
    for _ in 0..400 {
        if g.state().status != Status::Playing {
            break;
        }
        let ai = [&steady, &other]
            .into_iter()
            .find(|a| a.to_act(g.state()))
            .unwrap();
        let mv = ai.choose(&g).unwrap();
        if ai.player == 0 {
            moves += 1;
            assert_ne!(mv.reason, "on a hunch", "no slips with mistakes off");
        }
        g.apply(ai.player, mv.command).unwrap();
    }
    assert!(moves > 20, "{moves}");
}

#[test]
fn the_preview_explains_the_plan_and_warns_about_problems() {
    use cardforge_core::engine::ai::preview;
    let (_d, p) = demo_project();
    let def = def_of(&p);
    let health = resource_id(&p, "Health");
    let energy = resource_id(&p, "Energy");
    let no_deck = |_: &str| false;

    // Super Healer: 30 Health by round 5, then 100 by round 20, with a head start.
    let healer: AiOpponentData = serde_json::from_value(json!({
        "base": "normal",
        "win": "goalsFirst",
        "staged": [{"resourceId": health, "checkpoints": [{"round": 5, "value": 30}, {"round": 20, "value": 100}], "ifMissed": "moveOn", "afterLast": "switchToWinning"}],
        "handicap": {"start": {health.clone(): 5}, "cardsPerTurn": 1, "fromRound": 3}
    }))
    .unwrap();
    let out = preview(&def, "Super Healer", &healer, &no_deck);
    assert_eq!(out.summary[0], "Starts from Normal.");
    assert!(
        out.summary.iter().any(|l| l.starts_with(
            "Handicap: +5 Health at the start; 1 extra card drawn each turn from round 3"
        )),
        "{:?}",
        out.summary
    );
    assert!(
        out.rule_goals
            .iter()
            .any(|g| g.key == format!("keepAbove:{health}")),
        "{:?}",
        out.rule_goals
    );
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);

    // Goals first with no goals, a checkpoint above Energy's maximum, a missing deck and a stale rule goal.
    let bad: AiOpponentData = serde_json::from_value(json!({
        "win": "goalsFirst",
        "ruleGoals": [{"key": "reach:gone", "weight": 2}],
        "deck": {"type": "always", "deckId": "gone"}
    }))
    .unwrap();
    let w = preview(&def, "Bad", &bad, &no_deck).warnings;
    assert!(w.iter().any(|x| x.contains("has none yet")), "{w:?}");
    assert!(
        w.iter()
            .any(|x| x.contains("no longer exists (reach:gone)")),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|x| x.contains("always plays no longer exists")),
        "{w:?}"
    );

    let high: AiOpponentData = serde_json::from_value(json!({
        "staged": [{"resourceId": energy, "checkpoints": [{"round": 3, "value": 50}]}],
        "deck": {"type": "always", "deckId": "kept"}
    }))
    .unwrap();
    let w = preview(&def, "High", &high, &|id| id == "kept").warnings;
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("above Energy's maximum (10)"), "{w:?}");

    let avoid: AiOpponentData = serde_json::from_value(json!({"win": "avoidWin"})).unwrap();
    assert!(preview(&def, "Sparring", &avoid, &no_deck)
        .warnings
        .iter()
        .any(|x| x.contains("avoids winning")));
}

// ------------------------------------------------------------ phase 3

fn talker_bench(p: &Project, talk: serde_json::Value, seed: u64, name: &str) -> Bench {
    let o = setup::save_item(
        p,
        SetupKind::AiOpponent,
        ItemInput {
            id: None,
            name: name.into(),
            data: json!({"talk": talk, "pacing": {"pace": "slow"}}),
        },
    )
    .unwrap();
    let players = setup::get_rules(p.db()).unwrap().players as usize;
    let deck = demo::decks()[0].card_ids();
    Bench::start(
        p,
        &Registry::default(),
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![deck; players],
            seed: Some(seed),
            first_player: Some(0),
            developer: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![None, Some(o.id)],
            background: Default::default(),
        },
    )
    .unwrap()
}

#[test]
fn talk_lines_follow_their_triggers_chance_and_cooldown() {
    let (_d, p) = demo_project();
    let health = resource_id(&p, "Health");
    let talk = json!([
        {"when": {"type": "matchStarts"}, "lines": ["Let's begin."]},
        {"when": {"type": "turnStarts"}, "lines": ["My move.", "Watch this."], "cooldownTurns": 4},
        {"when": {"type": "statCrosses", "resourceId": health, "whose": "opponent", "value": 10, "below": true}, "lines": ["You're fading!"]},
        {"when": {"type": "matchStarts"}, "lines": ["Never said."], "chance": 0.0}
    ]);
    let mut b = talker_bench(&p, talk.clone(), 9, "Chatty");
    let said = |b: &Bench| {
        b.view(Viewer::Player(0), None)
            .unwrap()
            .ai_talk
            .iter()
            .map(|l| l.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(said(&b), ["Let's begin."]);
    let v = b.view(Viewer::Player(0), None).unwrap();
    assert!(v.ai_talk[0].name.starts_with("Chatty"));
    // Its turn starts: one of the turn lines. Its next turn is inside the cooldown.
    b.apply(0, Command::EndTurn, Viewer::Developer).unwrap();
    let after_first = said(&b);
    assert_eq!(after_first.len(), 2);
    assert!(["My move.", "Watch this."].contains(&after_first[1].as_str()));
    b.apply(1, Command::EndTurn, Viewer::Developer).unwrap();
    b.apply(0, Command::EndTurn, Viewer::Developer).unwrap();
    assert_eq!(said(&b).len(), 2, "cooldown");
    // The opponent's Health drops to 10 or below.
    let start = b.game().state().players[0].resources[&health];
    b.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: health.clone(),
            amount: 10 - start,
        },
        Viewer::Developer,
    )
    .unwrap();
    assert_eq!(said(&b).last().map(String::as_str), Some("You're fading!"));
    // Undo takes back what was said after; the same seed says the same things.
    b.undo(1).unwrap();
    assert_eq!(said(&b), after_first);
    let again = talker_bench(&p, talk, 9, "Chatty again");
    assert_eq!(said(&again)[0], "Let's begin.");
    // Slow pacing waits longer than the usual pause.
    assert!(
        b.view(Viewer::Player(0), None)
            .unwrap()
            .ai_pause_ms
            .unwrap()
            > 1_300
    );
}

#[test]
fn phase_three_settings_are_checked_and_described() {
    use cardforge_core::engine::ai::preview;
    let (_d, p) = demo_project();
    let def = def_of(&p);
    let bad = |v: serde_json::Value| {
        validate(&serde_json::from_value::<AiOpponentData>(v).unwrap()).unwrap_err()
    };
    assert!(
        bad(json!({"talk": [{"when": {"type": "wins"}, "lines": []}]}))
            .contains("at least one line")
    );
    assert!(
        bad(json!({"talk": [{"when": {"type": "wins"}, "lines": ["x"], "chance": 2.0}]}))
            .contains("chance")
    );
    assert!(bad(json!({"pacing": {"pace": "custom"}})).contains("custom pace"));
    assert!(bad(json!({"opening": {"freeMin": 3, "freeMax": 1}})).contains("opening hand"));
    assert!(bad(json!({"responses": {"holdBack": 1.5}})).contains("holding cards back"));
    // A talk rule naming a zone the game lacks is a broken reference.
    let e = setup::save_item(
        &p,
        SetupKind::AiOpponent,
        ItemInput {
            id: None,
            name: "Lost".into(),
            data: json!({"talk": [{"when": {"type": "cardMoved", "zoneId": "nowhere"}, "lines": ["Hm."]}]}),
        },
    );
    assert!(e.is_err(), "{e:?}");
    let d: AiOpponentData = serde_json::from_value(json!({
        "responses": {"uses": "never"},
        "pacing": {"pace": "custom", "pauseMs": 2500},
        "talk": [{"when": {"type": "loses"}, "lines": ["Well played."]}]
    }))
    .unwrap();
    let s = preview(&def, "Quiet", &d, &|_| true).summary;
    for want in [
        "Never answers with response cards.",
        "Pauses 2.5 s between moves.",
        "Talks at the table (1 rule).",
    ] {
        assert!(s.iter().any(|l| l == want), "{want}: {s:?}");
    }
}

// ------------------------------------------------------------ phase 4

#[test]
fn quick_check_plays_fast_matches_and_reports_goals() {
    use cardforge_core::engine::quick::{quick_check, QuickCheckSetup};
    let (_d, p) = demo_project();
    cardforge_core::decks::add_demo(&p).unwrap();
    let decks = cardforge_core::decks::list(p.db()).unwrap();
    let fire = decks.iter().find(|d| d.name == "Fire demo deck").unwrap();
    let earth = decks.iter().find(|d| d.name == "Earth demo deck").unwrap();
    let health = resource_id(&p, "Health");
    let o = setup::save_item(
        &p,
        SetupKind::AiOpponent,
        ItemInput {
            id: None,
            name: "Super Healer".into(),
            data: json!({
                "win": "goalsFirst",
                "goals": [{"type": "keepAbove", "resourceId": health, "value": 5}],
                "staged": [{"resourceId": health, "checkpoints": [{"round": 3, "value": 22}, {"round": 8, "value": 30}], "afterLast": "switchToWinning"}]
            }),
        },
    )
    .unwrap();
    let t = std::time::Instant::now();
    let r = quick_check(
        &p,
        &Registry::default(),
        &QuickCheckSetup {
            opponent_id: o.id.clone(),
            opponent_deck_id: Some(earth.id.clone()),
            against: "easy".into(),
            against_deck_id: fire.id.clone(),
            games: 4,
            seed: Some(11),
        },
    )
    .unwrap();
    eprintln!("quick check: {r:#?} in {:?}", t.elapsed());
    assert_eq!(r.games, 4);
    assert_eq!(r.wins + r.losses + r.draws + r.unfinished, 4);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(r.average_rounds >= 1.0);
    assert_eq!(r.goals.len(), 1);
    assert_eq!(r.goals[0].label, "Keep Health at or above 5");
    assert_eq!(
        r.checkpoints
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        ["Health: 22 by round 3", "Health: 30 by round 8"]
    );
    assert!(r.goals[0].met <= 4 && r.checkpoints.iter().all(|c| c.met <= 4));
}

#[test]
fn the_thinking_panel_shows_staged_goal_progress() {
    let (_d, p) = demo_project();
    let health = resource_id(&p, "Health");
    let o = setup::save_item(
        &p,
        SetupKind::AiOpponent,
        ItemInput {
            id: None,
            name: "Stager".into(),
            data: json!({"staged": [{"resourceId": health, "checkpoints": [{"round": 5, "value": 30}]}]}),
        },
    )
    .unwrap();
    let deck = demo::decks()[0].card_ids();
    let b = Bench::start(
        &p,
        &Registry::default(),
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![deck.clone(), deck],
            seed: Some(3),
            first_player: Some(0),
            developer: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![None, Some(o.id)],
            background: Default::default(),
        },
    )
    .unwrap();
    let v = b.view(Viewer::Developer, None).unwrap();
    let lines = &v.ai[0].stages;
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].starts_with("Health: aiming for ") && lines[0].contains("30 by round 5"),
        "{lines:?}"
    );
}

/// Simulated games for the demo's opponents (slow: run with
/// `cargo test --release --test opponents -- --ignored --nocapture`).
#[test]
#[ignore]
fn simulated_quick_checks_of_the_demo_opponents() {
    use cardforge_core::engine::quick::{quick_check, QuickCheckSetup};
    let (_d, p) = demo_project();
    cardforge_core::decks::add_demo(&p).unwrap();
    let decks = cardforge_core::decks::list(p.db()).unwrap();
    let deck = |n: &str| decks.iter().find(|d| d.name == n).unwrap().id.clone();
    let snap = setup::snapshot(p.db()).unwrap();
    let id = |n: &str| {
        snap.ai_opponents
            .iter()
            .find(|o| o.name == n)
            .unwrap()
            .id
            .clone()
    };
    for (who, mine, against, theirs) in [
        ("Fire Devotee", "Fire demo deck", "easy", "Earth demo deck"),
        (
            "Fire Devotee",
            "Fire demo deck",
            "normal",
            "Water demo deck",
        ),
        ("Tutorial Bot", "Water demo deck", "easy", "Fire demo deck"),
    ] {
        let t = std::time::Instant::now();
        let r = quick_check(
            &p,
            &Registry::default(),
            &QuickCheckSetup {
                opponent_id: id(who),
                opponent_deck_id: Some(deck(mine)),
                against: against.into(),
                against_deck_id: deck(theirs),
                games: 10,
                seed: Some(100),
            },
        )
        .unwrap();
        eprintln!(
            "{who} ({mine}) vs {against} ({theirs}): {}W {}L {}D {}U, {:.1} rounds, {:?}",
            r.wins,
            r.losses,
            r.draws,
            r.unfinished,
            r.average_rounds,
            t.elapsed()
        );
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        if who == "Tutorial Bot" {
            assert_eq!(r.wins, 0, "the tutorial bot never wins");
        }
    }
}

#[test]
fn an_opponent_in_a_team_does_not_talk_about_its_teammate_as_a_rival() {
    let (_d, p) = demo_project();
    let health = resource_id(&p, "Health");
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.players = 4;
    rules.teams =
        serde_json::from_value(json!({"seats": [0, 1, 0, 1], "shared": [health]})).unwrap();
    setup::save_rules(&p, &rules).unwrap();
    let talk = json!([
        {"when": {"type": "statCrosses", "resourceId": health, "whose": "opponent", "value": 10, "below": true}, "lines": ["You're fading!"]},
        {"when": {"type": "statCrosses", "resourceId": health, "whose": "me", "value": 10, "below": true}, "lines": ["We're in trouble."]}
    ]);
    let mut b = talker_bench(&p, talk, 9, "Chatty");
    let mut drop = |player: usize| {
        let have = b.game().state().players[player].resources[&health];
        let v = b
            .apply(
                player,
                Command::AdjustResource {
                    player,
                    resource: health.clone(),
                    amount: 10 - have,
                },
                Viewer::Developer,
            )
            .unwrap();
        assert!(v.error.is_none(), "{:?}", v.error);
        v.ai_talk.last().unwrap().text.clone()
    };
    // Player 4's hit comes off the Health it shares with the opponent.
    assert_eq!(drop(3), "We're in trouble.");
    assert_eq!(drop(2), "You're fading!");
}
