//! Runs: fights, offers, upgrades that work all match long, Health that goes
//! on, prizes; in the studio's test and in Homebrew Player, through
//! publishing and an update.

use cardforge_core::decks;
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::{Command, Viewer, BOONS};
use cardforge_core::extensions::{self, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::PublisherKey};
use cardforge_core::run::{self, RunStep};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::{self, demo, ItemInput};
use serde_json::json;
use std::path::{Path, PathBuf};

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry() -> Registry {
    extensions::discover(&[], &sandbox())
}

struct Studio {
    p: Project,
    health: String,
    relic: String,
}

/// A card with abilities that work without playing it: a Health each turn,
/// and one to use.
fn relic(p: &Project, health: &str) -> String {
    let kind = setup::save_item(
        p,
        SetupKind::CardType,
        ItemInput {
            id: None,
            name: "Relic".into(),
            data: json!({"fields": [{"id": "abilities", "label": "Abilities", "kind": "abilities"}]}),
        },
    )
    .unwrap()
    .id;
    let gain = |n: i64| {
        json!([{"do": "effect", "effect": "cardforge.modify-resource",
                "params": {"resource": health, "amount": n}, "target": "controller"}])
    };
    let values = json!({"abilities": [
        {"id": "glow", "trigger": {"event": "turnStarts", "whose": "self"}, "steps": gain(1)},
        {"id": "rub", "trigger": {"event": "activated", "oncePerTurn": true}, "steps": gain(3)},
    ]});
    let values = values.as_object().cloned().unwrap();
    let card = CardInput::values_only(None, kind, "Old lamp".into(), values);
    cards::save(p, card).unwrap().id
}

/// The demo with a run of three fights, the last one against a boss.
fn studio(dir: &Path) -> Studio {
    let p = Project::create(dir, "Gauntlet", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    let all = decks::list(p.db()).unwrap();
    let state = setup::refs::State::load(&p.db().conn()).unwrap();
    let health = (state.resources.iter())
        .find(|(i, _)| i.name == "Health")
        .unwrap()
        .0
        .id
        .clone();
    let relic = relic(&p, &health);
    let offered: Vec<_> = (state.cards.iter().take(6))
        .map(|c| json!({"cardId": c.id}))
        .collect();
    let mut r = setup::get_rules(p.db()).unwrap();
    r.deck.leader = None;
    r.progression.currencies =
        serde_json::from_value(json!([{"id": "gold", "currency": {"name": "Gold"}}])).unwrap();
    r.campaigns = serde_json::from_value(json!({"runs": [{
        "id": "g", "name": "The Gauntlet", "fights": 3,
        "starters": [all[0].id, all[1].id],
        "foes": [
            {"deck": all[1].id, "easy": true, "to": 2, "name": "Guard"},
            {"deck": all[0].id, "from": 3, "boss": true, "name": "The Warden"},
        ],
        "first": "player",
        "cards": offered, "cardOffers": 3,
        "upgrades": [
            {"id": "heart", "name": "Big heart", "bonus": {"start": {&health: 5}, "startCards": 1}},
            {"id": "relic", "name": "Relic", "cardId": relic},
        ],
        "upgradeOffers": 2, "minCards": 10,
        "carry": {"resource": health, "afterWin": 0, "restEvery": 2, "rest": 50},
        "prizes": [
            {"wins": 1, "rewards": [{"type": "currency", "currency": "gold", "amount": 3}]},
            {"wins": 3, "rewards": [{"type": "currency", "currency": "gold", "amount": 10}]},
        ],
    }]}))
    .unwrap();
    setup::save_rules(&p, &r).unwrap();
    Studio { p, health, relic }
}

fn publish(p: &mut Project, key: &PublisherKey, version: &str) -> PathBuf {
    let mut req = publish::defaults(p).unwrap().request;
    req.version = version.into();
    req.deck_mode = DeckMode::Builder;
    // The run's decks come along whether or not players can pick them.
    req.decks = vec![decks::list(p.db()).unwrap()[0].id.clone()];
    publish::player_terms::save(p, "Be kind to each other.").unwrap();
    publish::publish(p, &registry(), &sandbox(), key, &req, None)
        .unwrap()
        .path
}

#[test]
fn the_studio_tries_a_run() {
    let tmp = tempfile::tempdir().unwrap();
    let s = studio(tmp.path());
    let (p, reg) = (&s.p, registry());
    let step = |c, st: RunStep| run::test_step(p, "g", c, Some(&st), 0);
    let t = step(None, RunStep::Start { starter: 0 }).unwrap();
    let v = t.state.current.unwrap();
    assert_eq!((v.wins, v.foe.as_str(), v.boss), (0, "Guard", false));
    let full = v.kept.unwrap().full;
    let size: u32 = v.deck.iter().map(|e| e.count).sum();

    // Win the first fight with part of the Health gone.
    let (c, setup) = run::test_fight(p, "g", t.run.unwrap()).unwrap();
    let mut b = Bench::start(p, &reg, setup).unwrap();
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    let t = run::test_fought(p, "g", c, b.game()).unwrap();
    let v = t.state.current.unwrap();
    let offer = v.offer.unwrap();
    assert_eq!((v.wins, offer.cards.len()), (1, 3));
    assert_eq!(offer.upgrades.len(), 2);
    assert_eq!(v.kept.unwrap().left, Some(full));

    // An upgrade that gives Health does so at once.
    let up = RunStep::TakeUpgrade {
        upgrade: "heart".into(),
    };
    let mut c = t.run.unwrap();
    assert!(run::test_fight(p, "g", c.clone()).is_err(), "choose first");
    c.left = Some(4);
    let t = step(Some(c), up).unwrap();
    let kept = t.state.current.as_ref().unwrap().kept.clone().unwrap();
    assert_eq!((kept.left, kept.full), (Some(9), full + 5));

    // The next fight starts with what is left, and the extra card.
    let (c, setup) = run::test_fight(p, "g", t.run.unwrap()).unwrap();
    let mut b = Bench::start(p, &reg, setup).unwrap();
    let s1 = b.game().state().clone();
    assert_eq!(s1.players[0].resources[&s.health], 9);
    assert_eq!(s1.players[1].resources[&s.health], full);
    let drawn = |p: usize| {
        let z = &b.game().def().deck_zone;
        let owned = s1.instances.values().filter(|i| i.owner == p).count();
        let left = (s1.zones.iter())
            .find(|x| x.zone_id == *z && x.owner == Some(p))
            .unwrap();
        owned - left.cards.len()
    };
    assert!(drawn(0) > drawn(1), "an extra card");
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();

    // A rest stop after the second fight gives half of the rest back.
    let t = run::test_fought(p, "g", c, b.game()).unwrap();
    let v = t.state.current.unwrap();
    let offer = v.offer.unwrap();
    assert!(offer.rested);
    let half = (full + 5 - 9 + 1) / 2;
    assert_eq!(offer.healed, half);
    assert_eq!(v.kept.unwrap().left, Some(9 + half));
    assert_eq!(offer.upgrades, ["relic"], "each upgrade once");

    // Removing a card, and only what is offered can be taken.
    let c = t.run.unwrap();
    let not = step(
        Some(c.clone()),
        RunStep::TakeUpgrade {
            upgrade: "heart".into(),
        },
    );
    assert!(not.is_err());
    let out = c.deck[0].card_id.clone();
    let t = step(Some(c), RunStep::RemoveCard { card_id: out }).unwrap();
    let v = t.state.current.unwrap();
    assert_eq!(v.deck.iter().map(|e| e.count).sum::<u32>(), size - 1);
    assert_eq!((v.foe.as_str(), v.boss), ("The Warden", true));

    // Losing ends it, with the prize for two wins.
    let (c, setup) = run::test_fight(p, "g", t.run.unwrap()).unwrap();
    let mut b = Bench::start(p, &reg, setup).unwrap();
    b.apply(0, Command::Concede, Viewer::Player(0)).unwrap();
    let t = run::test_fought(p, "g", c, b.game()).unwrap();
    assert!(t.run.is_none() && t.state.current.is_none());
    assert_eq!(t.state.ended.unwrap().wins, 2);
    assert_eq!(t.state.got.len(), 1);

    // Testing from a later fight.
    let t = run::test_step(p, "g", None, Some(&RunStep::Start { starter: 1 }), 2).unwrap();
    assert!(t.state.current.unwrap().boss);
}

#[test]
fn an_upgrades_card_works_without_being_played() {
    let tmp = tempfile::tempdir().unwrap();
    let s = studio(tmp.path());
    let t = run::test_step(&s.p, "g", None, Some(&RunStep::Start { starter: 0 }), 0).unwrap();
    let mut c = t.run.unwrap();
    c.upgrades = vec!["relic".into()];
    let (_, setup) = run::test_fight(&s.p, "g", c).unwrap();
    let mut b = Bench::start(&s.p, &registry(), setup).unwrap();
    let zone = (b
        .view(Viewer::Player(1), None)
        .unwrap()
        .view
        .zones
        .into_iter())
    .find(|z| z.zone == BOONS)
    .unwrap();
    // Both sides see it, and it is not in play.
    let seen = zone.cards.unwrap();
    assert_eq!(seen[0].card_id, s.relic);
    let id = seen[0].instance;
    let health = |b: &Bench| b.game().state().players[0].resources[&s.health];
    let first = health(&b);
    let rub = || Command::Activate {
        instance: id,
        ability: "rub".into(),
        payment: vec![],
        pool_payment: Default::default(),
        x: None,
    };
    let mut act = |p: usize, c: Command| {
        let v = b.apply(p, c, Viewer::Player(p)).unwrap();
        (health(&b), v.error)
    };
    assert_eq!(act(0, rub()), (first + 3, None));
    assert!(act(0, rub()).1.is_some(), "once a turn");
    act(0, Command::EndTurn);
    assert_eq!(act(1, Command::EndTurn), (first + 4, None));
    act(1, Command::Concede);
    // The record replays with the upgrade in it.
    let again =
        cardforge_core::engine::Game::replay(b.game().shared_def(), b.game().record()).unwrap();
    assert_eq!(again.state(), b.game().state());
}

#[test]
fn a_player_goes_on_a_run_through_an_update() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let mut s = studio(tmp.path());
    let file = publish(&mut s.p, &key, "1.0.0");
    let lib = Library::new(data.path());
    let game = lib.install(&file, &sandbox()).unwrap().id;
    let gp = lib.open(&game).unwrap();
    assert_eq!(lib.decks(&game, &gp).unwrap().len(), 1);
    assert_eq!(lib.runs(&game, &gp).unwrap().starters.len(), 2);

    let start = RunStep::Start { starter: 1 };
    assert!(lib.run_step(&game, &gp, "g", &RunStep::Skip).is_err());
    lib.run_step(&game, &gp, "g", &start).unwrap();
    assert!(
        lib.run_step(&game, &gp, "g", &start).is_err(),
        "one at a time"
    );
    // Leaving a fight does not deal new cards.
    let fight = |gp: &Project| lib.run_fight(&game, gp, "Ada").unwrap();
    let seed = fight(&gp).seed;
    assert_eq!(fight(&gp).seed, seed);
    let play = |gp: &Project, loser: usize| {
        let mut b = Bench::start(gp, &registry(), fight(gp)).unwrap();
        b.apply(loser, Command::Concede, Viewer::Player(0)).unwrap();
        lib.match_ended(&game, gp, b.game()).unwrap();
        // Counted once.
        lib.match_ended(&game, gp, b.game()).unwrap();
        lib.runs(&game, gp).unwrap()
    };
    let v = play(&gp, 1).state.current.unwrap();
    let offer = v.offer.unwrap();
    assert_eq!(v.wins, 1);
    let take = RunStep::TakeCard {
        card_id: offer.cards[0].clone(),
    };
    let v = lib.run_step(&game, &gp, "g", &take).unwrap();
    let deck = v.state.current.unwrap().deck;

    // The run goes on after an update, with the same cards.
    let count = |d: &[cardforge_core::setup::campaigns::CardCount]| -> Vec<u32> {
        d.iter().map(|e| e.count).collect()
    };
    let file = publish(&mut s.p, &key, "1.1.0");
    drop(gp);
    lib.install(&file, &sandbox()).unwrap();
    let gp = lib.open(&game).unwrap();
    let v = lib.runs(&game, &gp).unwrap().state.current.unwrap();
    assert_eq!((v.wins, count(&v.deck)), (1, count(&deck)));

    play(&gp, 1);
    lib.run_step(&game, &gp, "g", &RunStep::Skip).unwrap();
    let v = play(&gp, 1);
    assert!(v.state.current.is_none());
    assert_eq!((v.results[0].wins, v.best["g"]), (3, 3));
    let gold = v.money.iter().find(|m| m.id == "gold").unwrap().amount;
    assert_eq!(gold, 13, "both prizes");

    // Giving up before a win pays nothing.
    lib.run_step(&game, &gp, "g", &start).unwrap();
    let v = lib.run_step(&game, &gp, "g", &RunStep::GiveUp).unwrap();
    assert!(v.state.got.is_empty());
    assert_eq!(v.results.len(), 2);
}

#[test]
fn mistakes_are_named() {
    let tmp = tempfile::tempdir().unwrap();
    let s = studio(tmp.path());
    let mut r = setup::get_rules(s.p.db()).unwrap();
    r.campaigns.runs[0].foes.remove(0);
    r.campaigns.runs[0].starters.clear();
    let decks = decks::list(s.p.db()).unwrap();
    let known = decks.iter().map(|d| d.id.as_str()).collect();
    let said = r.campaigns.problems(&known).join("\n");
    assert!(said.contains("choose a deck to start with"), "{said}");
    assert!(
        said.contains("2 of the fights 1 to 2 have no opponent"),
        "{said}"
    );
    r.campaigns.runs[0].prizes[0].wins = 0;
    assert!(setup::save_rules(&s.p, &r).is_err());
}

#[test]
fn a_test_can_skip_fights() {
    let dir = tempfile::tempdir().unwrap();
    let s = studio(dir.path());
    let start = RunStep::Start { starter: 0 };
    let mut t = run::test_step(&s.p, "g", None, Some(&start), 0).unwrap();
    for won in 1.. {
        t = run::test_win(&s.p, "g", t.run.unwrap()).unwrap();
        if let Some(end) = &t.state.ended {
            assert_eq!((end.wins, end.fights), (won, won));
            break;
        }
        assert_eq!(t.state.current.as_ref().unwrap().wins, won);
        assert!(run::test_win(&s.p, "g", t.run.clone().unwrap()).is_err());
        t = run::test_step(&s.p, "g", t.run, Some(&RunStep::Skip), 0).unwrap();
    }
}

#[test]
fn a_fight_on_a_board_keeps_health_and_upgrades() {
    let tmp = tempfile::tempdir().unwrap();
    let Studio { p, health, .. } = studio(tmp.path());
    let input = setup::ItemInput {
        id: None,
        name: "Bridge".into(),
        data: json!({"turn": 3, "activePlayer": 0,
            "players": [{"resources": {&health: 12}}, {"resources": {&health: 7}}]}),
    };
    let board = setup::save_item(&p, setup::model::SetupKind::Scenario, input).unwrap();
    let mut r = setup::get_rules(p.db()).unwrap();
    for f in &mut r.campaigns.runs[0].foes {
        f.scenario = Some(board.id.clone());
    }
    setup::save_rules(&p, &r).unwrap();
    let step = |c, st: RunStep| run::test_step(&p, "g", c, Some(&st), 0).unwrap();
    let health_in = |b: &Bench| -> Vec<i64> {
        let players = &b.game().state().players;
        players.iter().map(|x| x.resources[&health]).collect()
    };
    let c = step(None, RunStep::Start { starter: 0 }).run.unwrap();
    let (c, setup) = run::test_fight(&p, "g", c).unwrap();
    let mut b = Bench::start(&p, &registry(), setup).unwrap();
    assert_eq!(b.game().state().turn, 3);
    assert_eq!(health_in(&b), [12, 7]);
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    let c = run::test_fought(&p, "g", c, b.game()).unwrap().run.unwrap();
    assert_eq!(c.left, Some(12));

    // The relic lies beside the board, and Health goes on from before.
    let up = |u: &str| RunStep::TakeUpgrade { upgrade: u.into() };
    let mut c = step(Some(c), up("relic")).run.unwrap();
    c.left = Some(5);
    let (_, setup) = run::test_fight(&p, "g", c).unwrap();
    let b = Bench::start(&p, &registry(), setup).unwrap();
    let mine = health_in(&b)[0];
    assert!((5..12).contains(&mine), "{mine}");
    assert_eq!(health_in(&b)[1], 7);
    let s = b.game().state();
    let beside = s.zones.iter().filter(|z| z.zone_id == "$boons");
    assert_eq!(beside.map(|z| z.cards.len()).sum::<usize>(), 1);

    // The saved match comes back as it was.
    b.save_record(&p).unwrap();
    let again = Bench::resume(&p, &registry()).unwrap();
    let state = |b: &Bench| serde_json::to_value(b.game().state()).unwrap();
    assert_eq!(state(&again), state(&b));
}
