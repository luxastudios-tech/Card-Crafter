//! The computer opponent: it plays whole matches of the demo game on every
//! level using only legal commands, reads the game's goals from its rules,
//! never sees hidden cards, and stronger levels beat weaker ones.

use cardforge_core::engine::ai::{AiLevel, AiPlayer, AiProfile};
use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use std::sync::Arc;

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
}

impl Fixture {
    fn demo() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "AI Test", "").unwrap();
        demo::add(&project).unwrap();
        Fixture { _dir: dir, project }
    }

    fn def(&self) -> Arc<GameDef> {
        let state = State::load(&self.project.db().conn()).unwrap();
        Arc::new(GameDef::from_state(&state).unwrap())
    }
}

fn demo_setup(seed: u64, a: usize, b: usize) -> MatchSetup {
    let decks = demo::decks();
    MatchSetup {
        seed,
        decks: vec![decks[a].card_ids(), decks[b].card_ids()],
        first_player: Some((seed % 2) as usize),
        developer_mode: false,
        seats: vec![],
        always_ask: false,
        leaders: vec![decks[a].leader_id.clone(), decks[b].leader_id.clone()],
    }
}

/// Play a match between two AI players; returns the game and the commands
/// each side sent.
fn play(def: Arc<GameDef>, setup: MatchSetup, levels: [AiLevel; 2], max_commands: usize) -> Game {
    let mut g = Game::new(def.clone(), setup.clone()).unwrap();
    let ais: Vec<AiPlayer> = (0..2)
        .map(|p| AiPlayer {
            time_limit: false,
            ..AiPlayer::new(&def, p, levels[p], &setup.decks)
        })
        .collect();
    let mut per_turn = 0;
    let mut last_turn = 0;
    for _ in 0..max_commands {
        if g.state().status != Status::Playing {
            break;
        }
        let s = g.state();
        if s.turn != last_turn {
            last_turn = s.turn;
            per_turn = 0;
        }
        let ai = ais.iter().find(|a| a.to_act(s)).expect("someone must act");
        let mv = ai.choose(&g).expect("the AI has a move");
        per_turn += 1;
        assert!(per_turn < 150, "the AI keeps acting in one turn: {:?}", mv.command);
        g.apply(ai.player, mv.command.clone())
            .unwrap_or_else(|e| panic!("AI move {:?} refused: {e}", mv.command));
    }
    g
}

#[test]
fn reads_goals_and_stats_from_the_rules() {
    let f = Fixture::demo();
    let def = f.def();
    let p = AiProfile::study(&def, &demo_setup(1, 0, 1).decks);
    let text = p.summary.join("\n");
    assert!(text.contains("Health"), "{text}");
    assert!(text.contains("health"), "{text}");
    assert!(text.contains("attack"), "{text}");
}

#[test]
fn easy_players_finish_a_match_with_legal_moves() {
    let f = Fixture::demo();
    let g = play(f.def(), demo_setup(3, 0, 1), [AiLevel::Easy, AiLevel::Easy], 3000);
    assert!(
        matches!(g.state().status, Status::Finished { .. }),
        "match did not end by turn {}",
        g.state().turn
    );
    // The match replays from its record: every move was an ordinary command.
    let again = Game::replay(f.def(), g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn the_same_match_gives_the_same_moves() {
    let f = Fixture::demo();
    let a = play(f.def(), demo_setup(5, 0, 1), [AiLevel::Medium, AiLevel::Easy], 30);
    let b = play(f.def(), demo_setup(5, 0, 1), [AiLevel::Medium, AiLevel::Easy], 30);
    assert_eq!(a.record().commands, b.record().commands);
}

#[test]
fn the_ai_does_not_use_cards_it_cannot_see() {
    // Two matches that differ only in the order of the opponent's hidden
    // deck: the AI's first decision is the same, because it never looks.
    let f = Fixture::demo();
    let def = f.def();
    let setup = demo_setup(9, 0, 1);
    let g = Game::new(def.clone(), setup.clone()).unwrap();
    let ai = AiPlayer {
        time_limit: false,
        ..AiPlayer::new(&def, 0, AiLevel::Medium, &setup.decks)
    };
    let first = ai.choose(&g);
    // Same state, but player 2's deck and hand swapped around.
    let mut s = g.state().clone();
    let hidden: Vec<InstanceId> = s
        .zones
        .iter()
        .filter(|z| z.owner == Some(1) && (z.zone_id == "deck" || z.zone_id == "hand"))
        .flat_map(|z| z.cards.clone())
        .collect();
    let mut cards: Vec<String> = hidden.iter().map(|i| s.instances[i].card_id.clone()).collect();
    cards.reverse();
    for (i, c) in hidden.iter().zip(cards) {
        s.instances.get_mut(i).unwrap().card_id = c;
    }
    assert_ne!(&s, g.state());
    assert_eq!(first, ai.choose_in(&def, &s));
}

#[test]
fn medium_beats_easy_more_often_than_not() {
    let f = Fixture::demo();
    let def = f.def();
    // A full comparison over many matches runs with `profile_levels`
    // (release build); two matches keep the test suite quick.
    let mut wins = 0;
    let games = 2;
    for seed in 0..games {
        let (a, b) = (seed as usize % 2, 1 - seed as usize % 2);
        let mut levels = [AiLevel::Easy, AiLevel::Easy];
        levels[0] = AiLevel::Medium;
        let g = play(def.clone(), demo_setup(100 + seed, a, b), levels, 4000);
        if let Status::Finished { winners, .. } = &g.state().status {
            if winners == &vec![0] {
                wins += 1;
            }
        }
    }
    assert_eq!(wins, games, "Medium won {wins} of {games}");
}

#[test]
fn the_ai_answers_choices_and_mulligans() {
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.setup.mulligan = Some(Default::default());
    setup::save_rules(&f.project, &rules).unwrap();
    let g = play(f.def(), demo_setup(11, 0, 1), [AiLevel::Medium, AiLevel::Easy], 40);
    assert!(g.state().mulligan.is_none(), "mulligans were settled");
    assert!(g.state().turn >= 2);
}

#[test]
fn the_table_lets_a_computer_seat_play_and_resumes_it() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::demo();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let decks = demo::decks();
    let setup: BenchSetup = serde_json::from_value(serde_json::json!({
        "decks": [decks[0].card_ids(), decks[1].card_ids()],
        "leaders": [decks[0].leader_id, decks[1].leader_id],
        "seed": 21,
        "firstPlayer": 1,
        "developer": false,
        "seats": [{"name": "Ana"}, {"name": "Computer", "ai": "easy"}]
    }))
    .unwrap();
    let mut b = Bench::start(&f.project, &reg, setup).unwrap();
    let me = Viewer::Player(0);
    let v = b.view(me, None).unwrap();
    assert_eq!(v.ai.len(), 1);
    assert_eq!(v.ai[0].player, 1);
    assert!(v.ai[0].study.iter().any(|l| l.contains("Health")));
    // Player 2 goes first: the computer plays until Player 1 must act.
    assert!(v.ai_to_act);
    let mut steps = 0;
    let mut v = v;
    while v.ai_to_act && steps < 200 {
        v = b.ai_step(me).unwrap();
        steps += 1;
    }
    assert!(!v.ai_to_act, "the computer handed over");
    assert_eq!(v.to_act, 0);
    assert!(v.ai_note.is_some());
    // Player 1's view never shows the computer's hand.
    let hand = v.view.zones.iter().find(|z| z.zone == "hand" && z.owner == Some(1)).unwrap();
    assert!(hand.cards.is_none());
    // Nothing happens when it is not the computer's move.
    let before = b.game().state_hash();
    b.ai_step(me).unwrap();
    assert_eq!(b.game().state_hash(), before);
    // Saved and resumed, the computer still plays Player 2.
    b.save_record(&f.project).unwrap();
    let resumed = Bench::resume(&f.project, &reg).unwrap();
    let v = resumed.view(me, None).unwrap();
    assert_eq!(v.ai.len(), 1);
    assert_eq!(resumed.game().state_hash(), b.game().state_hash());
}

#[test]
fn it_plays_for_a_different_win_condition() {
    // Change the demo's goal from "bring Health to 0" to "control five
    // lands": the same AI, with no other change, races for lands instead.
    use cardforge_core::setup::model::{Comparison, Condition, Owner, WinCondition, WinResult};
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.win_conditions = vec![WinCondition::Condition {
        condition: Condition::CardCount {
            zone: "lands".into(),
            owner: Owner::Mine,
            card_type_id: None,
            element_id: None,
            comparison: Comparison::AtLeast,
            count: 5,
        },
        result: WinResult::Win,
        description: "controls five lands".into(),
    }];
    setup::save_rules(&f.project, &rules).unwrap();
    let def = f.def();
    let p = AiProfile::study(&def, &demo_setup(1, 0, 1).decks);
    assert!(p.summary.iter().any(|l| l.contains("win condition")), "{:?}", p.summary);
    let g = play(def, demo_setup(13, 0, 1), [AiLevel::Medium, AiLevel::Easy], 600);
    match &g.state().status {
        Status::Finished { winners, .. } => {
            assert_eq!(winners.len(), 1);
            let won_by_lands = g.state().log.iter().any(|l| {
                matches!(&l.event, Event::PlayerWon { reason, .. } if reason.contains("five lands"))
            });
            assert!(won_by_lands, "the match was won another way");
        }
        s => panic!("no winner by turn {}: {s:?}", g.state().turn),
    }
    // One land a turn: five lands take five of a player's turns at best.
    assert!(g.state().turn <= 12, "took until turn {}", g.state().turn);
}

#[test]
#[ignore]
fn profile_levels() {
    let f = Fixture::demo();
    let def = f.def();
    let which = std::env::var("AI_MATCHUP").unwrap_or("HM".into());
    let lv = |c: char| match c { 'E' => AiLevel::Easy, 'M' => AiLevel::Medium, _ => AiLevel::Hard };
    let levels = [lv(which.chars().next().unwrap()), lv(which.chars().nth(1).unwrap())];
    let seeds: u64 = std::env::var("AI_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let results: Vec<String> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..seeds).map(|seed| {
            let def = def.clone();
            sc.spawn(move || {
                // Alternate seats so each level plays both decks and both seats.
                let swap = seed % 2 == 1;
                let lv2 = if swap { [levels[1], levels[0]] } else { levels };
                let setup = demo_setup(1000 + seed, (seed / 2 % 2) as usize, 1 - (seed / 2 % 2) as usize);
                let mut g = Game::new(def.clone(), setup.clone()).unwrap();
                let ais: Vec<AiPlayer> = (0..2).map(|p| AiPlayer::new(&def, p, lv2[p], &setup.decks)).collect();
                let mut times = [std::time::Duration::ZERO; 2];
                let mut maxt = [std::time::Duration::ZERO; 2];
                let mut counts = [0u32; 2];
                for _ in 0..3000 {
                    if g.state().status != Status::Playing { break; }
                    let ai = ais.iter().find(|a| a.to_act(g.state())).unwrap();
                    let t = std::time::Instant::now();
                    let mv = ai.choose(&g).unwrap();
                    let e = t.elapsed();
                    times[ai.player] += e; maxt[ai.player] = maxt[ai.player].max(e); counts[ai.player] += 1;
                    g.apply(ai.player, mv.command).unwrap();
                }
                let winner = match &g.state().status { Status::Finished { winners, .. } if winners.len() == 1 => Some(lv2[winners[0]]), _ => None };
                format!("seed {seed}: winner {:?} turn {} | {:?} avg {:?} max {:?} | {:?} avg {:?} max {:?}", winner, g.state().turn,
                    lv2[0], times[0] / counts[0].max(1), maxt[0], lv2[1], times[1] / counts[1].max(1), maxt[1])
            })
        }).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in results { println!("{r}"); }
}

#[test]
#[ignore]
fn print_match() {
    let f = Fixture::demo();
    let def = f.def();
    let seed: u64 = std::env::var("AI_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
    let lv = |c: char| match c { 'E' => AiLevel::Easy, 'M' => AiLevel::Medium, _ => AiLevel::Hard };
    let m = std::env::var("AI_MATCHUP").unwrap_or("HM".into());
    let levels = [lv(m.chars().next().unwrap()), lv(m.chars().nth(1).unwrap())];
    let setup = demo_setup(1000 + seed, (seed / 2 % 2) as usize, 1 - (seed / 2 % 2) as usize);
    let mut g = Game::new(def.clone(), setup.clone()).unwrap();
    let ais: Vec<AiPlayer> = (0..2).map(|p| AiPlayer::new(&def, p, levels[p], &setup.decks)).collect();
    for _ in 0..3000 {
        if g.state().status != Status::Playing { break; }
        let ai = ais.iter().find(|a| a.to_act(g.state())).unwrap();
        let mv = ai.choose(&g).unwrap();
        let before = g.state().log.len();
        g.apply(ai.player, mv.command.clone()).unwrap();
        let s = g.state();
        let hp: Vec<i64> = s.players.iter().map(|p| *p.resources.values().last().unwrap()).collect();
        println!("T{} P{} {:?} [{}] hp {:?}", s.turn, ai.player + 1, levels[ai.player], mv.reason, hp);
        for l in &s.log[before..] {
            let t = view::describe(&def, &l.event);
            if !t.is_empty() { println!("      {t}"); }
        }
    }
    println!("{:?}", g.state().status);
}
