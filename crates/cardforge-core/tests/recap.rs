//! The match recap: checked against the match it tells about.

use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::demo;

fn play(seed: u64) -> (tempfile::TempDir, Bench) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Recap", "").unwrap();
    demo::add(&project).unwrap();
    let decks: Vec<Vec<String>> = demo::decks().iter().take(2).map(|d| d.card_ids()).collect();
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
            seats: ["Ana", "Ben"]
                .map(|n| Seat {
                    name: n.into(),
                    ai: Some(ai::AiLevel::Easy),
                    ..Default::default()
                })
                .to_vec(),
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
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
