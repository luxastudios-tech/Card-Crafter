//! The ready-made game: the demo game has every part and can be published;
//! it survives losing its decks, cards and all demo content and takes new
//! ones; other games are offered what they lack once, and keep what they have.

use cardforge_core::campaign::{Step, StopState};
use cardforge_core::decks::{self, DeckInput};
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::{Command, Viewer};
use cardforge_core::extensions::{self, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::PublisherKey};
use cardforge_core::run::RunStep;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::{GameRules, SetupKind, TableMode};
use cardforge_core::setup::ready::{self, Part};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo, kits, ItemInput};
use serde_json::json;
use std::path::Path;

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry() -> Registry {
    extensions::discover(&[], &sandbox())
}

fn demo_game(dir: &Path) -> Project {
    let p = Project::create(dir, "Shattered Realms", "").unwrap();
    ready::demo_game(&p).unwrap();
    p
}

fn rules(p: &Project) -> GameRules {
    setup::get_rules(p.db()).unwrap()
}

/// A game of the creator's own: one card type, some cards, two decks.
fn own_content(p: &Project) {
    let kind = setup::save_item(
        p,
        SetupKind::CardType,
        ItemInput {
            id: None,
            name: "Critter".into(),
            data: json!({"fields": []}),
        },
    )
    .unwrap()
    .id;
    let ids: Vec<String> = (0..20)
        .map(|n| {
            let c = CardInput::values_only(
                None,
                kind.clone(),
                format!("Critter {n}"),
                Default::default(),
            );
            cards::save(p, c).unwrap().id
        })
        .collect();
    let size = rules(p).deck.min_size.max(10);
    for (name, from) in [("Mine", 0), ("Theirs", 5)] {
        let entries: Vec<_> = (ids.iter().skip(from))
            .take(15)
            .map(|id| json!({"cardId": id, "count": size.div_ceil(15)}))
            .collect();
        decks::save(
            p,
            DeckInput {
                id: None,
                name: name.into(),
                description: String::new(),
                cards: serde_json::from_value(json!(entries)).unwrap(),
                leader_id: None,
                kind: Default::default(),
                secondary_id: None,
                format_id: None,
                prints: Default::default(),
            },
        )
        .unwrap();
    }
}

fn problems(p: &Project) -> Vec<String> {
    publish::player_terms::save(p, "Be kind to each other.").unwrap();
    let mut req = publish::defaults(p).unwrap().request;
    req.deck_mode = DeckMode::Builder;
    req.version = "1.0.0".into();
    let key = PublisherKey::generate("Tester").unwrap();
    publish::check(p, &registry(), Some(&key), &req)
        .unwrap()
        .errors
}

#[test]
fn the_demo_game_has_every_part_and_publishes_as_it_is() {
    let d = tempfile::tempdir().unwrap();
    let mut p = demo_game(d.path());
    let s = ready::status(&p).unwrap();
    assert_eq!(s.missing, []);
    assert_eq!(s.spots, []);
    assert!(!s.offer);

    let r = rules(&p);
    assert_eq!(r.table.mode, TableMode::Realms);
    assert!((r.front_end.table_looks.iter()).all(|l| l.table.mode == TableMode::Realms));
    assert!(r.front_end.enabled && r.packs.enabled && r.packs.shop.enabled);
    assert_eq!(r.packs.packs.iter().filter(|k| k.campaign_only).count(), 1);
    assert_eq!(r.packs.shop.decks.len(), 8);
    assert_eq!(r.campaigns.list[0].stops.len(), 12);
    assert!(!r.campaigns.runs.is_empty() && !r.progression.tournaments.is_empty());
    let labels: Vec<_> = r.campaigns.shops[0]
        .tabs
        .iter()
        .map(|t| t.label.as_str())
        .collect();
    assert_eq!(labels, ["Card packs", "Cards", "Decks", "Looks"]);

    // Tokens are not for collecting, and both starter decks can be played.
    let state = State::load(&p.db().conn()).unwrap();
    let id = |name: &str| {
        state
            .cards
            .iter()
            .find(|c| c.name == name)
            .unwrap()
            .id
            .clone()
    };
    assert!(!r.packs.locked_cards.contains(&id("Skeleton")));
    assert!(!r.packs.locked_cards.contains(&id("Ember Crag")));
    assert!(r.packs.locked_cards.len() > 40);

    assert_eq!(problems(&p), Vec::<String>::new());
    let mut req = publish::defaults(&p).unwrap().request;
    assert_eq!(req.deck_mode, DeckMode::Builder);
    assert_eq!(req.decks.len(), 10);
    req.version = "1.0.0".into();
    let key = PublisherKey::generate("Tester").unwrap();
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let done = publish::publish(&mut p, &registry(), &sandbox(), &key, &req, None).unwrap();
    assert!(done.path.exists());
}

#[test]
fn deleted_decks_leave_places_that_take_new_ones() {
    let d = tempfile::tempdir().unwrap();
    let p = demo_game(d.path());
    let before = rules(&p);
    for deck in decks::list(p.db()).unwrap() {
        decks::delete(&p, &deck.id, true).unwrap();
    }
    let s = ready::status(&p).unwrap();
    assert!(s
        .spots
        .iter()
        .any(|x| x.part == Part::Campaign && x.needs == "deck"));
    assert!(s.spots.iter().any(|x| x.part == Part::Modes));
    assert_eq!(rules(&p), before, "the places are still there");
    // The rules can still be edited and saved.
    setup::save_rules(&p, &before).unwrap();
    // Without a deck there is nothing to put there.
    assert!(!ready::fill(&p).unwrap().is_empty());

    // The same decks again: everything works as before.
    decks::add_demo(&p).unwrap();
    assert_eq!(ready::status(&p).unwrap().spots, []);
    assert_eq!(problems(&p), Vec::<String>::new());
}

#[test]
fn without_any_demo_content_the_game_takes_the_creators_own() {
    let d = tempfile::tempdir().unwrap();
    let mut p = demo_game(d.path());
    let before = rules(&p);
    decks::remove_demo(&p).unwrap();
    demo::remove(&p, true).unwrap();
    assert!(decks::list(p.db()).unwrap().is_empty());
    let s = ready::status(&p).unwrap();
    assert_eq!(s.missing, [], "every part keeps its place");
    assert!(!s.spots.is_empty());
    let r = rules(&p);
    setup::save_rules(&p, &r).unwrap();
    assert_eq!(r.campaigns.list[0].stops.len(), 12);
    let state = State::load(&p.db().conn()).unwrap();
    assert!(
        state.scenarios.is_empty(),
        "the tutorial was about demo cards"
    );
    // The demo's own rules went, as always.
    let plain = GameRules::default();
    assert_eq!((&r.deck, &r.phases), (&plain.deck, &plain.phases));
    assert_eq!(r.front_end, before.front_end);

    own_content(&p);
    // A pack that looks for something no card has is empty too.
    let mut r = rules(&p);
    r.packs.packs[1].filter = Some(serde_json::from_value(json!({"tags": ["gone"]})).unwrap());
    setup::save_rules(&p, &r).unwrap();
    assert_eq!(ready::fill(&p).unwrap(), []);
    let r = rules(&p);
    assert!(r.packs.packs[1].filter.is_none());
    let own: Vec<String> = decks::list(p.db())
        .unwrap()
        .into_iter()
        .map(|d| d.id)
        .collect();
    assert!(r.packs.shop.decks.iter().all(|d| own.contains(&d.deck_id)));
    assert_eq!(problems(&p), Vec::<String>::new());
    let mut req = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    let key = PublisherKey::generate("Tester").unwrap();
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    publish::publish(&mut p, &registry(), &sandbox(), &key, &req, None).unwrap();
}

#[test]
fn the_demo_can_go_and_come_back() {
    let d = tempfile::tempdir().unwrap();
    let p = demo_game(d.path());
    let before = rules(&p);
    decks::remove_demo(&p).unwrap();
    demo::remove(&p, true).unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    let after = rules(&p);
    assert_eq!((&after.deck, &after.phases), (&before.deck, &before.phases));
    assert_eq!(after.live, before.live);
    assert_eq!(ready::status(&p).unwrap().spots, []);
    assert_eq!(problems(&p), Vec::<String>::new());
}

#[test]
fn an_opponent_a_battle_uses_can_be_deleted() {
    let d = tempfile::tempdir().unwrap();
    let p = demo_game(d.path());
    let bot = {
        let state = State::load(&p.db().conn()).unwrap();
        let x = state
            .ai_opponents
            .iter()
            .find(|(i, _)| i.name == "Tutorial Bot");
        x.unwrap().0.id.clone()
    };
    assert!(json!(rules(&p).campaigns).to_string().contains(&bot));
    let uses = setup::usages(p.db(), SetupKind::AiOpponent, &bot).unwrap();
    assert!(!uses.is_empty() && uses.iter().all(|u| !u.blocking));
    setup::delete_item(&p, SetupKind::AiOpponent, &bot, true).unwrap();
    assert!(!json!(rules(&p)).to_string().contains(&bot));
    assert_eq!(problems(&p), Vec::<String>::new());
}

#[test]
fn an_older_game_is_offered_what_it_lacks_once_and_keeps_the_rest() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Old game", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    let mut r = rules(&p);
    r.campaigns = serde_json::from_value(json!({"list": [{
        "id": "mine", "name": "Mine", "map": {"id": "map", "name": "Map"},
        "stops": [{"id": "a", "name": "A", "does": {"type": "conversation", "lines": [{"text": "Hi"}]}}]}]}))
    .unwrap();
    r.front_end = serde_json::from_value(json!({"enabled": true, "startScreen": "s",
        "screens": [{"id": "s", "name": "Start", "blocks": []}]}))
    .unwrap();
    setup::save_rules(&p, &r).unwrap();

    let s = ready::status(&p).unwrap();
    assert!(s.offer);
    assert_eq!(
        s.missing,
        [
            Part::Packs,
            Part::Rewards,
            Part::Shop,
            Part::Modes,
            Part::Events
        ]
    );
    let added = ready::add(&p, &Part::ALL).unwrap();
    assert_eq!(added.parts, s.missing);
    assert_eq!(added.no_button, s.missing);
    let now = rules(&p);
    assert_eq!(now.front_end, r.front_end);
    assert_eq!(now.campaigns.list, r.campaigns.list);
    assert_eq!(now.combat, r.combat);
    assert_eq!(problems(&p), Vec::<String>::new());

    // Answering ends the offer, whatever is still missing.
    let q = Project::create(d.path(), "Declined", "").unwrap();
    demo::add(&q).unwrap();
    assert!(ready::status(&q).unwrap().offer);
    ready::settle(&q).unwrap();
    let s = ready::status(&q).unwrap();
    assert!(!s.offer && s.missing.len() == Part::ALL.len());
}

#[test]
fn every_part_stands_alone_and_in_an_empty_project() {
    let d = tempfile::tempdir().unwrap();
    for part in Part::ALL {
        let p = Project::create(d.path(), &format!("Only {part:?}"), "").unwrap();
        demo::add(&p).unwrap();
        decks::add_demo(&p).unwrap();
        let with = match part {
            Part::Shop => vec![Part::Packs, part],
            _ => vec![part],
        };
        assert_eq!(ready::add(&p, &[part]).unwrap().parts, with);
        assert!(!ready::status(&p).unwrap().missing.contains(&part));
        assert_eq!(problems(&p), Vec::<String>::new(), "{part:?}");
        assert_eq!(ready::add(&p, &[part]).unwrap().parts, [], "only once");
    }
    let p = Project::create(d.path(), "Empty", "").unwrap();
    assert!(!ready::status(&p).unwrap().offer, "nothing to build on yet");
    assert_eq!(ready::add(&p, &Part::ALL).unwrap().parts, Part::ALL);
    own_content(&p);
    assert_eq!(ready::fill(&p).unwrap(), []);
    assert_eq!(problems(&p), Vec::<String>::new());
}

#[test]
fn a_new_player_can_start_everywhere_in_the_demo_game() {
    let d = tempfile::tempdir().unwrap();
    let mut p = demo_game(d.path());
    let mut req = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    let key = PublisherKey::generate("Tester").unwrap();
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let done = publish::publish(&mut p, &registry(), &sandbox(), &key, &req, None).unwrap();
    let lib = Library::new(&d.path().join("player"));
    let game = lib.install(&done.path, &sandbox()).unwrap().id;
    let gp = lib.open(&game).unwrap();
    let r = rules(&gp);

    // Two decks to begin with, the others are in the shop.
    let mine = lib.decks(&game, &gp).unwrap();
    assert_eq!(
        mine.len(),
        2,
        "{:?}",
        mine.iter().map(|d| &d.deck.name).collect::<Vec<_>>()
    );
    assert!(mine.iter().all(|d| d.missing_cards == 0));
    let state = State::load(&gp.db().conn()).unwrap();
    let locked: Vec<_> = (mine.iter().flat_map(|d| &d.deck.cards))
        .filter(|e| state.rules.packs.locked_cards.contains(&e.card_id))
        .collect();
    assert!(locked.is_empty(), "starter decks need nothing from a pack");
    assert_eq!(lib.tutorials(&game, &gp).unwrap().tutorials.len(), 1);

    // The packs earned from the start, one of them, and the starter bundle.
    let pack = r.packs.packs[0].id.clone();
    assert_eq!(lib.open_pack(&game, &gp, &pack).unwrap().cards.len(), 5);
    let shop = &r.campaigns.shops[0];
    let bundle = &shop
        .items
        .iter()
        .find(|i| i.name == "Starter bundle")
        .unwrap()
        .id;
    let got = lib
        .single_shop(&game, &gp, &shop.id, Some(bundle), false)
        .unwrap();
    assert_eq!(got.got.len(), 2);
    assert_eq!(got.deals.len(), 3);

    // The first campaign fight, and a run.
    let c = &r.campaigns.list[0];
    let stop = |name: &str| c.stops.iter().find(|s| s.name == name).unwrap().id.clone();
    let talk = Step::Finish {
        stop: stop("The road begins"),
        picks: vec![],
    };
    lib.campaign_step(&game, &gp, &c.id, &talk).unwrap();
    let deck = Some(mine[0].deck.id.as_str());
    let setup = lib
        .campaign_fight(&game, &gp, &c.id, &stop("First fight"), deck, None, "Ada")
        .unwrap();
    // The campaign's own table background goes along, and stays for a replay.
    assert_eq!(setup.background.scene, "gloom");
    let mut b = Bench::start(&gp, &registry(), setup).unwrap();
    assert_eq!(
        b.view(Viewer::Player(0), None).unwrap().background.scene,
        "gloom"
    );
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    lib.match_ended(&game, &gp, b.game()).unwrap();
    let now = lib.campaigns(&game, &gp).unwrap().remove(0);
    let fork = now.stops.iter().find(|s| s.id == stop("The fork")).unwrap();
    assert_eq!(fork.state, StopState::Open);
    let run = &r.campaigns.runs[0].id;
    lib.run_step(&game, &gp, run, &RunStep::Start { starter: 0 })
        .unwrap();
    let fight = lib.run_fight(&game, &gp, "Ada").unwrap();
    assert_eq!(fight.background.scene, "ember");
    Bench::start(&gp, &registry(), fight).unwrap();
}

#[test]
fn a_new_game_has_finished_screens_in_a_style() {
    let d = tempfile::tempdir().unwrap();
    // Empty: the screens are there, and rules can still come in.
    let p = Project::create(d.path(), "Blank", "").unwrap();
    ready::dress(&p, false).unwrap();
    let r = rules(&p);
    assert!(r.front_end.enabled && r.front_end.hub.enabled);
    assert_eq!(r.front_end.hub.style, "auto");
    assert_eq!(r.front_end.popups.list[0].title, "Blank");
    assert!(r.packs.packs.is_empty() && r.live.is_default());
    assert!(!setup::snapshot(p.db()).unwrap().rules_configured);
    demo::add(&p).unwrap();
    let now = rules(&p);
    assert!(setup::snapshot(p.db()).unwrap().rules_configured);
    assert_eq!(now.front_end, r.front_end);
    assert_eq!(now.table.mode, r.table.mode);
    assert!(!now.zones.is_empty());

    // The same with a rule set from a file.
    let p = Project::create(d.path(), "From a file", "").unwrap();
    ready::dress(&p, false).unwrap();
    let mut file = demo::demo_file().unwrap();
    file.cards.clear();
    let options = setup::ruleset::ImportOptions {
        include_rules: true,
        ..Default::default()
    };
    let own = rules(&p).front_end;
    setup::ruleset::import(&p, &file, options).unwrap();
    assert!(!rules(&p).zones.is_empty());
    assert_eq!(rules(&p).front_end, own);

    // Every starter kit, bare and, where it can be, as a whole game.
    for kit in kits::list().unwrap() {
        for whole in [false, true] {
            if whole && !kit.whole_game {
                continue;
            }
            let p = Project::create(d.path(), &format!("{} {whole}", kit.name), "").unwrap();
            kits::add(&p, &kit.id).unwrap();
            ready::dress(&p, whole).unwrap();
            let r = rules(&p);
            assert_eq!(r.front_end.hub.style, "auto", "{}", kit.name);
            assert_eq!(r.packs.enabled, whole, "{}", kit.name);
            assert_eq!(problems(&p), Vec::<String>::new(), "{}", kit.name);
            // Packs later on: the one banner nobody changed makes room.
            if !whole && kit.whole_game {
                let added = ready::add(&p, &[Part::Packs]).unwrap();
                assert_eq!(added.no_button, [], "Realms has a tab for them");
                assert_eq!(rules(&p).front_end.popups.list[0].title, "Booster pack");
            }
        }
    }
}

#[test]
fn a_front_end_from_before_keeps_its_look() {
    let d = tempfile::tempdir().unwrap();
    // The demo game is drawn for the first look.
    assert_eq!(rules(&demo_game(d.path())).front_end.hub.style, "");
    // Nobody's choice changes when parts are added.
    let p = Project::create(d.path(), "Older", "").unwrap();
    demo::add(&p).unwrap();
    let mut r = rules(&p);
    r.front_end =
        serde_json::from_value(json!({"enabled": true, "hub": {"enabled": true}})).unwrap();
    setup::save_rules(&p, &r).unwrap();
    ready::add(&p, &Part::ALL).unwrap();
    assert_eq!(rules(&p).front_end, r.front_end);
    let text = serde_json::to_string(&rules(&p).front_end).unwrap();
    assert!(!text.contains("style"), "{text}");
}
