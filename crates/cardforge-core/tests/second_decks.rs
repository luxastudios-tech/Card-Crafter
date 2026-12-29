//! Secondary decks (a side deck or spell book) stay with their main deck
//! outside the studio: in a published game, campaigns, runs, the shop and a
//! player's own decks.

use cardforge_core::decks::{self, Deck, DeckInput, DeckKind};
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::extensions::{self, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::PublisherKey};
use cardforge_core::run::RunStep;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::model::SecondaryDeckRule;
use cardforge_core::setup::{self, demo};
use serde_json::json;
use std::path::Path;

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry() -> Registry {
    extensions::discover(&[], &sandbox())
}

fn input(d: &Deck, name: &str) -> DeckInput {
    DeckInput {
        name: name.into(),
        cards: d.cards.clone(),
        leader_id: d.leader_id.clone(),
        ..DeckInput::default()
    }
}

/// A main deck with a side deck of `n` copies of its first card.
fn pair(p: &Project, like: &Deck, name: &str, n: u32) -> (Deck, Deck) {
    let mut side = input(like, &format!("{name} side"));
    side.cards.truncate(1);
    side.cards[0].count = n;
    decks::save_pair(p, input(like, name), side).unwrap()
}

struct Studio {
    p: Project,
    /// Offered to players.
    hero: Deck,
    /// Only the computer's.
    crew: Deck,
    /// For sale.
    sold: Deck,
}

fn studio(dir: &Path) -> Studio {
    let p = Project::create(dir, "Tide", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    let mut r = setup::get_rules(p.db()).unwrap();
    let leader = r.deck.leader.as_mut().unwrap();
    leader.leader_stats = true;
    leader.match_elements = false;
    r.deck.secondary = Some(SecondaryDeckRule {
        label: "Side deck".into(),
        zone: "command".into(),
        required: true,
        min_size: 1,
        max_size: Some(3),
        ..SecondaryDeckRule::default()
    });
    setup::save_rules(&p, &r).unwrap();
    let demo = decks::list(p.db()).unwrap();
    let hero = pair(&p, &demo[0], "Hero", 1).0;
    let crew = pair(&p, &demo[1], "Crew", 2).0;
    let sold = pair(&p, &demo[2], "Sold", 3).0;
    r.packs = serde_json::from_value(json!({
        "enabled": true, "collection": "unlock",
        "shop": {"enabled": true, "decks": [{"deckId": sold.id, "price": 0}]},
    }))
    .unwrap();
    r.campaigns = serde_json::from_value(json!({
        "list": [
            {"id": "tide", "name": "The Tide", "map": {"id": "map", "name": "Map"}, "stops": [
                {"id": "own", "name": "Own", "does": {"type": "battle", "deck": crew.id}},
                {"id": "given", "name": "Given",
                 "does": {"type": "battle", "deck": crew.id, "playerDeck": hero.id}}]},
            {"id": "alone", "name": "Alone", "map": {"id": "map", "name": "Map"},
             "ownDeck": {"starterDeck": hero.id, "rules": {"minCards": 5}}, "stops": [
                {"id": "first", "name": "First", "does": {"type": "battle", "deck": crew.id}}]},
        ],
        "runs": [{"id": "g", "name": "Gauntlet", "fights": 2, "starters": [hero.id],
                  "foes": [{"deck": crew.id}]}],
    }))
    .unwrap();
    setup::save_rules(&p, &r).unwrap();
    Studio {
        p,
        hero,
        crew,
        sold,
    }
}

fn install(s: &mut Studio, lib: &Library) -> (String, Project) {
    let mut req = publish::defaults(&s.p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    req.decks = vec![s.hero.id.clone(), s.sold.id.clone()];
    let key = PublisherKey::generate("Test Studio").unwrap();
    publish::player_terms::save(&s.p, "Be kind to each other.").unwrap();
    let done = publish::publish(&mut s.p, &registry(), &sandbox(), &key, &req, None).unwrap();
    let game = lib.install(&done.path, &sandbox()).unwrap().id;
    let gp = lib.open(&game).unwrap();
    (game, gp)
}

/// Side deck sizes of a match, which has to start with them.
fn sides(p: &Project, setup: BenchSetup) -> Vec<usize> {
    let n = setup.secondary.iter().map(Vec::len).collect();
    Bench::start(p, &registry(), setup).unwrap();
    n
}

#[test]
fn campaigns_and_runs_play_with_side_decks_in_a_published_game() {
    let (tmp, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut s = studio(tmp.path());
    let lib = Library::new(data.path());
    let (game, gp) = install(&mut s, &lib);

    let mine = lib.decks(&game, &gp).unwrap();
    let named = |n: &str| mine.iter().find(|d| d.deck.name == n);
    // The side deck was not picked for publishing, but comes with its deck.
    let hero = named("Hero").unwrap();
    let side = named("Hero side").unwrap();
    assert_eq!(hero.deck.secondary_id.as_ref(), Some(&side.deck.id));
    assert_eq!(side.deck.kind, DeckKind::Secondary);
    // Not those of the computer, or of a deck nobody bought.
    assert!(named("Crew").is_none() && named("Crew side").is_none());
    assert!(named("Sold").is_none() && named("Sold side").is_none());

    let fight = |campaign: &str, stop: &str, deck: Option<&str>| {
        let f = lib.campaign_fight(&game, &gp, campaign, stop, deck, None, "Ada");
        sides(&gp, f.unwrap())
    };
    assert_eq!(fight("tide", "own", Some(&hero.deck.id)), [1, 2]);
    assert_eq!(fight("tide", "given", None), [1, 2]);
    assert_eq!(fight("alone", "first", None), [1, 2]);

    lib.run_step(&game, &gp, "g", &RunStep::Start { starter: 0 })
        .unwrap();
    let f = lib.run_fight(&game, &gp, "Ada").unwrap();
    assert_eq!(sides(&gp, f), [1, 2]);

    // A bought deck brings its side deck.
    let id = &gp_deck(&gp, "Sold").id;
    lib.buy_deck(&game, &gp, id).unwrap();
    let mine = lib.decks(&game, &gp).unwrap();
    assert!(mine.iter().any(|d| d.deck.name == "Sold side"));
}

fn gp_deck(p: &Project, name: &str) -> Deck {
    let all = decks::list(p.db()).unwrap();
    all.into_iter().find(|d| d.name == name).unwrap()
}

#[test]
fn a_player_builds_a_deck_and_its_side_deck_together() {
    let (tmp, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut s = studio(tmp.path());
    let lib = Library::new(data.path());
    let (game, gp) = install(&mut s, &lib);
    let (hero, side) = (gp_deck(&gp, "Hero"), gp_deck(&gp, "Hero side"));
    let crew = gp_deck(&gp, "Crew");
    assert_eq!(crew.cards.len(), s.crew.cards.len());

    let (a, b) = lib
        .save_deck_pair(&game, &gp, input(&hero, "Mine"), input(&side, "My side"))
        .unwrap();
    assert_eq!(a.deck.secondary_id.as_ref(), Some(&b.deck.id));
    assert_eq!(b.deck.leader_id, hero.leader_id);
    // Another leader: the same main deck, and an empty side deck for them.
    let mut main = input(&hero, "Mine");
    main.id = Some(a.deck.id.clone());
    main.leader_id = crew.leader_id.clone();
    let mut empty = input(&side, "My side");
    empty.id = Some(b.deck.id.clone());
    empty.cards = vec![];
    let (a, b) = lib.save_deck_pair(&game, &gp, main, empty).unwrap();
    assert_eq!(a.deck.cards, hero.cards);
    assert_eq!((b.deck.size(), &b.deck.leader_id), (0, &crew.leader_id));
    // Not ready until it is filled again.
    let f = lib.campaign_fight(&game, &gp, "tide", "own", Some(&a.deck.id), None, "Ada");
    let why = f.unwrap_err().to_string();
    assert!(why.contains("My side"), "{why}");

    // Only one's own side decks can be paired.
    let mut bad = input(&hero, "Bad");
    bad.secondary_id = Some(side.id.clone());
    assert!(lib.save_deck(&game, &gp, bad).is_err());
    lib.delete_deck(&game, &b.deck.id).unwrap();
    let mine = lib.decks(&game, &gp).unwrap();
    let a = mine.iter().find(|d| d.deck.id == a.deck.id).unwrap();
    assert_eq!(a.deck.secondary_id, None);
}
