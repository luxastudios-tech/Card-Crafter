//! The ready-drawn front end and its pop-ups: what is stored and refused,
//! what new games come with, and that all of it works once installed.

use cardforge_core::assets;
use cardforge_core::extensions::{self, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, key::PublisherKey};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::{CardPack, GameRules, SetupKind};
use cardforge_core::setup::ready;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use cardforge_core::CoreError;
use serde_json::{json, Value};
use std::path::Path;

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry() -> Registry {
    extensions::discover(&[], &sandbox())
}

fn message(e: CoreError) -> String {
    match e {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

fn new_project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Realms Test", "").unwrap();
    (d, p)
}

fn rules(p: &Project) -> GameRules {
    setup::get_rules(p.db()).unwrap()
}

/// Save a front end into the project's rules.
fn save(p: &Project, front: Value) -> Result<(), String> {
    let mut r = rules(p);
    r.front_end = serde_json::from_value(front).unwrap();
    setup::save_rules(p, &r).map(|_| ()).map_err(message)
}

fn popups(list: Vec<Value>) -> Value {
    json!({ "enabled": true, "hub": { "enabled": true }, "popups": { "list": list } })
}

fn popup(id: usize, more: Value) -> Value {
    let mut p = json!({ "id": format!("popup{id}"), "kind": "custom", "title": "News", "shows": "nothing" });
    for (k, v) in more.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

/// The demo game, published and installed.
fn installed(dir: &Path) -> (Library, String, Project) {
    let mut p = Project::create(dir, "Shattered Realms", "").unwrap();
    ready::demo_game(&p).unwrap();
    let mut req = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    let key = PublisherKey::generate("Tester").unwrap();
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let done = publish::publish(&mut p, &registry(), &sandbox(), &key, &req, None).unwrap();
    let lib = Library::new(&dir.join("player"));
    let game = lib.install(&done.path, &sandbox()).unwrap().id;
    let gp = lib.open(&game).unwrap();
    (lib, game, gp)
}

#[test]
fn it_needs_no_screens_and_stores_only_what_is_set() {
    let (_d, p) = new_project();
    save(&p, json!({ "enabled": true, "hub": { "enabled": true } })).unwrap();
    let kept = serde_json::to_value(rules(&p).front_end).unwrap();
    assert_eq!(kept, json!({ "enabled": true, "hub": { "enabled": true } }));
    // The game opens on Home, so that one stays.
    let hidden = json!({ "enabled": true, "hub": { "enabled": true, "hidden": ["home"] } });
    assert!(save(&p, hidden).unwrap_err().contains("Home"));
}

#[test]
fn popups_are_checked_when_saving() {
    let (_d, p) = new_project();
    save(&p, popups((0..5).map(|i| popup(i, json!({}))).collect())).unwrap();
    let six = popups((0..6).map(|i| popup(i, json!({}))).collect());
    assert!(save(&p, six).unwrap_err().contains("at most 5"));
    let twice = popups(vec![popup(1, json!({})), popup(1, json!({}))]);
    assert!(save(&p, twice).unwrap_err().contains("its own id"));
    for (more, want) in [
        (json!({ "title": " " }), "heading"),
        (json!({ "title": "x".repeat(41) }), "at most 40"),
        (
            json!({ "cards": ["", "", "", "", "", ""] }),
            "at most 5 cards",
        ),
        (json!({ "link": "http://example.com" }), "https://"),
        (json!({ "link": "https://localhost/a" }), "News"),
        (
            json!({ "link": "https://example.com/a b" }),
            "plain address",
        ),
        (json!({ "link": "https://me@example.com" }), "News"),
    ] {
        let e = save(&p, popups(vec![popup(1, more.clone())])).unwrap_err();
        assert!(e.contains(want), "{more}: expected \"{want}\" in \"{e}\"");
    }
    // What was saved before is still there.
    assert_eq!(rules(&p).front_end.popups.list.len(), 5);
}

#[test]
fn only_the_pages_a_game_names_can_be_opened() {
    let (_d, p) = new_project();
    let link = "https://www.youtube.com/watch?v=abc";
    let list = vec![
        popup(1, json!({ "link": link })),
        popup(2, json!({ "link": link, "off": true })),
        popup(3, json!({})),
    ];
    save(&p, popups(list)).unwrap();
    let kept = rules(&p).front_end.popups;
    assert_eq!(kept.link_of("popup1").unwrap(), link);
    for id in ["popup2", "popup3", link] {
        assert!(kept.link_of(id).is_err(), "{id}");
    }
}

#[test]
fn a_new_game_gets_it_with_popups_from_its_own_cards() {
    let (_d, p) = new_project();
    let kind = ItemInput {
        id: None,
        name: "Critter".into(),
        data: json!({ "fields": [] }),
    };
    let kind = setup::save_item(&p, SetupKind::CardType, kind).unwrap().id;
    for n in 0..20 {
        let c = CardInput::values_only(
            None,
            kind.clone(),
            format!("Critter {n}"),
            Default::default(),
        );
        cards::save(&p, c).unwrap();
    }
    ready::add(&p, &ready::status(&p).unwrap().missing).unwrap();
    let r = rules(&p);
    assert!(r.front_end.enabled && r.front_end.hub.enabled);
    let state = State::load(&p.db().conn()).unwrap();
    let shown: Vec<_> = (r.front_end.popups.list.iter())
        .flat_map(|x| &x.cards)
        .filter(|c| !c.is_empty())
        .collect();
    assert!(!shown.is_empty());
    assert!(shown
        .iter()
        .all(|id| state.cards.iter().any(|c| &c.id == *id)));
}

#[test]
fn the_demo_popups_travel_with_the_game() {
    let d = tempfile::tempdir().unwrap();
    let (_lib, _game, gp) = installed(d.path());
    let r = rules(&gp);
    let list = &r.front_end.popups.list;
    assert_eq!(list.len(), 3);
    let set = &list[0];
    assert_eq!(set.cards.len(), 5);
    let state = State::load(&gp.db().conn()).unwrap();
    // Cards get new ids in an installed game; the places follow them.
    assert!((set.cards.iter()).all(|id| state.cards.iter().any(|c| &c.id == id)));
    assert!(r.packs.packs.iter().any(|k| k.id == set.pack));
    let mut pictures = list.iter().filter_map(|x| x.picture_asset_id.as_deref());
    assert!(pictures.all(|a| assets::get(&gp, a).is_ok()));
    // Its currencies have pictures that came along too.
    let icons: Vec<_> = (r.progression.currencies.iter())
        .filter_map(|c| c.currency.icon_asset_id.as_deref())
        .collect();
    assert!(!icons.is_empty());
    assert!(icons.iter().all(|a| assets::get(&gp, a).is_ok()));
}

#[test]
fn opponents_bring_their_decks_to_an_installed_game() {
    let d = tempfile::tempdir().unwrap();
    let (lib, game, gp) = installed(d.path());
    let state = State::load(&gp.db().conn()).unwrap();
    let own: Vec<&str> = (state.ai_opponents.iter())
        .filter_map(|(_, o)| o.own_deck())
        .collect();
    assert!(!own.is_empty());
    let mine = lib.decks(&game, &gp).unwrap();
    let rivals = lib.rival_decks(&game, &gp).unwrap();
    for id in own {
        let there = mine.iter().chain(&rivals).any(|x| x.deck.id == id);
        assert!(there, "the deck {id} is missing from the game");
    }
    // A deck is the player's or an opponent's, never listed as both.
    assert!(!rivals.is_empty());
    assert!((rivals.iter()).all(|r| mine.iter().all(|m| m.deck.id != r.deck.id)));
}

#[test]
fn packs_are_bought_now_and_opened_later() {
    let d = tempfile::tempdir().unwrap();
    let (lib, game, gp) = installed(d.path());
    let r = rules(&gp);
    let sold = |k: &&CardPack| k.price.is_some() && k.price_currency.is_empty() && !k.campaign_only;
    let pack = r.packs.packs.iter().find(sold).unwrap();
    let price = pack.price.unwrap() as u64;
    let before = lib.pack_status(&game, &gp).unwrap();
    let after = lib.buy_packs(&game, &gp, &pack.id, 2).unwrap();
    assert_eq!(
        after.currency.unwrap(),
        before.currency.unwrap() - 2 * price
    );
    assert_eq!(after.granted.get(&pack.id), Some(&2));
    // Too many, too dear, or not for sale: nothing is taken.
    assert!(lib.buy_packs(&game, &gp, &pack.id, 0).is_err());
    assert!(lib.buy_packs(&game, &gp, &pack.id, 101).is_err());
    let found = r.packs.packs.iter().find(|k| k.campaign_only).unwrap();
    assert!(lib.buy_packs(&game, &gp, &found.id, 1).is_err());
    let now = lib.pack_status(&game, &gp).unwrap();
    assert_eq!(now.currency, after.currency);
    assert_eq!(now.granted, after.granted);
}
