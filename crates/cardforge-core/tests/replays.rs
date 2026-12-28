//! Replay theater: watching a recorded match step by step, and the matches
//! Homebrew Player keeps. Runs on the demo game.

use cardforge_core::decks;
use cardforge_core::engine::ai::AiLevel;
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::theater::Theater;
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, key::KeyStore};
use cardforge_core::replays::{ReplaySource, KEEP_LAST};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::{self, demo};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn registry() -> Registry {
    Registry {
        effects: vec![],
        conflicts: vec![],
    }
}

fn project(dir: &Path) -> Project {
    let project = Project::create(dir, "Replays", "").unwrap();
    demo::add(&project).unwrap();
    decks::add_demo(&project).unwrap();
    project
}

fn edit_table(p: &Project, edit: impl Fn(&mut Value)) {
    let mut rules = serde_json::to_value(setup::snapshot(p.db()).unwrap().rules).unwrap();
    edit(&mut rules);
    setup::save_rules(p, &serde_json::from_value(rules).unwrap()).unwrap();
}

/// A match on the first two decks, with hidden hands.
fn start(p: &Project, lists: &[Vec<(String, u32)>], seed: u64) -> Bench {
    let deck = |i: usize| -> Vec<String> {
        lists[i]
            .iter()
            .flat_map(|(id, n)| vec![id.clone(); *n as usize])
            .collect()
    };
    let setup: BenchSetup = serde_json::from_value(json!({
        "decks": [deck(0), deck(1)], "seed": seed, "developer": false,
        "seats": [{ "name": "Kim" }, { "name": "Rival", "ai": AiLevel::Easy }],
    }))
    .unwrap();
    Bench::start(p, &registry(), setup).unwrap()
}

fn deck_lists(p: &Project) -> Vec<Vec<(String, u32)>> {
    decks::list(p.db())
        .unwrap()
        .into_iter()
        .map(|d| d.cards.into_iter().map(|c| (c.card_id, c.count)).collect())
        .collect()
}

/// Player 1 passes for `turns` turns, then gives up; the computer plays.
fn play(b: &mut Bench, turns: u32) {
    for _ in 0..600 {
        let v = b.view(Viewer::Player(0), None).unwrap();
        if matches!(v.view.status, Status::Finished { .. }) {
            return;
        }
        if v.ai_to_act {
            b.ai_step(Viewer::Player(0)).unwrap();
            continue;
        }
        let end = b
            .apply(0, Command::EndTurn, Viewer::Player(0))
            .unwrap()
            .error;
        if end.is_some() || b.game().state().turn > turns {
            let v = b.apply(0, Command::Concede, Viewer::Player(0)).unwrap();
            assert!(v.error.is_none(), "{:?}", v.error);
        }
    }
    panic!("the match does not end");
}

#[test]
fn a_match_is_watched_step_by_step_from_either_side() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let mut b = start(&p, &deck_lists(&p), 7);
    play(&mut b, 5);
    let record = b.game().record().clone();
    let mut t = Theater::open(&p, &registry(), record.clone(), None).unwrap();
    let info = t.info().clone();
    assert_eq!(info.steps, record.commands.len());
    assert_eq!(info.players, ["Kim", "Rival"]);
    assert_eq!(info.winners, Some(vec![1]));
    assert_eq!(info.changed, None);
    let numbers: Vec<u32> = info.turns.iter().map(|t| t.turn).collect();
    let expected: Vec<u32> = (1..=b.game().state().turn).collect();
    assert_eq!(numbers, expected);

    // A turn's first step shows that turn, and the step before does not.
    for s in &info.turns {
        let v = t.view(s.step, Viewer::Player(0)).unwrap().view;
        assert_eq!((v.turn, v.active_player), (s.turn, s.player));
        if s.step > 0 {
            assert!(t.view(s.step - 1, Viewer::Player(0)).unwrap().view.turn < s.turn);
        }
    }

    // Each side sees its own hand; nothing can be pressed.
    let hand = |v: &view::MatchView, p: usize| {
        v.zones
            .iter()
            .find(|z| z.zone == "hand" && z.owner == Some(p))
            .map(|z| z.cards.is_some())
            .unwrap()
    };
    let last = info.steps;
    let kim = t.view(last / 2, Viewer::Player(0)).unwrap();
    assert!(hand(&kim.view, 0) && !hand(&kim.view, 1));
    let rival = t.view(last / 2, Viewer::Player(1)).unwrap();
    assert!(!hand(&rival.view, 0) && hand(&rival.view, 1));
    let both = t.view(last / 2, Viewer::Developer).unwrap();
    assert!(hand(&both.view, 0) && hand(&both.view, 1));
    assert!(both.view.actions.is_none() && !both.view.developer_mode && both.ai.is_empty());
    // Past the end is the end, as the match itself stood.
    let end = t.view(last + 9, Viewer::Player(0)).unwrap();
    assert_eq!(end.commands, last);
    assert_eq!(
        end.view.log.len(),
        b.view(Viewer::Player(0), None).unwrap().view.log.len()
    );
}

struct Published {
    _dir: tempfile::TempDir,
    project: Project,
    key: cardforge_core::publish::key::PublisherKey,
    library: Library,
    root: PathBuf,
}

impl Published {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let project = project(&root.join("project"));
        edit_table(&project, |r| r["table"]["replays"] = json!(true));
        let key = KeyStore::new(&root.join("keys")).create("Maker").unwrap();
        Published {
            _dir: dir,
            project,
            key,
            library: Library::new(&root.join("player")),
            root,
        }
    }

    /// Publish and install a version; returns the game's id.
    fn release(&mut self, version: &str) -> String {
        let sandbox = Sandbox::new(Limits::default()).unwrap();
        let mut req = publish::defaults(&self.project).unwrap().request;
        req.version = version.into();
        req.decks = decks::list(self.project.db())
            .unwrap()
            .into_iter()
            .take(2)
            .map(|d| d.id)
            .collect();
        publish::player_terms::save(&self.project, "Be kind to each other.").unwrap();
        let file = publish::publish(
            &mut self.project,
            &registry(),
            &sandbox,
            &self.key,
            &req,
            None,
        )
        .unwrap()
        .path;
        self.library.install(&file, &sandbox).unwrap().id
    }

    fn play(&self, id: &str, game: &Project, seed: u64, turns: u32) {
        let lists: Vec<Vec<(String, u32)>> = self
            .library
            .decks(id, game)
            .unwrap()
            .into_iter()
            .map(|d| {
                d.deck
                    .cards
                    .into_iter()
                    .map(|c| (c.card_id, c.count))
                    .collect()
            })
            .collect();
        let mut b = start(game, &lists, seed);
        self.library.keep_replay(id, game, &b).unwrap();
        play(&mut b, turns);
        self.library.keep_replay(id, game, &b).unwrap();
        // Told twice, kept once.
        self.library.keep_replay(id, game, &b).unwrap();
    }

    fn watch(&self, id: &str, game: &Project, source: ReplaySource) -> Result<usize, String> {
        self.library
            .watch_replay(id, game, &registry(), &source)
            .map(|t| t.info().steps)
            .map_err(|e| e.to_string())
    }
}

#[test]
fn the_player_keeps_the_last_matches_and_the_favorites() {
    let mut f = Published::new();
    let id = f.release("1.0.0");
    let game = f.library.open(&id).unwrap();
    f.play(&id, &game, 1, 1);
    let first = f.library.replays(&id).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].players, ["Kim", "Rival"]);
    assert_eq!(first[0].winners, [1]);
    f.library
        .favorite_replay(&id, &first[0].file, true)
        .unwrap();
    for seed in 2..KEEP_LAST as u64 + 5 {
        f.play(&id, &game, seed, 1);
    }
    let list = f.library.replays(&id).unwrap();
    assert_eq!(list.len(), KEEP_LAST + 1);
    assert!(list.iter().any(|r| r.file == first[0].file && r.favorite));
    f.library.delete_replay(&id, &first[0].file).unwrap();
    assert_eq!(f.library.replays(&id).unwrap().len(), KEEP_LAST);
    assert!(f.library.delete_replay(&id, "../decks.json").is_err());
}

#[test]
fn a_game_without_replays_keeps_none() {
    let mut f = Published::new();
    edit_table(&f.project, |r| r["table"]["replays"] = json!(false));
    let id = f.release("1.0.0");
    let game = f.library.open(&id).unwrap();
    f.play(&id, &game, 1, 1);
    assert!(f.library.replays(&id).unwrap().is_empty());
}

#[test]
fn a_shared_replay_needs_the_same_version_of_the_game() {
    let mut f = Published::new();
    let id = f.release("1.0.0");
    let game = f.library.open(&id).unwrap();
    f.play(&id, &game, 3, 4);
    let kept = f.library.replays(&id).unwrap().remove(0);
    let shared = f
        .library
        .share_replay(&id, &kept.file, &f.root.join("mine"))
        .unwrap();
    assert_eq!(shared.extension().unwrap(), "cfreplay");
    let open = |f: &Published, game: &Project, path: &Path| {
        f.watch(&id, game, ReplaySource::Shared { path: path.into() })
    };

    // Someone else's copy of the game has other ids; the replay still fits.
    let other = Library::new(&f.root.join("friend"));
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    let package = f.root.join("player/games").join(&id).join("game.cfgame");
    other.install(&package, &sandbox).unwrap();
    let theirs = other.open(&id).unwrap();
    let source = ReplaySource::Shared {
        path: shared.clone(),
    };
    let t = other
        .watch_replay(&id, &theirs, &registry(), &source)
        .unwrap();
    assert_eq!(t.info().winners, Some(vec![1]));

    // A changed file does not play out the same, and is not shown.
    let mut raw: Value = serde_json::from_slice(&std::fs::read(&shared).unwrap()).unwrap();
    raw["match"]["record"]["setup"]["seed"] = json!(99);
    let forged = f.root.join("forged.cfreplay");
    std::fs::write(&forged, raw.to_string()).unwrap();
    assert!(open(&f, &game, &forged).unwrap_err().contains("not shown"));
    raw["gameId"] = json!("someone.else");
    std::fs::write(&forged, raw.to_string()).unwrap();
    assert!(open(&f, &game, &forged)
        .unwrap_err()
        .contains("another game"));
    std::fs::write(&forged, "{}").unwrap();
    assert!(open(&f, &game, &forged)
        .unwrap_err()
        .contains("not a replay"));
    drop(game);

    // An update that changes nothing in the match: the player's own replay
    // still shows, a shared one asks for its version.
    f.release("1.1.0");
    let game = f.library.open(&id).unwrap();
    let e = open(&f, &game, &shared).unwrap_err();
    assert!(e.contains("1.0.0") && e.contains("1.1.0"), "{e}");
    let own = || ReplaySource::Kept {
        file: kept.file.clone(),
    };
    assert!(f.watch(&id, &game, own()).is_ok());
    drop(game);

    // One that changes how the match goes: it says so.
    edit_table(&f.project, |r| r["setup"]["startingHand"] = json!(2));
    f.release("1.2.0");
    let game = f.library.open(&id).unwrap();
    let e = f.watch(&id, &game, own()).unwrap_err();
    assert!(e.contains("plays it differently"), "{e}");
}
