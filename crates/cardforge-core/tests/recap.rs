//! The match recap: checked against the match it tells about.

use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::model::GameRules;
use cardforge_core::setup::{self, demo};
use serde_json::json;

fn play(seed: u64) -> (tempfile::TempDir, Bench) {
    play_as(seed, &["Ana", "Ben"], |_| {})
}

fn play_as(
    seed: u64,
    names: &[&str],
    change: impl Fn(&mut GameRules),
) -> (tempfile::TempDir, Bench) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Recap", "").unwrap();
    demo::add(&project).unwrap();
    let mut rules = setup::get_rules(project.db()).unwrap();
    change(&mut rules);
    setup::save_rules(&project, &rules).unwrap();
    let decks: Vec<Vec<String>> = (demo::decks().iter().cycle())
        .take(names.len())
        .map(|d| d.card_ids())
        .collect();
    let mut b = Bench::start(
        &project,
        &Registry {
            effects: vec![],
            conflicts: vec![],
        },
        BenchSetup {
            format: None,
            scenario: None,
            keep_decks: false,
            secondary: vec![],
            decks,
            seed: Some(seed),
            first_player: Some(0),
            developer: false,
            seats: (names.iter())
                .map(|n| Seat {
                    name: n.to_string(),
                    ai: Some(ai::AiLevel::Easy),
                    ..Default::default()
                })
                .collect(),
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    assert!(b.recap_job().is_err(), "a running match has no recap");
    for _ in 0..3000 {
        if b.game().state().status != Status::Playing {
            break;
        }
        b.ai_step(Viewer::Player(0)).unwrap();
    }
    (dir, b)
}

#[test]
fn a_recap_tells_the_match_as_it_was() {
    let (_dir, b) = play(11);
    let s = b.game().state();
    let Status::Finished { winners, .. } = &s.status else {
        panic!("the match should end");
    };
    let r = b.recap_job().unwrap().run().unwrap();
    println!("{}", serde_json::to_string_pretty(&r).unwrap());
    assert_eq!(r.players, ["Ana", "Ben"]);
    assert_eq!(&r.winners, winners);
    assert_eq!(r.turns, s.turn);

    // The chart ends where the match did, and starts at the starting amount.
    let c = &r.charts[0];
    assert!(c.decides && c.name == "Health", "{}", c.name);
    for p in 0..2 {
        assert_eq!(c.players[p].len(), s.turn as usize + 1);
        assert_eq!(c.players[p][0], 20);
        assert_eq!(*c.players[p].last().unwrap(), s.players[p].resources[&c.id]);
    }

    // Every turn once, in order, each ending later than the one before.
    let turns: Vec<u32> = r.timeline.iter().map(|t| t.turn).collect();
    assert_eq!(turns, (1..=s.turn).collect::<Vec<_>>());
    assert!(r.timeline.windows(2).all(|w| w[0].step < w[1].step));
    assert!(r.timeline.windows(2).all(|w| w[0].player != w[1].player));
    assert_eq!(
        r.timeline.last().unwrap().step,
        b.game().record().commands.len()
    );
    assert!(r
        .timeline
        .last()
        .unwrap()
        .lines
        .iter()
        .any(|l| l.contains("lost:") || l.contains("won:")));

    // No card did more damage to players than was dealt.
    assert!(!r.cards.is_empty() && r.cards.len() <= 6);
    let dealt: i64 = s
        .log
        .iter()
        .filter_map(|e| match &e.event {
            Event::Damaged {
                player: Some(_),
                amount,
                ..
            } => Some(*amount),
            _ => None,
        })
        .sum();
    let told: i64 = r
        .cards
        .iter()
        .filter_map(|c| {
            c.text
                .split(" damage to players")
                .next()?
                .parse::<i64>()
                .ok()
        })
        .sum();
    assert!(told > 0 && told <= dealt, "{told} of {dealt}");
    if let Some(t) = &r.turning {
        assert!(t.from_turn <= t.to_turn && t.to_turn <= s.turn);
    }
}

#[test]
fn a_team_match_is_told_for_the_whole_team() {
    let (_dir, b) = play_as(5, &["Ana", "Ben", "Cleo", "Dan"], |r| {
        r.players = 4;
        let health = (r.win_conditions.iter())
            .find_map(|w| {
                serde_json::to_value(w).unwrap()["resourceId"]
                    .as_str()
                    .map(String::from)
            })
            .unwrap();
        r.teams = serde_json::from_value(
            json!({"seats": [0, 1, 0, 1], "shared": [health], "turns": "together"}),
        )
        .unwrap();
    });
    let s = b.game().state();
    let Status::Finished { winners, .. } = &s.status else {
        panic!("the match should end");
    };
    assert_eq!(winners.len(), 2);
    let r = b.recap_job().unwrap().run().unwrap();
    // The team's amount goes the same way for each member, to its end.
    let c = &r.charts[0];
    assert!(c.decides);
    assert_eq!(
        (&c.players[0], &c.players[1]),
        (&c.players[2], &c.players[3])
    );
    for p in 0..4 {
        assert_eq!(*c.players[p].last().unwrap(), s.players[p].resources[&c.id]);
    }
    let lines = || r.timeline.iter().flat_map(|t| &t.lines);
    assert!(lines().any(|l| l.contains("Ana and Cleo's Health went from")));
    assert!(!lines().any(|l| l.starts_with("Cleo's Health")));
    // Both teams' turns make a round.
    let t = r.turning.expect("a team's match turns too");
    assert!(t.to_turn - t.from_turn <= 1, "{t:?}");
    let names: Vec<&str> = winners.iter().map(|w| r.players[*w].as_str()).collect();
    assert!(t.text.starts_with(&names.join(" and ")), "{}", t.text);
}
