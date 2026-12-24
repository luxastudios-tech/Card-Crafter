//! Scenarios: boards set up by hand or saved from a match, and matches that
//! start from them. Runs on the demo game.

use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::demo;
use cardforge_core::setup::model::{SetupItem, SetupKind};
use cardforge_core::setup::scenario::{ScenarioCard, ScenarioData, ScenarioPlayer};
use cardforge_core::setup::{self, ItemInput};
use serde_json::json;

const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";
const TIDE_WARDEN: &str = "cf0de007-0000-4000-8000-000000000003";
const MOSS_GOLEM: &str = "cf0de007-0000-4000-8000-000000000004";
const FROST_BOLT: &str = "cf0de007-0000-4000-8000-000000000018";

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
    registry: Registry,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Scenario Test", "").unwrap();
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
    fn resource(&self, name: &str) -> String {
        setup::snapshot(self.project.db())
            .unwrap()
            .resources
            .into_iter()
            .find(|r| r.name == name)
            .unwrap()
            .id
    }

    fn save(&self, name: &str, d: &ScenarioData) -> Result<SetupItem, String> {
        setup::save_item(
            &self.project,
            SetupKind::Scenario,
            ItemInput {
                id: None,
                name: name.into(),
                data: serde_json::to_value(d).unwrap(),
            },
        )
        .map_err(|e| e.to_string())
    }

    fn start(&self, id: &str, decks: Vec<Vec<String>>) -> Result<Bench, String> {
        Bench::start(&self.project, &self.registry, bench(Some(id), decks))
            .map_err(|e| e.to_string())
    }
}

fn bench(scenario: Option<&str>, decks: Vec<Vec<String>>) -> BenchSetup {
    BenchSetup {
        format: None,
        scenario: scenario.map(Into::into),
        keep_decks: false,
        secondary: vec![],
        decks,
        seed: Some(7),
        first_player: Some(0),
        developer: true,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        opponents: vec![],
        background: Default::default(),
    }
}

fn ok(b: &mut Bench, player: usize, c: Command) {
    let v = b.apply(player, c, Viewer::Developer).unwrap();
    assert!(v.error.is_none(), "{:?}", v.error);
}

fn zone<'a>(b: &'a Bench, zone: &str, player: usize) -> Vec<&'a CardInstance> {
    let s = b.game().state();
    s.zones
        .iter()
        .find(|z| z.zone_id == zone && z.owner == Some(player))
        .unwrap()
        .cards
        .iter()
        .map(|id| &s.instances[id])
        .collect()
}

/// The parts of the board a scenario promises to bring back.
fn board(b: &Bench) -> serde_json::Value {
    let s = b.game().state();
    let place = |id: &InstanceId| {
        s.zones
            .iter()
            .enumerate()
            .find_map(|(z, x)| x.cards.iter().position(|c| c == id).map(|n| (z, n)))
    };
    json!({
        "turn": s.turn,
        "active": s.active_player,
        "first": s.first_player,
        "phase": s.phase,
        "players": s.players.iter().map(|p| json!([p.resources, p.pools, p.plays_this_turn, p.uses])).collect::<Vec<_>>(),
        "zones": s.zones.iter().map(|z| z.cards.iter().map(|id| {
            let i = &s.instances[id];
            json!([
                i.card_id, i.owner, i.controller, i.overrides, i.counters, i.tapped, i.face_down,
                i.token, i.x, i.used_this_turn, i.attached_to.as_ref().and_then(place),
                i.modifiers.iter().map(|m| json!([m.kind, matches!(m.origin, ModOrigin::Ongoing { .. })])).collect::<Vec<_>>(),
            ])
        }).collect::<Vec<_>>()).collect::<Vec<_>>(),
    })
}

fn sample(f: &Fixture) -> ScenarioData {
    let mut golem = ScenarioCard::new(MOSS_GOLEM, 1, "field");
    golem.tapped = true;
    golem.counters.insert("charge".into(), 2);
    golem.values.insert("health".into(), json!(1));
    let mut scouts = ScenarioCard::new(EMBER_SCOUT, 0, "hand");
    scouts.copies = 3;
    ScenarioData {
        turn: 5,
        phase: Some("main".into()),
        players: vec![
            ScenarioPlayer {
                resources: [(f.resource("Health"), 3)].into(),
                draw: 2,
                ..Default::default()
            },
            ScenarioPlayer::default(),
        ],
        cards: vec![
            scouts,
            ScenarioCard::new(TIDE_WARDEN, 0, "field"),
            golem,
            ScenarioCard::new(FROST_BOLT, 1, "deck"),
        ],
        ..Default::default()
    }
}

#[test]
fn a_match_starts_on_the_board_set_up_by_hand() {
    let f = fixture();
    let health = f.resource("Health");
    let id = f.save("Low health", &sample(&f)).unwrap().id;
    let b = f
        .start(
            &id,
            vec![vec![TIDE_WARDEN.into(); 10], vec![EMBER_SCOUT.into(); 10]],
        )
        .unwrap();
    let s = b.game().state();
    assert_eq!((s.turn, s.active_player, s.first_player), (5, 0, 0));
    assert_eq!(b.game().def().phase_ids()[s.phase], "main");
    assert_eq!(s.players[0].resources[&health], 3);
    // The placed hand, and two cards drawn from the deck that was picked.
    assert_eq!(zone(&b, "hand", 0).len(), 5);
    assert_eq!(zone(&b, "deck", 0).len(), 8);
    // Cards placed in the deck are the whole deck.
    let deck: Vec<_> = zone(&b, "deck", 1);
    assert_eq!(deck.len(), 1);
    assert_eq!(deck[0].card_id, FROST_BOLT);
    let golem = zone(&b, "field", 1)[0];
    assert!(golem.tapped);
    assert_eq!(golem.counters["charge"], 2);
    let v = values::number_value(b.game().def(), golem, "health");
    assert_eq!(v, Some(1));
    // Nothing was drawn or set off, and nobody has to answer anything.
    assert!(s.stack.is_empty() && s.choice.is_none());
    assert!(zone(&b, "hand", 1).is_empty());
}

#[test]
fn the_match_goes_on_from_the_board_and_replays_the_same() {
    let f = fixture();
    let saved = f.save("Low health", &sample(&f)).unwrap();
    let mut b = f
        .start(&saved.id, vec![vec![TIDE_WARDEN.into(); 10], vec![]])
        .unwrap();
    ok(&mut b, 0, Command::EndTurn);
    assert_eq!(b.game().state().turn, 6);
    assert_eq!(b.game().state().active_player, 1);
    // The next player's turn draws as usual.
    assert_eq!(zone(&b, "hand", 1).len(), 1);
    // The record holds its own copy, so it replays after the scenario is gone.
    setup::delete_item(&f.project, SetupKind::Scenario, &saved.id, true).unwrap();
    let text = serde_json::to_string(b.game().record()).unwrap();
    let record: MatchRecord = serde_json::from_str(&text).unwrap();
    let again = Game::replay(b.game().shared_def(), &record).unwrap();
    assert_eq!(again.state(), b.game().state());
    b.undo(1).unwrap();
    assert_eq!(b.game().state().turn, 5);
    b.restart(&f.project, &f.registry).unwrap();
    assert_eq!(zone(&b, "hand", 0).len(), 5);
}

#[test]
fn without_a_phase_the_turn_begins_as_usual() {
    let f = fixture();
    let mut d = sample(&f);
    d.phase = None;
    d.active_player = 1;
    d.turn = 4;
    let id = f.save("Turn start", &d).unwrap().id;
    let b = f
        .start(&id, vec![vec![TIDE_WARDEN.into(); 10], vec![]])
        .unwrap();
    let s = b.game().state();
    assert_eq!((s.turn, s.active_player), (4, 1));
    assert_eq!(s.phase, 0);
    // The turn's start happened: the golem was readied and a card drawn.
    assert!(!zone(&b, "field", 1)[0].tapped);
    let start = b.game().def().rules.turn.draw_phase.clone();
    if start.is_empty() || b.game().def().phase_ids()[0] == start {
        assert_eq!(zone(&b, "hand", 1).len(), 1);
    }
}

#[test]
fn a_saved_board_starts_exactly_where_it_was() {
    let f = fixture();
    let decks: Vec<Vec<String>> = demo::decks().iter().take(2).map(|d| d.card_ids()).collect();
    // Let the computer play both sides so the board has real history.
    for seed in [3, 11, 29] {
        let mut s = bench(None, decks.clone());
        s.seed = Some(seed);
        s.seats = vec![
            Seat {
                ai: Some(ai::AiLevel::Easy),
                ..Default::default()
            };
            2
        ];
        let mut b = Bench::start(&f.project, &f.registry, s).unwrap();
        let mut checked = 0;
        for step in 0..60 {
            if b.game().state().status != Status::Playing {
                break;
            }
            b.ai_step(Viewer::Developer).unwrap();
            if step % 9 != 0 {
                continue;
            }
            let Ok(d) = b.as_scenario(None) else { continue };
            let id = f.save(&format!("Board {seed} {step}"), &d).unwrap().id;
            let again = f.start(&id, vec![vec![], vec![]]).unwrap();
            assert_eq!(board(&again), board(&b), "seed {seed}, step {step}");
            // And saving that board again gives the same scenario.
            let mut twice = again.as_scenario(None).unwrap();
            assert_eq!(twice.cards.len(), d.cards.len());
            twice.cards.clear();
            let mut once = d.clone();
            once.cards.clear();
            for p in once.players.iter_mut().chain(twice.players.iter_mut()) {
                p.cost_changes.clear();
                p.replacements.clear();
            }
            assert_eq!(twice, once);
            checked += 1;
        }
        assert!(checked > 0, "seed {seed}");
    }
}

#[test]
fn attached_cards_stay_attached() {
    let f = fixture();
    let mut d = sample(&f);
    d.cards[2].key = Some(1);
    let mut under = ScenarioCard::new(EMBER_SCOUT, 0, "hand");
    under.key = Some(2);
    under.attached_to = Some(1);
    d.cards.push(under);
    let mut deeper = ScenarioCard::new(TIDE_WARDEN, 0, "hand");
    deeper.attached_to = Some(2);
    d.cards.push(deeper);
    let id = f.save("Attached", &d).unwrap().id;
    let b = f.start(&id, vec![vec![], vec![]]).unwrap();
    let field = zone(&b, "field", 1);
    assert_eq!(field.len(), 3);
    assert_eq!(field[1].attached_to, Some(field[0].id));
    assert_eq!(field[2].attached_to, Some(field[1].id));
    assert_eq!(field[1].owner, 0);
}

#[test]
fn a_board_that_does_not_fit_the_game_says_why() {
    let f = fixture();
    // Refused when saved: broken in itself, or naming a zone or phase that
    // is not there.
    let mut circle = sample(&f);
    circle.cards[1].key = Some(1);
    circle.cards[1].attached_to = Some(2);
    circle.cards[2].key = Some(2);
    circle.cards[2].attached_to = Some(1);
    assert!(f.save("x", &circle).unwrap_err().contains("circle"));
    let mut zone = sample(&f);
    zone.cards[0].zone = "nowhere".into();
    assert!(f.save("x", &zone).unwrap_err().contains("nowhere"));
    let mut phase = sample(&f);
    phase.phase = Some("nap".into());
    assert!(f.save("x", &phase).unwrap_err().contains("nap"));

    // Refused when started.
    let mut third = sample(&f);
    third.cards[0].player = 2;
    let id = f.save("Third player", &third).unwrap().id;
    let e = f.start(&id, vec![]).err().unwrap();
    assert!(e.contains("player 3"), "{e}");
    let id = f.save("Gone", &sample(&f)).unwrap().id;
    setup::cards::trash(&f.project, &[FROST_BOLT.to_string()]).unwrap();
    let e = f.start(&id, vec![]).err().unwrap();
    assert!(e.contains("1 card in the scenario no longer exists"), "{e}");
    let problems = setup::check_project(f.project.db()).unwrap();
    assert!(
        problems.iter().any(|p| p.source == "Scenario \"Gone\""),
        "{problems:?}"
    );
    // A zone a scenario uses is not deleted by accident.
    let users = setup::usages(f.project.db(), SetupKind::Resource, &f.resource("Health")).unwrap();
    assert!(users.iter().any(|u| u.source_kind == "scenario"));
}

#[test]
fn hidden_hands_are_not_saved_from_a_running_match() {
    let f = fixture();
    let decks: Vec<Vec<String>> = demo::decks().iter().take(2).map(|d| d.card_ids()).collect();
    let mut s = bench(None, decks);
    s.developer = false;
    let mut b = Bench::start(&f.project, &f.registry, s).unwrap();
    assert!(b.as_scenario(None).is_err());
    b.apply(0, Command::Concede, Viewer::Player(0)).unwrap();
    assert!(b.as_scenario(None).is_ok());
}

#[test]
fn an_older_project_and_record_are_unchanged() {
    let f = fixture();
    let decks: Vec<Vec<String>> = demo::decks().iter().take(2).map(|d| d.card_ids()).collect();
    let b = Bench::start(&f.project, &f.registry, bench(None, decks)).unwrap();
    let v = serde_json::to_value(b.game().record()).unwrap();
    assert!(v["setup"].get("board").is_none());
}
