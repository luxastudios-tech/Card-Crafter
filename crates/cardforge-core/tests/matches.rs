//! Tools around a match: explained numbers, play hints, playtest notes and
//! the coach. Runs on the demo game.

use cardforge_core::engine::ai::AiLevel;
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::explain::{Lasts, PartKind};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::demo;

const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";
const TIDE_WARDEN: &str = "cf0de007-0000-4000-8000-000000000003";
const MOSS_GOLEM: &str = "cf0de007-0000-4000-8000-000000000004";
const FROST_BOLT: &str = "cf0de007-0000-4000-8000-000000000018";
const EMBER_CRAG: &str = "cf0de007-0000-4000-8000-000000000087";

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
    registry: Registry,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Match Test", "").unwrap();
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

fn cards(list: &[(&str, usize)]) -> Vec<String> {
    list.iter()
        .flat_map(|(c, n)| vec![c.to_string(); *n])
        .collect()
}

fn setup(a: Vec<String>, b: Vec<String>, developer: bool) -> BenchSetup {
    BenchSetup {
        scenario: None,
        keep_decks: false,
        format: None,
        secondary: vec![],
        decks: vec![a, b],
        seed: Some(7),
        first_player: Some(0),
        developer,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        opponents: vec![],
        background: Default::default(),
    }
}

fn start(f: &Fixture, a: Vec<String>, b: Vec<String>, developer: bool) -> Bench {
    Bench::start(&f.project, &f.registry, setup(a, b, developer)).unwrap()
}

fn ok(b: &mut Bench, player: usize, c: Command) {
    let v = b.apply(player, c, Viewer::Developer).unwrap();
    assert!(v.error.is_none(), "{:?}", v.error);
}

/// Developer: put a copy of `card` from a player's deck or hand in a zone.
fn put(b: &mut Bench, player: usize, card: &str, zone: &str) -> InstanceId {
    let s = b.game().state();
    let id = s
        .instances
        .values()
        .find(|i| {
            i.card_id == card
                && i.owner == player
                && matches!(s.zones[i.zone].zone_id.as_str(), "deck" | "hand")
        })
        .expect("card in deck or hand")
        .id;
    ok(
        b,
        player,
        Command::MoveCard {
            instance: id,
            zone: zone.into(),
            owner: None,
            position: Position::Top,
        },
    );
    id
}

fn pools(b: &mut Bench, player: usize) {
    let ids: Vec<String> = b.game().state().players[player]
        .pools
        .keys()
        .cloned()
        .collect();
    for element in ids {
        ok(
            b,
            player,
            Command::AdjustPool {
                player,
                element,
                amount: 20,
            },
        );
    }
}

fn to_main(b: &mut Bench) {
    while b.game().view(Viewer::Developer).unwrap().phase.id != "main" {
        let p = b.game().state().active_player;
        ok(b, p, Command::NextPhase);
    }
}

fn seen(b: &Bench, viewer: Viewer, id: InstanceId) -> view::CardView {
    b.view(viewer, None)
        .unwrap()
        .view
        .zones
        .into_iter()
        .flat_map(|z| z.cards.unwrap_or_default())
        .find(|c| c.instance == id)
        .expect("card in view")
}

/// Rally from another card and damage each explain their part of a number.
#[test]
fn changed_numbers_are_explained() {
    let f = fixture();
    let mut b = start(
        &f,
        cards(&[(EMBER_SCOUT, 20), (TIDE_WARDEN, 20)]),
        cards(&[(MOSS_GOLEM, 20), (FROST_BOLT, 20)]),
        true,
    );
    to_main(&mut b);
    let scout = put(&mut b, 0, EMBER_SCOUT, "field");
    assert!(seen(&b, Viewer::Developer, scout).explain.is_empty());

    pools(&mut b, 0);
    let warden = put(&mut b, 0, TIDE_WARDEN, "hand");
    ok(&mut b, 0, Command::play(warden, None));
    let e = seen(&b, Viewer::Player(1), scout).explain;
    assert_eq!(e.len(), 1, "{e:?}");
    assert_eq!(
        (e[0].field.as_str(), e[0].label.as_str()),
        ("attack", "Attack")
    );
    assert_eq!(
        (e[0].printed.clone(), e[0].now.clone()),
        (1.into(), 2.into())
    );
    let p = &e[0].parts[0];
    assert_eq!((p.kind, p.amount), (PartKind::Add, Some(1)));
    assert_eq!(p.from, ["Tide Warden"]);
    assert_eq!(p.lasts, Some(Lasts::Turn));

    // Damage names the card that dealt it.
    let golem = put(&mut b, 1, MOSS_GOLEM, "field");
    let mut bolt_match = b;
    let bolt = put(&mut bolt_match, 1, FROST_BOLT, "hand");
    ok(&mut bolt_match, 0, Command::EndTurn);
    to_main(&mut bolt_match);
    pools(&mut bolt_match, 1);
    ok(&mut bolt_match, 1, Command::play(bolt, None));
    let b = &mut bolt_match;
    while let Some(c) = b.game().state().choice.clone() {
        let at = c
            .options
            .iter()
            .position(|o| *o == TargetValue::Card { instance: warden })
            .unwrap_or(0);
        ok(b, c.player, Command::Choose { options: vec![at] });
    }
    let hurt = seen(b, Viewer::Developer, warden);
    let health = hurt.explain.iter().find(|x| x.field == "health");
    let part = &health.expect("the Warden was hit").parts[0];
    assert_eq!(part.kind, PartKind::Damage);
    assert!(part.amount.unwrap() < 0);
    assert_eq!(part.from, ["Frost Bolt"]);
    assert!(seen(b, Viewer::Developer, golem).explain.is_empty());
}

/// A changed cost is explained only to whoever may see the card.
#[test]
fn hidden_cards_carry_no_explanation() {
    let f = fixture();
    let b = start(
        &f,
        cards(&[(EMBER_SCOUT, 40)]),
        cards(&[(MOSS_GOLEM, 40)]),
        false,
    );
    let v = serde_json::to_value(b.view(Viewer::Player(1), None).unwrap()).unwrap();
    assert!(!v.to_string().contains("Ember Scout"));
    assert!(v.get("hints").is_none(), "hints are for the developer view");
}

#[test]
fn the_developer_view_hints_what_the_player_to_act_can_do() {
    let f = fixture();
    let mut b = start(
        &f,
        cards(&[(EMBER_SCOUT, 40)]),
        cards(&[(MOSS_GOLEM, 40)]),
        true,
    );
    to_main(&mut b);
    let hints = b.view(Viewer::Developer, None).unwrap().hints.unwrap();
    let own = b.view(Viewer::Player(0), None).unwrap();
    assert_eq!(
        serde_json::to_value(&hints).unwrap(),
        serde_json::to_value(own.view.actions.unwrap()).unwrap()
    );
    assert!(own.hints.is_none());
    // Looking back shows a moment nobody can act in.
    assert!(b.view_at(1, Viewer::Developer).unwrap().hints.is_none());
}

#[test]
fn notes_are_pinned_kept_with_a_replay_and_follow_undo() {
    let f = fixture();
    let mut b = start(
        &f,
        cards(&[(EMBER_SCOUT, 40)]),
        cards(&[(MOSS_GOLEM, 40)]),
        true,
    );
    let replays = || Bench::list_replays(&f.project);
    ok(&mut b, 0, Command::EndTurn);
    assert!(b.add_note(&f.project, None, "   ", "x").is_err());
    assert!(replays().is_empty(), "a refused note writes nothing");

    b.add_note(&f.project, None, " too slow ", "Fire vs Earth")
        .unwrap();
    ok(&mut b, 1, Command::EndTurn);
    b.add_note(&f.project, Some(0), "opening hand", "").unwrap();
    let notes: Vec<(usize, u32, &str)> = b
        .notes()
        .iter()
        .map(|n| (n.step, n.turn, n.text.as_str()))
        .collect();
    assert_eq!(notes, [(0, 1, "opening hand"), (1, 2, "too slow")]);

    // One replay holds them all, with every move so far.
    let list = replays();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].name.as_str(), list[0].notes, list[0].commands),
        ("Fire vs Earth", 2, 2)
    );

    // Reopened, the notes are there and can be edited.
    let (mut again, stopped) = Bench::open_replay(&f.project, &f.registry, &list[0].file).unwrap();
    assert!(stopped.is_none());
    assert_eq!(again.notes(), b.notes());
    let id = again.notes()[1].id;
    again
        .edit_note(&f.project, id, Some("much too slow"))
        .unwrap();
    assert!(again.edit_note(&f.project, 99, None).is_err());
    assert_eq!(replays().len(), 1);
    assert_eq!(replays()[0].commands, 2);

    // Undo keeps the notes; a note on what was taken back moves to the end.
    again.undo(2).unwrap();
    assert!(again.notes().iter().all(|n| n.step == 0));
    // Editing then never shortens the watched replay.
    again.edit_note(&f.project, id, None).unwrap();
    assert_eq!((replays()[0].commands, replays()[0].notes), (2, 1));
    // Playing on differently starts a new replay and leaves the old alone.
    ok(&mut again, 0, Command::NextPhase);
    again
        .add_note(&f.project, None, "new line", "Other line")
        .unwrap();
    let list = replays();
    assert_eq!(list.len(), 2);
    assert!(list
        .iter()
        .any(|r| r.name == "Fire vs Earth" && r.commands == 2 && r.notes == 1));
    assert!(list.iter().any(|r| r.name == "Other line" && r.notes == 2));
}

#[test]
fn a_replay_made_only_for_notes_goes_with_the_last_note() {
    let f = fixture();
    let mut b = start(
        &f,
        cards(&[(EMBER_SCOUT, 40)]),
        cards(&[(MOSS_GOLEM, 40)]),
        true,
    );
    b.add_note(&f.project, None, "hello", "").unwrap();
    let id = b.notes()[0].id;
    b.edit_note(&f.project, id, None).unwrap();
    assert!(Bench::list_replays(&f.project).is_empty());
    // Saving a replay takes over the notes' file, which then stays.
    b.add_note(&f.project, None, "hello", "").unwrap();
    b.save_replay(&f.project, "Kept").unwrap();
    let id = b.notes()[0].id;
    b.edit_note(&f.project, id, None).unwrap();
    let list = Bench::list_replays(&f.project);
    assert_eq!(
        (list.len(), list[0].name.as_str(), list[0].notes),
        (1, "Kept", 0)
    );
    // A restarted match starts without notes.
    b.add_note(&f.project, None, "again", "").unwrap();
    b.restart(&f.project, &f.registry).unwrap();
    assert!(b.notes().is_empty());
}

/// A match with hidden hands can be opened again with both sides shown.
#[test]
fn a_hotseat_replay_opens_for_the_developer() {
    let f = fixture();
    let mut b = start(
        &f,
        cards(&[(EMBER_SCOUT, 40)]),
        cards(&[(MOSS_GOLEM, 40)]),
        false,
    );
    let v = b.apply(0, Command::EndTurn, Viewer::Player(0)).unwrap();
    assert!(v.error.is_none());
    b.add_note(&f.project, None, "note", "Hotseat").unwrap();
    let file = Bench::list_replays(&f.project)[0].file.clone();
    let (again, stopped) = Bench::open_replay(&f.project, &f.registry, &file).unwrap();
    assert!(stopped.is_none(), "{stopped:?}");
    assert!(again.view(Viewer::Developer, None).is_ok());
}

#[test]
fn the_coach_suggests_a_move_the_player_can_make() {
    let f = fixture();
    let mut b = start(
        &f,
        cards(&[(EMBER_SCOUT, 20), (EMBER_CRAG, 20)]),
        cards(&[(MOSS_GOLEM, 40)]),
        false,
    );
    assert!(b.coach_job(1).is_none(), "it is not Player 2's move");
    // Follow the coach for a while: each tip is legal and explained.
    for _ in 0..12 {
        let p = b.view(Viewer::Player(0), None).unwrap().to_act;
        let job = b.coach_job(p).expect("a move to suggest");
        let before = b.game().state_hash();
        let tip = b.coach_tip(job.run()).unwrap();
        assert_eq!(b.game().state_hash(), before, "asking changes nothing");
        assert!(!tip.text.is_empty());
        assert!(!tip.reason.contains("its "), "{}", tip.reason);
        if tip.text.starts_with("Play ") {
            assert!(
                tip.text.contains("Ember") || tip.text.contains("Moss"),
                "{}",
                tip.text
            );
            assert!(!tip.cards.is_empty());
        }
        let v = b.apply(p, tip.command, Viewer::Player(p)).unwrap();
        assert!(v.error.is_none(), "{:?}", v.error);
    }
    // The same position gives the same tip, and an old tip is refused.
    let p = b.view(Viewer::Player(0), None).unwrap().to_act;
    let a = b.coach_job(p).unwrap().run();
    let same = b.coach_tip(b.coach_job(p).unwrap().run()).unwrap();
    let old = b.coach_job(p).unwrap().run();
    assert_eq!(b.coach_tip(a).unwrap(), same);
    let _ = b.apply(p, Command::Concede, Viewer::Player(p)).unwrap();
    assert!(b.coach_tip(old).is_err());
    assert!(b.coach_job(0).is_none(), "the match is over");
}

/// The coach works for a person, not for a seat the computer plays.
#[test]
fn the_coach_leaves_computer_seats_alone() {
    let f = fixture();
    let mut s = setup(
        cards(&[(EMBER_SCOUT, 40)]),
        cards(&[(MOSS_GOLEM, 40)]),
        true,
    );
    s.seats = vec![
        Seat {
            name: "Bot".into(),
            ai: Some(AiLevel::Normal),
            ..Default::default()
        },
        Seat::default(),
    ];
    let b = Bench::start(&f.project, &f.registry, s).unwrap();
    assert!(b.coach_job(0).is_none());
    assert!(b.view(Viewer::Developer, None).unwrap().hints.is_none());
}
