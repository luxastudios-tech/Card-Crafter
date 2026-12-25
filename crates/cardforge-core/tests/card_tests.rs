//! Card tests: record moves once, run them again after the game changes.

use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::card_tests::{self, CardTestResult, TestStatus};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::{self, cards, demo};
use serde_json::json;

const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";
const TIDE_WARDEN: &str = "cf0de007-0000-4000-8000-000000000003";
const FROST_BOLT: &str = "cf0de007-0000-4000-8000-000000000018";

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
    registry: Registry,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Card Tests", "").unwrap();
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
    fn start(&self, seed: u64, decks: Vec<Vec<String>>, seats: Vec<Seat>) -> Bench {
        self.start_in(None, seed, decks, seats)
    }

    fn start_in(
        &self,
        format: Option<&str>,
        seed: u64,
        decks: Vec<Vec<String>>,
        seats: Vec<Seat>,
    ) -> Bench {
        Bench::start(
            &self.project,
            &self.registry,
            BenchSetup {
                scenario: None,
                keep_decks: false,
                format: format.map(Into::into),
                secondary: vec![],
                decks,
                seed: Some(seed),
                first_player: Some(0),
                developer: true,
                seats,
                always_ask: false,
                leaders: vec![],
                opponents: vec![],
                background: Default::default(),
            },
        )
        .unwrap()
    }

    fn run(&self) -> Vec<CardTestResult> {
        card_tests::prepare(&self.project, &self.registry, None).run()
    }

    /// Change a card's printed value, as saving it in the card editor does.
    fn edit(&self, id: &str, field: &str, value: serde_json::Value) {
        let mut c = cards::list(self.project.db(), &Default::default())
            .unwrap()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap();
        c.values.insert(field.into(), value);
        let conn = self.project.db().conn();
        conn.execute(
            "UPDATE cards SET data = ?1 WHERE id = ?2",
            [serde_json::to_string(&c.values).unwrap(), id.to_string()],
        )
        .unwrap();
    }
}

fn ok(b: &mut Bench, player: usize, c: Command) {
    let v = b.apply(player, c, Viewer::Developer).unwrap();
    assert!(v.error.is_none(), "{:?}", v.error);
}

/// Move a card of `player` to the field with developer tools.
fn put(b: &mut Bench, player: usize, card: &str) -> InstanceId {
    let s = b.game().state();
    let id = s
        .instances
        .values()
        .find(|i| i.card_id == card && i.owner == player)
        .unwrap()
        .id;
    ok(
        b,
        player,
        Command::MoveCard {
            instance: id,
            zone: "field".into(),
            owner: None,
            position: Position::Top,
        },
    );
    id
}

fn simple(f: &Fixture) -> Bench {
    f.start(
        5,
        vec![vec![EMBER_SCOUT.into(); 20], vec![TIDE_WARDEN.into(); 20]],
        vec![],
    )
}

#[test]
fn a_test_says_what_changed_after_a_card_is_edited() {
    let f = fixture();
    let mut b = simple(&f);
    put(&mut b, 0, EMBER_SCOUT);
    put(&mut b, 1, TIDE_WARDEN);
    let file = card_tests::save(&f.project, &b, " Warden stays ", 1, None).unwrap();
    let r = f.run();
    assert_eq!(r.len(), 1);
    assert_eq!(
        (r[0].status, r[0].name.as_str()),
        (TestStatus::Same, "Warden stays")
    );
    assert_eq!(r[0].commands, 1, "only the moves from the chosen step");

    f.edit(TIDE_WARDEN, "health", json!(9));
    let r = f.run();
    assert_eq!(r[0].status, TestStatus::Different);
    assert_eq!(
        r[0].messages,
        ["Tide Warden (Player 2) has Health 9, not 4."]
    );
    // The new number is right: expect it from now on.
    card_tests::accept(&f.project, &f.registry, &file).unwrap();
    assert_eq!(f.run()[0].status, TestStatus::Same);

    // A deleted card says so instead of passing.
    cards::trash(&f.project, &[TIDE_WARDEN.to_string()]).unwrap();
    let r = f.run();
    assert_eq!(r[0].status, TestStatus::CannotStart);
    assert!(card_tests::accept(&f.project, &f.registry, &file).is_err());

    card_tests::rename(&f.project, &file, "Other").unwrap();
    assert_eq!(f.run()[0].name, "Other");
    card_tests::delete(&f.project, &file).unwrap();
    assert!(f.run().is_empty());
    assert!(card_tests::delete(&f.project, "../project.json").is_err());
}

#[test]
fn a_refused_move_stops_the_test_with_its_reason() {
    let f = fixture();
    let decks = vec![vec![FROST_BOLT.into(); 20], vec![TIDE_WARDEN.into(); 20]];
    let mut b = f.start(5, decks, vec![]);
    let warden = put(&mut b, 1, TIDE_WARDEN);
    ok(
        &mut b,
        0,
        Command::MoveCard {
            instance: warden,
            zone: "hand".into(),
            owner: None,
            position: Position::Top,
        },
    );
    card_tests::save(&f.project, &b, "Two moves", 0, None).unwrap();
    // The match cannot make that move when the zone is gone.
    let path = f
        .project
        .root()
        .join("matches/tests")
        .join(&card_tests::list(&f.project)[0]);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replacen("\"zone\": \"field\"", "\"zone\": \"nowhere\"", 1),
    )
    .unwrap();
    let r = f.run();
    assert_eq!(r[0].status, TestStatus::Stopped, "{:?}", r[0]);
    assert!(
        r[0].messages[0].starts_with("Move 1 of 2 is refused now"),
        "{:?}",
        r[0].messages
    );
    // It still opens, up to there.
    let (b, stopped) = card_tests::open(&f.project, &f.registry, &r[0].file).unwrap();
    assert!(stopped.is_some());
    assert_eq!(b.game().record().commands.len(), 0);
}

#[test]
fn tests_cut_from_real_matches_give_the_same_result() {
    let f = fixture();
    let decks: Vec<Vec<String>> = demo::decks().iter().take(2).map(|d| d.card_ids()).collect();
    for seed in [2, 13] {
        let seats = vec![
            Seat {
                ai: Some(ai::AiLevel::Easy),
                ..Default::default()
            };
            2
        ];
        let mut b = f.start(seed, decks.clone(), seats);
        for _ in 0..70 {
            if b.game().state().status != Status::Playing {
                break;
            }
            b.ai_step(Viewer::Developer).unwrap();
        }
        let n = b.game().record().commands.len();
        let mut saved = 0;
        for from in (0..n).step_by(9) {
            // Some steps have something waiting, where a test cannot start.
            if card_tests::save(
                &f.project,
                &b,
                &format!("{seed} from {from}"),
                from,
                Some(n.min(from + 15)),
            )
            .is_ok()
            {
                saved += 1;
            }
        }
        assert!(saved > 2, "seed {seed}: {saved} of {n} moves");
    }
    for r in f.run() {
        assert_eq!(r.status, TestStatus::Same, "{}: {:?}", r.name, r.messages);
        assert!(
            r.commands <= 15,
            "{} was kept whole ({} moves)",
            r.name,
            r.commands
        );
    }
}

#[test]
fn a_test_needs_a_name_and_a_move() {
    let f = fixture();
    let mut b = simple(&f);
    assert!(card_tests::save(&f.project, &b, "Empty", 0, None).is_err());
    put(&mut b, 0, EMBER_SCOUT);
    assert!(card_tests::save(&f.project, &b, "  ", 0, None).is_err());
    assert!(card_tests::save(&f.project, &b, "Fine", 0, None).is_ok());
}

#[test]
fn a_test_plays_by_the_format_it_was_made_in() {
    let f = fixture();
    let decks = || vec![vec![EMBER_SCOUT.into(); 20], vec![TIDE_WARDEN.into(); 20]];
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    let mut opening = rules.setup.clone();
    opening.starting_hand = 1;
    rules.formats = serde_json::from_value(json!([
        {"id": "quick", "name": "Quick", "setup": opening}
    ]))
    .unwrap();
    setup::save_rules(&f.project, &rules).unwrap();
    let mut b = f.start_in(Some("quick"), 5, decks(), vec![]);
    put(&mut b, 0, EMBER_SCOUT);
    card_tests::save(&f.project, &b, "Quick", 0, None).unwrap();
    let mut b = simple(&f);
    put(&mut b, 0, EMBER_SCOUT);
    card_tests::save(&f.project, &b, "Main", 0, None).unwrap();
    assert!(f.run().iter().all(|r| r.status == TestStatus::Same));

    // Without its format, only the first one can no longer be played.
    rules.formats.clear();
    setup::save_rules(&f.project, &rules).unwrap();
    let status = |name: &str| {
        let r = f.run().into_iter().find(|r| r.name == name).unwrap();
        (r.status, r.messages.join(" "))
    };
    assert_eq!(status("Main").0, TestStatus::Same);
    let (s, why) = status("Quick");
    assert_eq!(s, TestStatus::CannotStart, "{why}");
}
