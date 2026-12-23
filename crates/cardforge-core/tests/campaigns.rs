//! Campaigns: which stops open, what they give, the campaign's own deck and
//! shop, battles and what losing costs; in the studio's test and in Homebrew
//! Player, through publishing and an update.

use cardforge_core::campaign::{self, Fight, Journey, Step, StopState};
use cardforge_core::decks::{self, DeckInput};
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::{Command, Viewer};
use cardforge_core::extensions::{self, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::PublisherKey};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::{self, demo};
use serde_json::json;
use std::path::{Path, PathBuf};

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry() -> Registry {
    extensions::discover(&[], &sandbox())
}

/// The demo with two currencies and a campaign that has every kind of stop.
fn studio(dir: &Path) -> (Project, String) {
    let p = Project::create(dir, "Tide", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    let deck = decks::list(p.db()).unwrap().remove(0);
    let battle = decks::save(
        &p,
        DeckInput {
            id: None,
            name: "Pirate crew".into(),
            description: String::new(),
            cards: deck.cards.clone(),
            leader_id: deck.leader_id.clone(),
            kind: deck.kind,
            secondary_id: None,
            format_id: None,
            prints: Default::default(),
        },
    )
    .unwrap();
    let cards = setup::refs::State::load(&p.db().conn()).unwrap().cards;
    let (gem, secret) = (cards[0].id.clone(), cards[1].id.clone());
    let mut r = setup::get_rules(p.db()).unwrap();
    r.deck.leader = None;
    r.packs.enabled = false;
    r.progression.currencies = serde_json::from_value(json!([
        {"id": "shells", "currency": {"name": "Shells", "starting": 10}},
        {"id": "pearls", "currency": {"name": "Pearls", "starting": 0}},
    ]))
    .unwrap();
    r.campaigns = serde_json::from_value(json!({
        "onlyCards": [secret],
        "list": [{
            "id": "tide", "name": "The Tide",
            "map": {"id": "map", "name": "Map"},
            "ownDeck": {"starterDeck": deck.id, "cards": [{"cardId": gem, "count": 1}],
                        "rules": {"minCards": 5}},
            "stops": [
                {"id": "talk", "name": "Old sailor", "does": {"type": "conversation",
                    "lines": [{"speaker": "Sailor", "text": "Ahoy"}]},
                 "rewards": [{"reward": {"type": "currency", "currency": "shells", "amount": 5}}]},
                {"id": "fork", "name": "Fork", "after": [{"stop": "talk"}],
                 "does": {"type": "choice", "options": [
                    {"id": "sea", "label": "By sea"}, {"id": "land", "label": "By land"}]}},
                {"id": "shop", "name": "Trader", "after": [{"stop": "fork", "option": "land"}],
                 "does": {"type": "shop", "shop": "stall"}},
                {"id": "fight", "name": "Pirates", "after": [{"stop": "fork", "option": "sea"}],
                 "does": {"type": "battle", "deck": battle.id, "easy": true, "first": "opponent",
                    "retry": {"currency": "shells", "amount": 4},
                    "everyWin": [{"currency": "pearls", "amount": 2}]},
                 "rewards": [{"reward": {"type": "card", "cardId": secret, "count": 2}}]},
                {"id": "chest", "name": "Chest", "secret": true, "after": [{"stop": "fight"}],
                 "does": {"type": "reward", "pick": 1},
                 "rewards": [
                    {"reward": {"type": "card", "cardId": gem, "count": 1}, "stays": true},
                    {"reward": {"type": "currency", "currency": "pearls", "amount": 9}}]},
            ]}],
        "shops": [{"id": "stall", "name": "Stall", "campaign": "tide", "items": [
            {"id": "one", "sells": {"type": "card", "cardId": secret, "count": 1},
             "price": {"currency": "shells", "amount": 3}, "limit": 1, "stays": true}]}],
    }))
    .unwrap();
    setup::save_rules(&p, &r).unwrap();
    (p, secret)
}

fn publish(p: &mut Project, key: &PublisherKey, version: &str) -> PathBuf {
    let mut req = publish::defaults(p).unwrap().request;
    req.version = version.into();
    req.deck_mode = DeckMode::Builder;
    req.decks = (decks::list(p.db()).unwrap().into_iter())
        .filter(|d| d.name != "Pirate crew")
        .take(2)
        .map(|d| d.id)
        .collect();
    let done = publish::publish(p, &registry(), &sandbox(), key, &req, None).unwrap();
    done.path
}

fn go(stop: &str) -> Step {
    Step::Finish {
        stop: stop.into(),
        picks: vec![],
    }
}

#[test]
fn a_player_travels_through_a_campaign() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let (mut p, _) = studio(tmp.path());
    let file = publish(&mut p, &key, "1.0.0");
    let lib = Library::new(data.path());
    let game = lib.install(&file, &sandbox()).unwrap().id;
    let gp = lib.open(&game).unwrap();

    // The battle's deck is in the game, but not offered to players.
    let names = |d: Vec<cardforge_core::player::PlayerDeck>| -> Vec<String> {
        d.into_iter().map(|d| d.deck.name).collect()
    };
    assert!(!names(lib.decks(&game, &gp).unwrap()).contains(&"Pirate crew".to_string()));

    let state = |stop: &str| {
        let v = lib.campaigns(&game, &gp).unwrap().remove(0);
        v.stops.iter().find(|s| s.id == stop).unwrap().state
    };
    let money = |id: &str| {
        let v = lib.campaigns(&game, &gp).unwrap().remove(0);
        v.money.iter().find(|m| m.id == id).unwrap().amount
    };
    assert_eq!(state("talk"), StopState::Open);
    assert_eq!(state("fork"), StopState::Locked);
    assert_eq!(state("chest"), StopState::Hidden);
    let step = |s: Step| lib.campaign_step(&game, &gp, "tide", &s);
    assert!(step(go("fork")).is_err(), "not open yet");
    assert_eq!(step(go("talk")).unwrap().got.len(), 1);
    assert_eq!(money("shells"), 15);
    // A second visit gives nothing.
    assert!(step(go("talk")).unwrap().got.is_empty());
    assert_eq!(money("shells"), 15);
    let choose = |o: &str| Step::Choose {
        stop: "fork".into(),
        option: o.into(),
    };
    step(choose("sea")).unwrap();
    assert!(step(choose("land")).is_err(), "the path is taken");
    assert_eq!(state("fight"), StopState::Open);
    assert_eq!(state("shop"), StopState::Locked);

    // A battle uses the campaign's deck; leaving it does not deal a new one.
    let fight = || lib.campaign_fight(&game, &gp, "tide", "fight", None, None, "Ada");
    let setup = fight().unwrap();
    assert_eq!(setup.first_player, Some(1));
    assert_eq!(setup.seats[1].name, "Pirates");
    let seed = setup.seed;
    assert_eq!(fight().unwrap().seed, seed);
    let play = |loser: usize| {
        let mut b = Bench::start(&gp, &registry(), fight().unwrap()).unwrap();
        b.apply(loser, Command::Concede, Viewer::Player(0)).unwrap();
        lib.match_ended(&game, &gp, b.game()).unwrap();
    };
    play(0);
    let v = lib.campaigns(&game, &gp).unwrap().remove(0);
    assert!(v.stops.iter().any(|s| s.id == "fight" && s.pay_again));
    assert_eq!(money("shells"), 15);
    // Trying again costs 4, once.
    assert_ne!(fight().unwrap().seed, seed);
    assert_eq!(money("shells"), 11);
    play(1);
    assert_eq!(money("shells"), 11);
    assert_eq!(money("pearls"), 2);
    assert_eq!(state("chest"), StopState::Open);
    let deck = lib.campaigns(&game, &gp).unwrap().remove(0).deck.unwrap();
    let have = deck.pool.len();

    // Pick one of two; the card stays in the campaign.
    let pick = |picks: Vec<usize>| Step::Finish {
        stop: "chest".into(),
        picks,
    };
    assert!(step(pick(vec![0, 1])).is_err());
    assert!(step(pick(vec![])).is_err());
    let s = step(pick(vec![0])).unwrap();
    assert!(s.view.finished);
    let now = s.view.deck.unwrap().pool.len();
    assert_eq!(now, have + 1);
    assert_eq!(money("pearls"), 2);

    // Won battles pay each time, their reward only once, even started over.
    play(1);
    assert_eq!(money("pearls"), 4);
    step(Step::Restart).unwrap();
    assert_eq!(state("fork"), StopState::Locked);
    step(go("talk")).unwrap();
    assert_eq!(money("shells"), 11);

    // The campaign shop: limited, and what stays is not in the collection.
    step(choose("land")).unwrap();
    let buy = Step::Buy {
        stop: "shop".into(),
        item: "one".into(),
    };
    step(buy.clone()).unwrap();
    assert_eq!(money("shells"), 8);
    assert!(step(buy).is_err());

    // Progress survives an update.
    let file = publish(&mut p, &key, "1.1.0");
    drop(gp);
    lib.install(&file, &sandbox()).unwrap();
    let gp = lib.open(&game).unwrap();
    let v = lib.campaigns(&game, &gp).unwrap().remove(0);
    assert_eq!(v.bought.len(), 1);
    assert!(v
        .stops
        .iter()
        .any(|s| s.id == "shop" && s.state == StopState::Open));
}

#[test]
fn campaign_cards_are_locked_until_a_campaign_gives_them() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let (mut p, _) = studio(tmp.path());
    let file = publish(&mut p, &key, "1.0.0");
    let lib = Library::new(data.path());
    let game = lib.install(&file, &sandbox()).unwrap().id;
    let gp = lib.open(&game).unwrap();
    let secret = setup::get_rules(gp.db()).unwrap().campaigns.only_cards[0].clone();
    let allowed = || {
        let s = lib.pack_status(&game, &gp).unwrap();
        assert!(s.some_locked && !s.enabled);
        s.cards
            .iter()
            .find(|c| c.card_id == secret)
            .unwrap()
            .allowed
    };
    assert_eq!(allowed(), Some(0));
    for s in [
        go("talk"),
        Step::Choose {
            stop: "fork".into(),
            option: "sea".into(),
        },
    ] {
        lib.campaign_step(&game, &gp, "tide", &s).unwrap();
    }
    let setup = lib
        .campaign_fight(&game, &gp, "tide", "fight", None, None, "Ada")
        .unwrap();
    let mut b = Bench::start(&gp, &registry(), setup).unwrap();
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    lib.match_ended(&game, &gp, b.game()).unwrap();
    assert_eq!(allowed(), None, "a game without packs has no copy counts");
}

#[test]
fn the_studio_tries_any_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let (p, _) = studio(tmp.path());
    let (j, setup) = campaign::test_fight(&p, "tide", Journey::default(), "fight", None).unwrap();
    let mut b = Bench::start(&p, &registry(), setup).unwrap();
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    let t = campaign::test_fought(&p, "tide", j, b.game()).unwrap();
    assert_eq!(t.got.len(), 2);
    let pick = Step::Finish {
        stop: "chest".into(),
        picks: vec![1],
    };
    let t = campaign::test_step(&p, "tide", t.journey, Some(pick)).unwrap();
    assert!(t.view.finished);
}

#[test]
fn a_battle_is_played_in_the_format_of_its_deck() {
    let tmp = tempfile::tempdir().unwrap();
    let (p, _) = studio(tmp.path());
    let mut r = setup::get_rules(p.db()).unwrap();
    r.formats = serde_json::from_value(json!([{"id": "quick", "name": "Quick"}])).unwrap();
    r.campaigns.list[0].own_deck = None;
    for s in &mut r.campaigns.list[0].stops {
        s.rewards.iter_mut().for_each(|x| x.stays = false);
    }
    r.campaigns.shops[0].items[0].stays = false;
    setup::save_rules(&p, &r).unwrap();
    let mut all = decks::list(p.db()).unwrap();
    let mut crew = all.remove(all.iter().position(|d| d.name == "Pirate crew").unwrap());
    let input = |d: &decks::Deck| DeckInput {
        id: Some(d.id.clone()),
        name: d.name.clone(),
        description: String::new(),
        cards: d.cards.clone(),
        leader_id: d.leader_id.clone(),
        kind: d.kind,
        secondary_id: None,
        format_id: Some("quick".into()),
        prints: Default::default(),
    };
    crew = decks::save(&p, input(&crew)).unwrap();
    let fight = |id: &str| campaign::test_fight(&p, "tide", Journey::default(), "fight", Some(id));
    let no = fight(&all[0].id).unwrap_err().to_string();
    assert!(no.contains("a deck for Quick"), "{no}");
    let (_, setup) = fight(&crew.id).unwrap();
    assert_eq!(setup.format.as_deref(), Some("quick"));
    Bench::start(&p, &registry(), setup).unwrap();
}

#[test]
fn leaving_a_battle_for_another_does_not_deal_new_cards() {
    let tmp = tempfile::tempdir().unwrap();
    let (p, _) = studio(tmp.path());
    let elsewhere = Fight {
        stop: "elsewhere".into(),
        seed: "7".into(),
    };
    let j = Journey {
        fight: Some(elsewhere.clone()),
        ..Journey::default()
    };
    let (mut j, first) = campaign::test_fight(&p, "tide", j, "fight", None).unwrap();
    assert_eq!(j.left["elsewhere"], "7");
    // Off to the other battle, and back.
    let left = j.fight.replace(elsewhere).unwrap();
    j.left = [(left.stop, left.seed)].into();
    let (j, again) = campaign::test_fight(&p, "tide", j, "fight", None).unwrap();
    assert_eq!(again.seed, first.seed);
    assert_eq!(j.left.keys().collect::<Vec<_>>(), ["elsewhere"]);
}

#[test]
fn mistakes_are_named() {
    let tmp = tempfile::tempdir().unwrap();
    let (p, _) = studio(tmp.path());
    let good = setup::get_rules(p.db()).unwrap();
    let refuse = |change: &dyn Fn(&mut serde_json::Value), says: &str| {
        let mut v = serde_json::to_value(&good).unwrap();
        change(&mut v["campaigns"]);
        let e = setup::save_rules(&p, &serde_json::from_value(v).unwrap())
            .unwrap_err()
            .to_string();
        assert!(e.contains(says), "{e}");
    };
    refuse(
        &|c| c["list"][0]["stops"][1]["after"][0]["stop"] = json!("nowhere"),
        "a stop that is gone",
    );
    refuse(
        &|c| c["list"][0]["stops"][2]["after"][0]["option"] = json!("air"),
        "a choice that is gone",
    );
    refuse(
        &|c| c["shops"][0]["campaign"] = json!(null),
        "does not belong",
    );
    refuse(
        &|c| {
            c["list"][0].as_object_mut().unwrap().remove("ownDeck");
        },
        "only a card can stay",
    );
    // Two stops that wait for each other can be drawn, but not published.
    let mut r = good.clone();
    r.campaigns.list[0].stops[0].after = vec![setup::campaigns::After {
        stop: "fork".into(),
        option: None,
    }];
    setup::save_rules(&p, &r).unwrap();
    let all = decks::list(p.db()).unwrap();
    let known = all.iter().map(|d| d.id.as_str()).collect();
    let said = r.campaigns.problems(&known).join("\n");
    assert!(said.contains("no stop is open from the start"), "{said}");
    assert!(said.contains("no path leads there"), "{said}");
}

#[test]
fn a_battle_starts_from_a_scenario() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (mut p, secret) = studio(tmp.path());
    let hand = {
        let rules = setup::get_rules(p.db()).unwrap();
        let hand = |z: &&setup::model::Zone| z.role == setup::model::ZoneRole::Hand;
        rules.zones.iter().find(hand).unwrap().id.clone()
    };
    let other = decks::list(p.db()).unwrap().pop().unwrap().id;
    let save = |p: &Project, name: &str| {
        let data = json!({"turn": 4, "activePlayer": 1,
            "players": [{"deckId": other}],
            "cards": [{"cardId": secret, "player": 0, "zone": hand, "copies": 3}]});
        let input = setup::ItemInput {
            id: None,
            name: name.into(),
            data,
        };
        setup::save_item(p, setup::model::SetupKind::Scenario, input).unwrap()
    };
    let ambush = save(&p, "Ambush");
    save(&p, "Only for me");
    let mut r = setup::get_rules(p.db()).unwrap();
    let stop = &mut r.campaigns.list[0].stops[3];
    let setup::campaigns::StopKind::Battle { battle } = &mut stop.does else {
        panic!("the battle");
    };
    battle.scenario = Some(ambush.id.clone());
    stop.after.clear();
    setup::save_rules(&p, &r).unwrap();
    let check = |b: &Bench| {
        let s = b.game().state();
        assert_eq!((s.turn, s.active_player), (4, 1));
        let z = |z: &&_| -> bool {
            let z: &cardforge_core::engine::ZoneState = z;
            z.zone_id == hand && z.owner == Some(0)
        };
        assert_eq!(s.zones.iter().find(z).unwrap().cards.len(), 3);
        s.instances.values().filter(|i| i.owner == 0).count() - 3
    };

    let (_, setup) = campaign::test_fight(&p, "tide", Journey::default(), "fight", None).unwrap();
    let own = setup.decks[0].len();
    let tried = check(&Bench::start(&p, &registry(), setup).unwrap());
    assert_eq!(tried, own, "the campaign's deck, not the scenario's");

    // Players get that board and no other.
    let key = PublisherKey::generate("Test Studio").unwrap();
    let file = publish(&mut p, &key, "1.0.0");
    let lib = Library::new(data.path());
    let game = lib.install(&file, &sandbox()).unwrap().id;
    let gp = lib.open(&game).unwrap();
    let boards = setup::snapshot(gp.db()).unwrap().scenarios;
    let names: Vec<_> = boards.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Ambush"]);
    let setup = lib
        .campaign_fight(&game, &gp, "tide", "fight", None, None, "Ada")
        .unwrap();
    assert_eq!(check(&Bench::start(&gp, &registry(), setup).unwrap()), own);

    // It stays as long as a battle needs it.
    let kind = setup::model::SetupKind::Scenario;
    let no = setup::delete_item(&p, kind, &ambush.id, true).unwrap_err();
    assert!(no.to_string().contains("still used"), "{no}");

    // A puzzle's board is only a board here.
    let mut data = ambush.data.clone();
    data["puzzle"] = json!({});
    data.as_object_mut().unwrap().remove("players");
    let input = setup::ItemInput {
        id: Some(ambush.id.clone()),
        name: "Ambush".into(),
        data,
    };
    setup::save_item(&p, kind, input).unwrap();
    let (_, setup) = campaign::test_fight(&p, "tide", Journey::default(), "fight", None).unwrap();
    let b = Bench::start(&p, &registry(), setup).unwrap();
    assert!(b.view(Viewer::Player(0), None).unwrap().puzzle.is_none());
}
