//! Tester reports: from a published game with ids of its own back to the
//! project it was published from.

use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::feedback::{self, ReportedGame};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, key::KeyStore};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::demo;
use cardforge_core::{decks, CoreError};
use std::path::{Path, PathBuf};

fn none() -> Registry {
    Registry {
        effects: vec![],
        conflicts: vec![],
    }
}

fn message(e: CoreError) -> String {
    match e {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

/// The creator's project, published as a tester version, and the library it
/// was installed in.
fn published(dir: &Path) -> (Project, Library, String) {
    let mut p = Project::create(&dir.join("mine"), "Five Realms", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    let key = KeyStore::new(&dir.join("keys")).create("Maker").unwrap();
    let mut req = publish::defaults(&p).unwrap().request;
    req.decks = decks::list(p.db())
        .unwrap()
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    req.tester = true;
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut p, &none(), &sandbox, &key, &req, None)
        .unwrap()
        .path;
    let library = Library::new(&dir.join("player"));
    let game = library.install(&file, &sandbox).unwrap();
    assert!(game.tester);
    assert!(library.get(&game.id).unwrap().tester);
    (p, library, game.id)
}

fn play(game: &Project, moves: usize) -> Bench {
    let decks: Vec<Vec<String>> = decks::list(game.db())
        .unwrap()
        .iter()
        .map(|d| {
            d.cards
                .iter()
                .flat_map(|c| vec![c.card_id.clone(); c.count as usize])
                .collect()
        })
        .collect();
    let seat = Seat {
        ai: Some(ai::AiLevel::Easy),
        ..Default::default()
    };
    let mut b = Bench::start(
        game,
        &none(),
        BenchSetup {
            format: None,
            scenario: None,
            keep_decks: false,
            secondary: vec![],
            decks,
            seed: Some(3),
            first_player: Some(0),
            developer: false,
            seats: vec![seat; 2],
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    for _ in 0..moves {
        b.ai_step(Viewer::Player(0)).unwrap();
    }
    b
}

fn write(dir: &Path, game: &Project, id: &str, bench: Option<&Bench>, name: &str) -> PathBuf {
    feedback::write_report(
        game,
        ReportedGame {
            id,
            name: "Five Realms",
            version: "1.0.0",
        },
        bench,
        " Kim ",
        " The golem vanished. ",
        &dir.join(name),
    )
    .unwrap()
}

#[test]
fn a_report_from_a_published_game_plays_in_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mine, library, id) = published(dir.path());
    let game = library.open(&id).unwrap();
    let b = play(&game, 40);
    let path = write(dir.path(), &game, &id, Some(&b), "first");
    assert_eq!(path.extension().unwrap(), "cfreport");

    let file = feedback::add(&mine, &path).unwrap();
    let list = feedback::list(&mine);
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].tester.as_str(), list[0].note.as_str()),
        ("Kim", "The golem vanished.")
    );
    assert_eq!(list[0].turn, Some(b.game().state().turn));

    let (mut again, changed) = feedback::open(&mine, &none(), &file).unwrap();
    assert_eq!(changed, None);
    // The same match, with the project's own cards.
    let names = |b: &Bench| -> Vec<(String, usize, bool)> {
        let g = b.game();
        g.state()
            .instances
            .values()
            .map(|i| (g.def().card_name(&i.card_id), i.zone, i.tapped))
            .collect()
    };
    assert_eq!(names(&again), names(&b));
    assert_ne!(
        again.game().record().setup.decks,
        b.game().record().setup.decks,
        "the installed game has ids of its own"
    );
    let view = again.view_at(0, Viewer::Developer).unwrap();
    assert_eq!(view.notes[0].text, "Kim: The golem vanished.");

    // The same file is not added twice; a report can be dealt with and removed.
    assert!(message(feedback::add(&mine, &path).unwrap_err()).contains("already"));
    feedback::set_done(&mine, &file, true).unwrap();
    assert!(feedback::list(&mine)[0].done);

    // After a rule change that matters, it says the match goes differently.
    let mut rules = cardforge_core::setup::get_rules(mine.db()).unwrap();
    rules.setup.starting_hand += 1;
    cardforge_core::setup::save_rules(&mine, &rules).unwrap();
    let (_, changed) = feedback::open(&mine, &none(), &file).unwrap();
    assert!(changed.is_some());

    feedback::delete(&mine, &file).unwrap();
    assert!(feedback::list(&mine).is_empty());
}

#[test]
fn reports_that_do_not_belong_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mine, library, id) = published(dir.path());
    let game = library.open(&id).unwrap();
    // A report without a match is only a note.
    let path = write(dir.path(), &game, &id, None, "note.cfreport");
    let other = Project::create(&dir.path().join("other"), "Other", "").unwrap();
    assert!(message(feedback::add(&other, &path).unwrap_err())
        .contains("not published from this project"));
    let file = feedback::add(&mine, &path).unwrap();
    assert_eq!(feedback::list(&mine)[0].turn, None);
    assert!(feedback::open(&mine, &none(), &file).is_err());

    let junk = dir.path().join("junk.cfreport");
    for text in [
        "",
        "{}",
        "[1]",
        "{\"format\":\"homebrew-report\",\"formatVersion\":1}",
    ] {
        std::fs::write(&junk, text).unwrap();
        assert!(
            message(feedback::add(&mine, &junk).unwrap_err()).contains("not a tester report"),
            "{text}"
        );
    }
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &junk,
        text.replace("\"formatVersion\": 1", "\"formatVersion\": 2"),
    )
    .unwrap();
    assert!(message(feedback::add(&mine, &junk).unwrap_err()).contains("newer version"));
    assert!(feedback::delete(&mine, "../../project.json").is_err());
}
