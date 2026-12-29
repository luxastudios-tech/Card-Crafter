//! Several formats per game: a quick mode or a leader mode with its own
//! deck, opening, turn and win rules on top of the game's rules.

use cardforge_core::decks::{self, DeckEntry, DeckInput, ProblemKind};
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::{Command, Viewer};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::{self, State, Target};
use cardforge_core::setup::{self, demo};

const HEALTH: &str = "cf0de002-0000-4000-8000-000000000002";
const WATER: &str = "cf0de003-0000-4000-8000-000000000002";
const RARE: &str = "cf0de001-0000-4000-8000-000000000003";
const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn registry(p: &Project) -> Registry {
    extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    )
}

/// The demo game with a "Quick" format: 10-card decks without a leader, a
/// three-card hand and two cards drawn each turn.
fn quick_project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Formats", "").unwrap();
    demo::add(&p).unwrap();
    edit(&p, |r| {
        r.formats = vec![Format {
            id: "quick".into(),
            name: "Quick".into(),
            description: "Small decks, short matches".into(),
            deck: Some(DeckRules {
                min_size: 10,
                max_size: Some(12),
                max_copies: Some(12),
                ..Default::default()
            }),
            setup: Some(SetupRules {
                starting_hand: 3,
                ..r.setup.clone()
            }),
            turn: Some(TurnRules {
                draw_per_turn: 2,
                ..r.turn.clone()
            }),
            win_conditions: None,
        }]
    })
    .unwrap();
    (d, p)
}

fn edit(p: &Project, f: impl FnOnce(&mut GameRules)) -> Result<(), String> {
    let mut r = setup::get_rules(p.db()).unwrap();
    f(&mut r);
    setup::save_rules(p, &r)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn deck(p: &Project, name: &str, n: u32, format: Option<&str>) -> decks::Deck {
    decks::save(
        p,
        DeckInput {
            id: None,
            name: name.into(),
            description: String::new(),
            cards: vec![DeckEntry {
                card_id: EMBER_SCOUT.into(),
                count: n,
            }],
            leader_id: None,
            kind: Default::default(),
            secondary_id: None,
            prints: Default::default(),
            format_id: format.map(str::to_string),
        },
    )
    .unwrap()
}

fn bench(format: Option<&str>) -> BenchSetup {
    BenchSetup {
        scenario: None,
        keep_decks: false,
        decks: vec![vec![EMBER_SCOUT.to_string(); 20]; 2],
        seed: Some(5),
        first_player: Some(0),
        developer: true,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        secondary: vec![],
        opponents: vec![],
        format: format.map(str::to_string),
        background: Default::default(),
    }
}

fn end_turn(b: &mut Bench) {
    let v = b.apply(0, Command::EndTurn, Viewer::Developer).unwrap();
    assert_eq!(v.error, None);
}

fn hand(b: &Bench, player: usize) -> usize {
    b.game()
        .state()
        .zones
        .iter()
        .find(|z| z.zone_id == "hand" && z.owner == Some(player))
        .unwrap()
        .cards
        .len()
}

#[test]
fn formats_need_their_own_keys_names_and_working_rules() {
    let (_d, p) = quick_project();
    let base = setup::get_rules(p.db()).unwrap();
    assert_eq!(base.format_name(None), Some("Standard"));
    assert_eq!(base.format_name(Some("quick")), Some("Quick"));
    assert_eq!(base.format_name(Some("gone")), None);

    let quick = base.formats[0].clone();
    for (why, change) in [
        ("two formats are called", {
            let mut f = quick.clone();
            f.id = "other".into();
            f.name = " quick ".into();
            f
        }),
        ("key of its own", {
            let mut f = quick.clone();
            f.name = "Other".into();
            f
        }),
        ("needs a name", {
            let mut f = quick.clone();
            f.id = "other".into();
            f.name = " ".into();
            f
        }),
        // The main format has a name too.
        ("two formats are called", {
            let mut f = quick.clone();
            f.id = "other".into();
            f.name = "standard".into();
            f
        }),
    ] {
        let e = edit(&p, |r| r.formats.push(change)).unwrap_err();
        assert!(e.contains(why), "{e}");
    }

    // A format's own rules are checked, and the message names the format.
    let e = edit(&p, |r| {
        let d = r.formats[0].deck.as_mut().unwrap();
        d.min_size = 50;
    })
    .unwrap_err();
    assert!(e.contains("format \"Quick\""), "{e}");
    // A problem of the main rules is not blamed on it.
    let e = edit(&p, |r| r.players = 0).unwrap_err();
    assert!(!e.contains("Quick"), "{e}");
}

#[test]
fn an_old_game_and_its_decks_keep_the_same_data() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Plain", "").unwrap();
    demo::add(&p).unwrap();
    let rules = serde_json::to_value(setup::get_rules(p.db()).unwrap()).unwrap();
    assert!(rules.get("formats").is_none() && rules.get("mainFormat").is_none());
    let saved = deck(&p, "Plain deck", 5, None);
    assert!(serde_json::to_value(&saved)
        .unwrap()
        .get("formatId")
        .is_none());
}

#[test]
fn what_a_format_names_cannot_be_deleted_under_it() {
    let (_d, p) = quick_project();
    edit(&p, |r| {
        let d = r.formats[0].deck.as_mut().unwrap();
        d.allowed_elements = vec![WATER.into()];
        d.max_copies_by_rarity.insert(RARE.into(), 1);
    })
    .unwrap();
    let state = State::load(&p.db().conn()).unwrap();
    let used = refs::usages_of(&state, &Target::Item(SetupKind::Element, WATER.into()));
    assert!(
        used.iter().any(|u| u.detail.contains("Quick format")),
        "{used:?}"
    );
    assert!(setup::delete_item(&p, SetupKind::Element, WATER, true).is_err());
}

#[test]
fn decks_are_checked_by_the_format_they_are_built_for() {
    let (_d, p) = quick_project();
    let quick = deck(&p, "Fast", 10, Some("quick"));
    let main = deck(&p, "Slow", 10, None);
    assert!(decks::check_deck(&p, &quick.id).unwrap().valid);
    let r = decks::check_deck(&p, &main.id).unwrap();
    assert!(r.problems.iter().any(|x| x.kind == ProblemKind::TooFew));

    // Copies, renames and restored versions stay in the format.
    let copy = decks::duplicate(&p, &quick.id).unwrap();
    assert_eq!(copy.format_id.as_deref(), Some("quick"));
    let renamed = decks::rename(&p, &quick.id, "Faster").unwrap();
    assert_eq!(renamed.format_id.as_deref(), Some("quick"));

    // Files carry the format and find it again, by name when the key differs.
    let file = decks::export(&p, &quick.id).unwrap();
    assert_eq!(file.play_format.as_ref().unwrap().name, "Quick");
    let back = decks::import(&p, &file).unwrap();
    assert_eq!(back.deck.format_id.as_deref(), Some("quick"));
    let mut renamed_key = file.clone();
    renamed_key.play_format.as_mut().unwrap().id = "elsewhere".into();
    let back = decks::import(&p, &renamed_key).unwrap();
    assert_eq!(back.deck.format_id.as_deref(), Some("quick"));

    // A format that is gone: the deck stays, and says what is wrong.
    edit(&p, |r| r.formats.clear()).unwrap();
    let r = decks::check_deck(&p, &quick.id).unwrap();
    assert!(!r.valid);
    assert_eq!(r.problems[0].kind, ProblemKind::Format);
}

#[test]
fn a_match_is_played_by_its_formats_rules() {
    let (_d, p) = quick_project();
    let reg = registry(&p);
    let main_hand = setup::get_rules(p.db()).unwrap().setup.starting_hand as usize;
    assert_ne!(main_hand, 3);

    let main = Bench::start(&p, &reg, bench(None)).unwrap();
    assert_eq!(hand(&main, 1), main_hand);
    assert_eq!(main.view(Viewer::Developer, None).unwrap().format, None);

    let mut b = Bench::start(&p, &reg, bench(Some("quick"))).unwrap();
    assert_eq!(hand(&b, 1), 3);
    assert_eq!(
        b.view(Viewer::Developer, None).unwrap().format.as_deref(),
        Some("quick")
    );
    let before = hand(&b, 1);
    end_turn(&mut b);
    assert_eq!(hand(&b, 1), before + 2, "Quick draws two each turn");

    // Restart, replays and saved matches stay in the format.
    let hash = b.game().state_hash();
    let file = b.save_replay(&p, "Quick one").unwrap();
    let (opened, stopped) = Bench::open_replay(&p, &reg, &file).unwrap();
    assert!(stopped.is_none());
    assert_eq!(opened.game().state_hash(), hash);
    b.save_record(&p).unwrap();
    assert_eq!(Bench::resume(&p, &reg).unwrap().game().state_hash(), hash);
    b.restart(&p, &reg).unwrap();
    assert_eq!(hand(&b, 1), 3);

    // An unknown format is refused in words.
    let e = Bench::start(&p, &reg, bench(Some("gone")))
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("no longer part of the game"), "{e}");
}

#[test]
fn a_format_can_end_the_match_its_own_way() {
    let (_d, p) = quick_project();
    edit(&p, |r| {
        r.formats[0].win_conditions = Some(vec![WinCondition::TurnLimit {
            turns: 1,
            resource_id: Some(HEALTH.into()),
        }]);
    })
    .unwrap();
    let reg = registry(&p);
    let finished = |b: &Bench| {
        matches!(
            b.game().state().status,
            cardforge_core::engine::Status::Finished { .. }
        )
    };
    let mut quick = Bench::start(&p, &reg, bench(Some("quick"))).unwrap();
    end_turn(&mut quick);
    assert!(finished(&quick));
    let mut main = Bench::start(&p, &reg, bench(None)).unwrap();
    end_turn(&mut main);
    assert!(!finished(&main));
}

#[test]
fn a_published_game_has_its_formats_and_players_build_for_them() {
    let (_d, mut p) = quick_project();
    let quick = deck(&p, "Fast", 10, Some("quick"));
    let mut req: PublishRequest = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    req.decks = vec![quick.id];
    let key = PublisherKey::generate("Test Studio").unwrap();
    let reg = registry(&p);
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let path = publish::publish(&mut p, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;

    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&path, &sandbox()).unwrap();
    let game = lib.open(&g.id).unwrap();
    let premade = lib.decks(&g.id, &game).unwrap()[0].deck.clone();
    assert_eq!(premade.format_id.as_deref(), Some("quick"));
    assert!(lib.check_deck(&g.id, &game, &premade.id).unwrap().valid);

    let mut input = DeckInput {
        id: None,
        name: "Mine".into(),
        description: String::new(),
        cards: premade.cards.clone(),
        leader_id: None,
        kind: Default::default(),
        secondary_id: None,
        prints: Default::default(),
        format_id: premade.format_id.clone(),
    };
    let mine = lib.save_deck(&g.id, &game, input.clone()).unwrap();
    assert!(lib.check_deck(&g.id, &game, &mine.deck.id).unwrap().valid);
    let file = lib.export_deck(&g.id, &game, &mine.deck.id).unwrap();
    assert_eq!(
        lib.import_deck(&g.id, &game, &file)
            .unwrap()
            .deck
            .deck
            .format_id
            .as_deref(),
        Some("quick")
    );
    // Moved to the main format, the same cards are too few.
    input.id = Some(mine.deck.id.clone());
    input.format_id = None;
    let moved = lib.save_deck(&g.id, &game, input).unwrap();
    assert_eq!(moved.deck.format_id, None);
    assert!(!lib.check_deck(&g.id, &game, &mine.deck.id).unwrap().valid);
}
