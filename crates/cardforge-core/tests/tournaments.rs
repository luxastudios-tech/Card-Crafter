//! Tournaments in a published game: entering, playing the matches at the
//! table, prizes, and keeping one across an update.

use cardforge_core::decks;
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::{Command, Viewer};
use cardforge_core::extensions::{self, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::PublisherKey};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::{self, demo};
use serde_json::json;
use std::path::PathBuf;

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry() -> Registry {
    extensions::discover(&[], &sandbox())
}

struct World {
    _dir: tempfile::TempDir,
    author: Project,
    key: PublisherKey,
    data: tempfile::TempDir,
}

fn world(tournaments: serde_json::Value) -> World {
    let dir = tempfile::tempdir().unwrap();
    let author = Project::create(dir.path(), "Five Realms", "").unwrap();
    demo::add(&author).unwrap();
    decks::add_demo(&author).unwrap();
    let mut rules = setup::get_rules(author.db()).unwrap();
    rules.packs = serde_json::from_value(json!({
        "enabled": true,
        "packs": [{ "id": "p", "name": "Booster", "cardsPerPack": 15,
            "cards": all_cards(&author) }],
        "limited": { "sealed": { "enabled": false, "packs": [{ "packId": "p", "count": 6 }] }, "deck": { "minCards": 30, "maxCards": 45 } }
    }))
    .unwrap();
    rules.progression = serde_json::from_value(json!({
        "currencies": [{ "id": "gem", "currency": { "name": "Gems", "starting": 10 } }],
        "tournaments": tournaments
    }))
    .unwrap();
    setup::save_rules(&author, &rules).unwrap();
    World {
        _dir: dir,
        author,
        key: PublisherKey::generate("Test Studio").unwrap(),
        data: tempfile::tempdir().unwrap(),
    }
}

fn all_cards(p: &Project) -> Vec<String> {
    setup::refs::State::load(&p.db().conn())
        .unwrap()
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| c.id.clone())
        .collect()
}

impl World {
    fn publish(&mut self, version: &str) -> PathBuf {
        let mut req = publish::defaults(&self.author).unwrap().request;
        req.version = version.into();
        req.deck_mode = DeckMode::Builder;
        req.decks = (decks::list(self.author.db()).unwrap().into_iter())
            .take(3)
            .map(|d| d.id)
            .collect();
        publish::player_terms::save(&self.author, "Be kind to each other.").unwrap();
        publish::publish(
            &mut self.author,
            &registry(),
            &sandbox(),
            &self.key,
            &req,
            None,
        )
        .unwrap()
        .path
    }
}

/// Play the tournament's next game and concede or have the rival concede.
fn game(lib: &Library, id: &str, p: &Project, deck: Option<&str>, win: bool) {
    let setup = lib
        .tournament_match_setup(id, p, deck, None, "Ada")
        .unwrap();
    assert_eq!(
        setup.seed,
        lib.tournament_match_setup(id, p, deck, None, "Ada")
            .unwrap()
            .seed
    );
    let mut b = Bench::start(p, &registry(), setup).unwrap();
    b.apply(usize::from(win), Command::Concede, Viewer::Player(0))
        .unwrap();
    lib.match_ended(id, p, b.game()).unwrap();
    // Asked again after every command and restart: still one game.
    lib.match_ended(id, p, b.game()).unwrap();
}

#[test]
fn a_bracket_is_paid_played_and_won_across_an_update() {
    let mut w = world(json!([{
        "id": "cup", "name": "Spring Cup", "players": 5, "bestOf": 3, "entry": { "currency": "gem", "amount": 4 },
        "prizes": [{ "place": 1, "rewards": [{ "type": "title", "title": "Champion" }] },
                   { "place": 3, "rewards": [{ "type": "currency", "currency": "gem", "amount": 7 }] }]
    }]));
    let (v1, v2) = (w.publish("1.0.0"), w.publish("1.1.0"));
    let lib = Library::new(w.data.path());
    let id = lib.install(&v1, &sandbox()).unwrap().id;
    let gems = |p: &Project| lib.progress(&id, p).unwrap().money[0].amount;
    {
        let p = lib.open(&id).unwrap();
        assert!(lib.tournament_match_setup(&id, &p, None, None, "").is_err());
        assert!(lib.tournament_start(&id, &p, "nope").is_err());
        let v = lib
            .tournament_start_seeded(&id, &p, "cup", 11)
            .unwrap()
            .current
            .unwrap();
        assert_eq!((v.players.len(), v.round_count, gems(&p)), (5, 3, 6));
        assert!(
            lib.tournament_start(&id, &p, "cup").is_err(),
            "one at a time"
        );
        let deck = lib.decks(&id, &p).unwrap()[0].deck.id.clone();
        assert!(
            lib.tournament_match_setup(&id, &p, None, None, "").is_err(),
            "needs a deck"
        );
        game(&lib, &id, &p, Some(&deck), true);
        let n = lib
            .tournaments(&id, &p)
            .unwrap()
            .current
            .unwrap()
            .next
            .unwrap();
        assert_eq!((n.score, n.game), ([1, 0], 2));
    }
    // An update keeps the tournament where it was.
    lib.install(&v2, &sandbox()).unwrap();
    let p = lib.open(&id).unwrap();
    let deck = lib.decks(&id, &p).unwrap()[1].deck.id.clone();
    game(&lib, &id, &p, Some(&deck), false);
    for _ in 0..5 {
        game(&lib, &id, &p, Some(&deck), true);
    }
    let v = lib.tournaments(&id, &p).unwrap();
    let t = v.current.unwrap();
    assert_eq!(
        (t.place, t.next.is_none(), t.rounds.len()),
        (Some(1), true, 3)
    );
    assert_eq!(
        (v.history[0].name.as_str(), v.history[0].place),
        ("Spring Cup", 1)
    );
    let got = lib.progress(&id, &p).unwrap();
    assert_eq!(got.titles, ["Champion"]);
    let news = lib.take_news(&id).unwrap();
    assert_eq!(news.last().unwrap().name, "Spring Cup: 1st place");

    // Second time: out in the final is second place, which pays gems.
    lib.tournament_start_seeded(&id, &p, "cup", 12).unwrap();
    assert_eq!(gems(&p), 2);
    for win in [true, true, true, true, false, false] {
        game(&lib, &id, &p, Some(&deck), win);
    }
    assert_eq!(gems(&p), 9);
    assert!(lib.tournament_leave(&id, &p).unwrap().current.is_none());
}

#[test]
fn a_sealed_round_robin_brings_its_own_cards() {
    let mut w = world(json!([{
        "id": "league", "name": "League", "format": "roundRobin", "players": 4, "decks": "sealed", "easy": true
    }]));
    // The demo's leader must match every card, which few pools can do.
    let mut rules = setup::get_rules(w.author.db()).unwrap();
    rules.deck.leader = None;
    setup::save_rules(&w.author, &rules).unwrap();
    let v1 = w.publish("1.0.0");
    let lib = Library::new(w.data.path());
    let id = lib.install(&v1, &sandbox()).unwrap().id;
    let p = lib.open(&id).unwrap();
    let v = lib
        .tournament_start_seeded(&id, &p, "league", 5)
        .unwrap()
        .current
        .unwrap();
    let e = v.event.unwrap();
    assert_eq!((e.pool.len(), e.rivals.len()), (90, 3));
    assert!(
        lib.tournament_match_setup(&id, &p, None, None, "").is_err(),
        "no deck yet"
    );
    let v = lib
        .tournament_save_deck(&id, &p, vec![], None, true)
        .unwrap()
        .current
        .unwrap();
    let report = v.event.unwrap().report;
    assert!(report.valid, "{:?}", report.problems);
    assert!(
        lib.limited_event(&id, &p).unwrap().is_none(),
        "the player's own events are left alone"
    );
    for win in [true, false, true] {
        game(&lib, &id, &p, None, win);
    }
    let t = lib.tournaments(&id, &p).unwrap().current.unwrap();
    assert!(t.place.is_some_and(|n| n <= 3), "{:?}", t.standings);
    assert_eq!(t.standings.len(), 4);
}

#[test]
fn a_tournament_the_rules_cannot_run_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "T", "").unwrap();
    let try_it = |t: serde_json::Value| {
        let mut rules = setup::get_rules(p.db()).unwrap();
        rules.progression = serde_json::from_value(json!({ "tournaments": [t] })).unwrap();
        setup::save_rules(&p, &rules)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    assert!(try_it(json!({ "id": "a", "name": "A" })).is_ok());
    for (bad, says) in [
        (json!({ "id": "a", "name": "" }), "name"),
        (json!({ "id": "a", "name": "A", "players": 2 }), "3 to 16"),
        (json!({ "id": "a", "name": "A", "bestOf": 2 }), "best of"),
        (
            json!({ "id": "a", "name": "A", "decks": "draft", "players": 9 }),
            "3 to 8",
        ),
        (
            json!({ "id": "a", "name": "A", "decks": "sealed" }),
            "packs",
        ),
        (
            json!({ "id": "a", "name": "A", "prizes": [{ "place": 9 }] }),
            "place",
        ),
        (
            json!({ "id": "a", "name": "A", "entry": { "currency": "x", "amount": 1 } }),
            "currency",
        ),
        (
            json!({ "id": "a", "name": "A", "opponents": ["gone"] }),
            "opponent",
        ),
    ] {
        let e = try_it(bad.clone()).unwrap_err();
        assert!(e.contains(says), "{bad}: {e}");
    }
}

#[test]
fn a_second_deck_has_to_fit_the_rules_too() {
    let mut w = world(json!([{ "id": "cup", "name": "Cup", "players": 4 }]));
    let mut rules = setup::get_rules(w.author.db()).unwrap();
    rules.zones.push(
        serde_json::from_value(json!({"id": "extra", "name": "Extra", "visibility": "owner"}))
            .unwrap(),
    );
    rules.deck.secondary = Some(
        serde_json::from_value(json!({"label": "Extra", "zone": "extra", "minSize": 2})).unwrap(),
    );
    setup::save_rules(&w.author, &rules).unwrap();
    let file = w.publish("1.0.0");
    let lib = Library::new(w.data.path());
    let id = lib.install(&file, &sandbox()).unwrap().id;
    let p = lib.open(&id).unwrap();
    lib.tournament_start_seeded(&id, &p, "cup", 3).unwrap();
    let main = lib.decks(&id, &p).unwrap()[0].deck.clone();
    let extra = |name: &str, count: u32| {
        let input = serde_json::from_value(json!({
            "name": name, "kind": "secondary",
            "cards": [{"cardId": main.cards[0].card_id, "count": count}],
        }));
        lib.save_deck(&id, &p, input.unwrap()).unwrap().deck.id
    };
    let (small, right) = (extra("Too small", 1), extra("Just right", 2));
    let start =
        |second: &str| lib.tournament_match_setup(&id, &p, Some(&main.id), Some(second), "");
    let e = start(&small).unwrap_err().to_string();
    assert!(e.contains("Too small"), "{e}");
    assert!(start(&main.id).is_err(), "a main deck is no second one");
    assert_eq!(start(&right).unwrap().secondary[0].len(), 2);
}
