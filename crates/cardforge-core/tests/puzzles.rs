//! Puzzles: finding out whether one can be solved, keeping the solution,
//! and how an attempt ends. Runs on the demo game.

use cardforge_core::decks;
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::puzzle::{self, Attempt, PuzzleCheck, PuzzleState, Verdict};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, key::KeyStore};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards;
use cardforge_core::setup::demo;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::scenario::{PuzzleData, ScenarioCard, ScenarioData, ScenarioPlayer};
use cardforge_core::setup::{self, ItemInput};
use std::collections::BTreeMap;
use std::time::Duration;

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
    registry: Registry,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Puzzles", "").unwrap();
    demo::add(&project).unwrap();
    Fixture {
        _dir: dir,
        project,
        registry: Registry {
            effects: vec![],
            conflicts: vec![],
        },
    }
}

impl Fixture {
    fn card(&self, name: &str) -> String {
        cards::list(self.project.db(), &Default::default())
            .unwrap()
            .into_iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no card {name}"))
            .id
    }

    fn place(&self, name: &str, player: usize, zone: &str, copies: u32) -> ScenarioCard {
        serde_json::from_value(serde_json::json!({
            "cardId": self.card(name), "player": player, "zone": zone, "copies": copies,
        }))
        .unwrap()
    }

    /// Player 1 to act in the main phase; Player 2 has `health` left.
    fn board(&self, health: i64, cards: Vec<ScenarioCard>) -> ScenarioData {
        let id = setup::snapshot(self.project.db())
            .unwrap()
            .resources
            .into_iter()
            .find(|r| r.name == "Health")
            .unwrap()
            .id;
        ScenarioData {
            turn: 5,
            phase: Some("main".into()),
            players: vec![
                ScenarioPlayer::default(),
                ScenarioPlayer {
                    resources: BTreeMap::from([(id, health)]),
                    ..Default::default()
                },
            ],
            cards,
            puzzle: Some(PuzzleData {
                hint: "Burn it.".into(),
                order: None,
            }),
            ..Default::default()
        }
    }

    fn save(&self, id: Option<&str>, name: &str, d: &ScenarioData) -> String {
        setup::save_item(
            &self.project,
            SetupKind::Scenario,
            ItemInput {
                id: id.map(Into::into),
                name: name.into(),
                data: serde_json::to_value(d).unwrap(),
            },
        )
        .unwrap()
        .id
    }

    fn check(&self, id: &str) -> PuzzleCheck {
        let found = puzzle::prepare(&self.project, &self.registry, id)
            .unwrap()
            .run_for(Duration::from_secs(60))
            .unwrap();
        puzzle::keep(&self.project, found).unwrap()
    }

    fn state(&self, id: &str) -> PuzzleState {
        puzzle::statuses(&self.project, &self.registry)
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
            .state
    }

    fn play(&self, id: &str) -> Bench {
        let s = puzzle::setup(&self.project, id, "Kim").unwrap();
        Bench::start(&self.project, &self.registry, s).unwrap()
    }
}

/// Sell Searing Bolts for 1 Energy each, straight to the buyer's hand.
fn add_shop(f: &Fixture) {
    let snap = setup::snapshot(f.project.db()).unwrap();
    let energy = &snap
        .resources
        .iter()
        .find(|r| r.name == "Energy")
        .unwrap()
        .id;
    let mut rules = snap.rules.clone();
    for z in [
        serde_json::json!({"id": "row", "name": "Row", "shared": true}),
        serde_json::json!({"id": "supply", "name": "Supply", "shared": true, "visibility": "hidden", "ordered": true}),
    ] {
        rules.zones.push(serde_json::from_value(z).unwrap());
    }
    rules.markets = serde_json::from_value(serde_json::json!([{
        "id": "shop", "name": "Shop", "row": "row", "deck": "supply", "size": 1, "refill": "turnStarts",
        "resource": energy, "price": {"kind": "fixed", "amount": 1}, "to": "hand",
        "cards": [{"cardId": f.card("Searing Bolt"), "count": 3}],
    }]))
    .unwrap();
    setup::save_rules(&f.project, &rules).unwrap();
}

#[test]
fn a_puzzle_with_a_win_is_solved_and_one_without_is_not() {
    let f = fixture();
    let hand = |bolts| {
        vec![
            f.place("Ember Crag", 0, "lands", 4),
            f.place("Searing Bolt", 0, "hand", bolts),
            f.place("Moss Golem", 0, "hand", 1),
            f.place("Moss Golem", 1, "field", 1),
            // Something to draw, so nobody loses by an empty deck.
            f.place("Ember Crag", 0, "deck", 5),
            f.place("Mossy Hollow", 1, "deck", 5),
        ]
    };
    let id = f.save(None, "Two bolts", &f.board(4, hand(2)));
    assert_eq!(f.state(&id), PuzzleState::Unchecked);
    let r = f.check(&id);
    assert_eq!(r.verdict, Verdict::Solved);
    assert!(!r.luck);
    assert_eq!(
        r.moves
            .iter()
            .filter(|m| m.contains("plays Searing Bolt"))
            .count(),
        2,
        "{:?}",
        r.moves
    );
    assert_eq!(f.state(&id), PuzzleState::Solvable);

    // The kept solution can be watched, and wins in time.
    let (b, stopped) = puzzle::open_solution(&f.project, &f.registry, &id).unwrap();
    assert_eq!(stopped, None);
    assert_eq!(puzzle::attempt(b.game()), Some(Attempt::Solved));

    // One more Health and it cannot be done: the kept solution is broken.
    f.save(Some(&id), "Two bolts", &f.board(5, hand(2)));
    assert_eq!(f.state(&id), PuzzleState::Broken);
    let r = f.check(&id);
    assert_eq!(r.verdict, Verdict::NoSolution);
}

/// Make the main phase one where everyone places cards face down.
fn place_secretly(f: &Fixture, cards: u32) {
    let mut rules = setup::snapshot(f.project.db()).unwrap().rules;
    let main = rules.phases.iter_mut().find(|p| p.id == "main").unwrap();
    main.secret = Some(serde_json::from_value(serde_json::json!({"cards": cards})).unwrap());
    setup::save_rules(&f.project, &rules).unwrap();
}

#[test]
fn a_puzzle_in_a_secret_phase_waits_for_everyone() {
    let f = fixture();
    place_secretly(&f, 2);
    let id = f.save(
        None,
        "Placed bolts",
        &f.board(
            4,
            vec![
                f.place("Ember Crag", 0, "lands", 4),
                f.place("Searing Bolt", 0, "hand", 2),
                f.place("Ember Crag", 0, "deck", 5),
                // The opponent has a card to place too, so they pick as well.
                f.place("Mossy Hollow", 1, "hand", 1),
                f.place("Mossy Hollow", 1, "deck", 5),
            ],
        ),
    );
    let r = f.check(&id);
    assert_eq!(r.verdict, Verdict::Solved, "{r:?}");
}

#[test]
fn an_attempt_ends_with_the_turn_and_a_win_can_be_kept() {
    let f = fixture();
    let id = f.save(
        None,
        "One bolt",
        &f.board(
            2,
            vec![
                f.place("Ember Crag", 0, "lands", 2),
                f.place("Searing Bolt", 0, "hand", 1),
                f.place("Ember Crag", 0, "deck", 5),
                f.place("Mossy Hollow", 1, "deck", 5),
            ],
        ),
    );
    let mut b = f.play(&id);
    assert_eq!(puzzle::attempt(b.game()), Some(Attempt::Playing));
    assert!(puzzle::keep_played(&f.project, &f.registry, &b).is_err());
    b.apply(0, Command::EndTurn, Viewer::Player(0)).unwrap();
    assert_eq!(puzzle::attempt(b.game()), Some(Attempt::Failed));

    // Solve it by hand: the moves of the check, played on a fresh board.
    f.check(&id);
    let (solved, _) = puzzle::open_solution(&f.project, &f.registry, &id).unwrap();
    let mut b = f.play(&id);
    for c in &solved.game().record().commands {
        let v = b
            .apply(c.player, c.command.clone(), Viewer::Player(0))
            .unwrap();
        assert!(v.error.is_none(), "{:?}", v.error);
    }
    std::fs::remove_file(f.project.root().join("matches/puzzles.json")).unwrap();
    assert_eq!(f.state(&id), PuzzleState::Unchecked);
    puzzle::keep_played(&f.project, &f.registry, &b).unwrap();
    assert_eq!(f.state(&id), PuzzleState::Solvable);

    // A scenario that is no puzzle is not listed.
    let mut plain = f.board(2, vec![]);
    plain.puzzle = None;
    let other = f.save(None, "Plain", &plain);
    assert_eq!(puzzle::statuses(&f.project, &f.registry).unwrap().len(), 1);
    assert!(puzzle::setup(&f.project, &other, "").is_err());
}

#[test]
fn a_puzzle_brings_no_saved_deck() {
    let f = fixture();
    let mut d = f.board(2, vec![]);
    d.players[0].deck_id = Some("x".into());
    let r = setup::save_item(
        &f.project,
        SetupKind::Scenario,
        ItemInput {
            id: None,
            name: "P".into(),
            data: serde_json::to_value(&d).unwrap(),
        },
    );
    assert!(r
        .unwrap_err()
        .to_string()
        .contains("cannot use a saved deck"));
}

#[test]
fn players_solve_a_published_games_puzzles_in_order() {
    let mut f = fixture();
    decks::add_demo(&f.project).unwrap();
    let board = |f: &Fixture, health, lands| {
        f.board(
            health,
            vec![
                f.place("Ember Crag", 0, "lands", lands),
                f.place("Searing Bolt", 0, "hand", 2),
                f.place("Ember Crag", 0, "deck", 5),
                f.place("Mossy Hollow", 1, "deck", 5),
            ],
        )
    };
    let one = f.save(None, "First", &board(&f, 2, 2));
    let two = f.save(None, "Second", &board(&f, 4, 4));
    let mut plain = board(&f, 9, 1);
    plain.puzzle = None;
    f.save(None, "My test board", &plain);

    let dir = tempfile::tempdir().unwrap();
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    let key = KeyStore::new(&dir.path().join("keys"))
        .create("Maker")
        .unwrap();
    let mut req = publish::defaults(&f.project).unwrap().request;
    req.decks = decks::list(f.project.db())
        .unwrap()
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    f.check(&one);
    let c = publish::check(&f.project, &f.registry, Some(&key), &req).unwrap();
    assert!(
        c.errors
            .iter()
            .any(|e| e.contains("\"Second\" has not been solved")),
        "{:?}",
        c.errors
    );
    assert!(!c.errors.iter().any(|e| e.contains("First")));
    f.check(&two);
    publish::player_terms::save(&f.project, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut f.project, &f.registry, &sandbox, &key, &req, None)
        .unwrap()
        .path;

    let library = Library::new(&dir.path().join("player"));
    let id = library.install(&file, &sandbox).unwrap().id;
    let game = library.open(&id).unwrap();
    // The creator's own test board stays home.
    let list = library.puzzles(&id, &game).unwrap();
    let shown: Vec<_> = list
        .iter()
        .map(|p| (p.name.as_str(), p.solved, p.open))
        .collect();
    assert_eq!(shown, [("First", false, true), ("Second", false, false)]);
    assert!(library
        .puzzle_setup(&id, &game, &list[1].id, "Kim")
        .is_err());

    let setup = library
        .puzzle_setup(&id, &game, &list[0].id, "Kim")
        .unwrap();
    let mut b = Bench::start(&game, &f.registry, setup).unwrap();
    assert!(!library.puzzle_solved(&id, &game, b.game()).unwrap());
    // The creator's solution works move for move in the published game.
    let (solved, _) = puzzle::open_solution(&f.project, &f.registry, &one).unwrap();
    let mut view = None;
    for c in &solved.game().record().commands {
        let v = b
            .apply(c.player, c.command.clone(), Viewer::Player(0))
            .unwrap();
        assert!(v.error.is_none(), "{:?}", v.error);
        view = v.puzzle;
    }
    let view = view.unwrap();
    assert_eq!((view.name.as_str(), view.state), ("First", Attempt::Solved));
    assert_eq!(view.hint, "Burn it.");
    assert!(library.puzzle_solved(&id, &game, b.game()).unwrap());
    assert!(library
        .reward_match(&id, &game, b.game())
        .unwrap()
        .is_none());
    let list = library.puzzles(&id, &game).unwrap();
    let shown: Vec<_> = list.iter().map(|p| (p.solved, p.open)).collect();
    assert_eq!(shown, [(true, true), (false, true)]);
}

#[test]
fn a_puzzle_can_be_won_by_buying_the_right_card() {
    let f = fixture();
    add_shop(&f);
    let mut d = f.board(
        2,
        vec![
            f.place("Ember Crag", 0, "lands", 4),
            f.place("Ember Crag", 0, "deck", 5),
            f.place("Mossy Hollow", 1, "deck", 5),
        ],
    );
    let energy = setup::snapshot(f.project.db())
        .unwrap()
        .resources
        .into_iter()
        .find(|r| r.name == "Energy")
        .unwrap()
        .id;
    d.players[0].resources.insert(energy, 5);
    let r = f.check(&f.save(None, "Shopping", &d));
    assert_eq!(r.verdict, Verdict::Solved, "{:?}", r.moves);
    assert!(
        r.moves.iter().any(|m| m == "Player 1 buys Searing Bolt"),
        "{:?}",
        r.moves
    );
}
