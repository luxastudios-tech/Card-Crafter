//! Currencies, looks, achievements and quests of a published game.

use cardforge_core::decks;
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::{Command, Seat, Viewer};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::player::{Library, PackPayment, PlayerProfile};
use cardforge_core::progress::{NewsKind, ProgressView};
use cardforge_core::project::Project;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::dates::Dates;
use cardforge_core::setup::goals::*;
use cardforge_core::setup::model::{
    CardPack, CollectionMode, Currency, GameRules, SetupKind, ShopDeck,
};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use cardforge_core::CoreError;
use std::collections::BTreeMap;
use std::path::PathBuf;

const PACK: &str = "6f0a4b1e-2f0e-4c39-9f6a-111111111111";

fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn registry(p: &Project) -> Registry {
    extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    )
}

fn message<T: std::fmt::Debug>(r: Result<T, CoreError>) -> String {
    match r.unwrap_err() {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

fn demo_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Five Realms", "Five elements.").unwrap();
    demo::add(&project).unwrap();
    decks::add_demo(&project).unwrap();
    (dir, project)
}

fn state(p: &Project) -> State {
    State::load(&p.db().conn()).unwrap()
}

fn id_of(p: &Project, name: &str) -> String {
    let s = state(p);
    s.cards.iter().find(|c| c.name == name).unwrap().id.clone()
}

fn edit(p: &Project, f: impl FnOnce(&mut GameRules)) {
    let mut r = setup::get_rules(p.db()).unwrap();
    f(&mut r);
    setup::save_rules(p, &r).unwrap();
}

fn publish(p: &mut Project, key: &PublisherKey, version: &str) -> PathBuf {
    let mut req: PublishRequest = publish::defaults(p).unwrap().request;
    req.version = version.into();
    req.deck_mode = DeckMode::Builder;
    req.decks = decks::list(p.db())
        .unwrap()
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    let reg = registry(p);
    publish::player_terms::save(p, "Be kind to each other.").unwrap();
    publish::publish(p, &reg, &sandbox(), key, &req, None)
        .unwrap()
        .path
}

fn match_with(p: &Project, seed: u64, mine: Vec<String>, theirs: Vec<String>) -> Bench {
    Bench::start(
        p,
        &registry(p),
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            decks: vec![mine, theirs],
            seed: Some(seed),
            first_player: Some(0),
            developer: false,
            seats: vec![
                Seat::default(),
                Seat {
                    name: "Robin".into(),
                    ..Default::default()
                },
            ],
            always_ask: false,
            leaders: vec![],
            secondary: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap()
}

fn goal(id: &str, kind: GoalKind, count: u32, rewards: Vec<Reward>) -> Goal {
    Goal {
        id: id.into(),
        name: format!("Goal {id}"),
        kind,
        count,
        rewards,
        ..Default::default()
    }
}

fn look(id: &str, kind: LookKind) -> Look {
    Look {
        id: id.into(),
        name: format!("Look {id}"),
        kind,
        ..Default::default()
    }
}

fn gems(amount: u32) -> Reward {
    Reward::Currency {
        currency: "gems".into(),
        amount,
    }
}

fn amount(v: &ProgressView, id: &str) -> u64 {
    v.money.iter().find(|m| m.id == id).unwrap().amount
}

/// A game with packs, a shop, gems, looks, achievements and quests.
fn game(p: &Project) {
    let cards = vec![id_of(p, "Ember Scout"), id_of(p, "Fireball")];
    let fire = state(p)
        .elements
        .iter()
        .find(|(i, _)| i.name == "Fire")
        .unwrap()
        .0
        .id
        .clone();
    let deck = decks::list(p.db()).unwrap()[0].id.clone();
    let reward_card = cards[1].clone();
    edit(p, move |r| {
        r.packs.enabled = true;
        r.packs.collection = CollectionMode::Copies;
        r.packs.locked_cards = cards.clone();
        r.packs.packs = vec![CardPack {
            id: PACK.into(),
            name: "Booster".into(),
            cards_per_pack: 1,
            cards: vec![cards[0].clone()],
            price: Some(30),
            price_currency: "gems".into(),
            ..CardPack::default()
        }];
        r.packs.earning.enabled = true;
        r.packs.earning.starting_packs = 0;
        r.packs.shop.enabled = true;
        let g = &mut r.progression;
        g.currencies = vec![GameCurrency {
            id: "gems".into(),
            currency: Currency {
                name: "Gems".into(),
                starting: 10,
                per_win: 20,
                min_turns: 0,
                ..Default::default()
            },
            ..Default::default()
        }];
        g.looks = vec![
            look("box", LookKind::DeckBox),
            Look {
                free: true,
                ..look("ring", LookKind::Outline)
            },
            look("fire", LookKind::Outline),
            Look {
                free: true,
                ..look("red", LookKind::Sleeve)
            },
            Look {
                price: Some(Price {
                    currency: "gems".into(),
                    amount: 25,
                }),
                ..look("gold", LookKind::Sleeve)
            },
        ];
        g.deck_styles = BTreeMap::from([(
            deck.clone(),
            DeckStyle {
                deck_box: "box".into(),
                ..Default::default()
            },
        )]);
        g.achievements = vec![
            goal(
                "first",
                GoalKind::Win,
                1,
                vec![
                    Reward::Packs {
                        pack_id: PACK.into(),
                        count: 2,
                    },
                    Reward::Title {
                        title: "Champion".into(),
                    },
                ],
            ),
            goal("streak", GoalKind::Streak, 2, vec![]),
            // The pack brings the first card, whose reward is the second:
            // both cards then finish the last goal.
            goal(
                "one",
                GoalKind::Collect,
                1,
                vec![Reward::Card {
                    card_id: reward_card.clone(),
                    count: 1,
                }],
            ),
            Goal {
                cards: CardPick {
                    card_ids: cards.clone(),
                    ..Default::default()
                },
                ..goal(
                    "both",
                    GoalKind::Collect,
                    0,
                    vec![Reward::Look {
                        look_id: "box".into(),
                    }],
                )
            },
            Goal {
                deck: CardPick {
                    element_ids: vec![fire],
                    ..Default::default()
                },
                ..goal("fire", GoalKind::Win, 1, vec![])
            },
        ];
        g.quests.enabled = true;
        g.quests.per_day = 1;
        g.quests.daily = vec![goal("daily", GoalKind::Play, 1, vec![gems(5)])];
        g.quests.weekly = vec![goal("weekly", GoalKind::OpenPacks, 2, vec![gems(7)])];
    });
}

#[test]
fn a_player_earns_spends_and_keeps_everything_across_an_update() {
    let (_d, mut author) = demo_project();
    game(&author);
    let key = PublisherKey::generate("Test Studio").unwrap();
    let v1 = publish(&mut author, &key, "1.0.0");
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let id = &g.id;

    // A new player: the starting amount, the free look, quests on the board.
    let v = lib.progress(id, &project).unwrap();
    assert_eq!(amount(&v, "gems"), 10);
    assert_eq!(v.looks, ["ring", "red"]);
    assert_eq!((v.daily.len(), v.weekly.len()), (1, 1));
    assert_eq!(v.achievements[3].target, 2, "every card that fits");
    assert!(lib.take_news(id).unwrap().is_empty());

    // The premade deck wears what its creator gave it.
    let dressed = decks::list(author.db()).unwrap()[0].name.clone();
    let named = |project: &Project| {
        let mut all = lib.decks(id, project).unwrap().into_iter();
        all.find(|d| d.deck.name == dressed).unwrap()
    };
    let premade = named(&project);
    assert_eq!(premade.style.deck_box, "box");

    // Nothing is given for a match that is still being played.
    let cards = premade.deck.card_ids();
    let mut b = match_with(&project, 5, cards.clone(), cards.clone());
    lib.match_ended(id, &project, b.game()).unwrap();
    assert!(lib.take_news(id).unwrap().is_empty());
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    for _ in 0..3 {
        lib.match_ended(id, &project, b.game()).unwrap();
    }
    let v = lib.progress(id, &project).unwrap();
    // 10 to start, 20 for the win, 5 for the quest; once.
    assert_eq!(amount(&v, "gems"), 35);
    assert_eq!(v.packs[PACK], 2);
    assert!(v.achievements[0].done.is_some() && v.daily[0].done.is_some());
    assert_eq!(v.achievements[1].n, 1);
    assert_eq!(v.achievements[4].done, None, "the deck is not only fire");
    let news = lib.take_news(id).unwrap();
    assert_eq!(
        news.iter().map(|n| n.kind).collect::<Vec<_>>(),
        [NewsKind::Match, NewsKind::Achievement, NewsKind::Quest]
    );
    assert!(lib.take_news(id).unwrap().is_empty());

    // The earned title can be worn, others cannot.
    let titled = |t: &str| PlayerProfile {
        name: "Me".into(),
        title: Some(t.into()),
        ..Default::default()
    };
    lib.save_profile(id, &project, &titled("Champion")).unwrap();
    assert_eq!(
        lib.profile(id, &project).unwrap().title.as_deref(),
        Some("Champion")
    );
    assert!(lib.save_profile(id, &project, &titled("King")).is_err());

    // So can an outline the player has, and it is kept.
    let ring = |r: &str| PlayerProfile {
        outline_id: Some(r.into()),
        ..titled("Champion")
    };
    let saved = lib.save_profile(id, &project, &ring("ring")).unwrap();
    assert_eq!(saved.outline_id.as_deref(), Some("ring"));
    for other in ["fire", "box", "gone"] {
        let e = message(lib.save_profile(id, &project, &ring(other)));
        assert!(e.contains("do not have that outline"), "{e}");
    }

    // Reward packs open at no cost, twice; they set off the other goals.
    let open = |n, pay| lib.open_packs_paying(id, &project, PACK, n, pay);
    assert!(message(open(3, PackPayment::Granted)).contains("no more"));
    let o = open(2, PackPayment::Granted).unwrap();
    assert!(o.status.granted.is_empty());
    let v = lib.progress(id, &project).unwrap();
    assert!(v.achievements[2].done.is_some() && v.achievements[3].done.is_some());
    assert!(v.looks.contains(&"box".to_string()));
    assert_eq!(amount(&v, "gems"), 42, "the weekly quest");
    assert_eq!(lib.take_news(id).unwrap().len(), 3);

    // Packs and looks are paid in gems.
    let o = open(1, PackPayment::Currency).unwrap();
    assert_eq!(o.status.money[0].amount, 12);
    assert_eq!(o.status.currency, Some(0));
    assert!(message(open(1, PackPayment::Currency)).contains("costs 30 Gems; you have 12"));
    assert!(message(lib.buy_look(id, &project, "gold")).contains("costs 25 Gems"));

    // A deck wears only what the player has, in the right place.
    let deck = premade.deck.id.clone();
    let wear = |sleeve: &str, back: &str| DeckStyle {
        sleeve: sleeve.into(),
        back: back.into(),
        ..Default::default()
    };
    let dress = |s: &DeckStyle| lib.set_deck_style(id, &project, &deck, s);
    assert!(message(dress(&wear("gold", ""))).contains("do not have"));
    assert!(message(dress(&wear("", "red"))).contains("does not have"));
    dress(&wear("red", "")).unwrap();

    // A second win: two in a row, and enough for the gold sleeves.
    let mut b = match_with(&project, 6, cards.clone(), cards.clone());
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    lib.match_ended(id, &project, b.game()).unwrap();
    let v = lib.buy_look(id, &project, "gold").unwrap();
    assert_eq!(amount(&v, "gems"), 7);
    assert!(v.achievements[1].done.is_some());
    assert!(message(lib.buy_look(id, &project, "gold")).contains("already have"));

    // An update keeps it all, and takes off a look that is gone.
    edit(&author, |r| {
        r.progression.looks.retain(|l| l.id != "red");
    });
    drop(project);
    let v2 = publish(&mut author, &key, "1.0.1");
    lib.install(&v2, &sandbox()).unwrap();
    let project = lib.open(id).unwrap();
    let after = lib.progress(id, &project).unwrap();
    assert_eq!(amount(&after, "gems"), 7);
    assert_eq!(after.looks, ["box", "ring", "gold"]);
    assert_eq!(after.achievements, v.achievements);
    assert_eq!(after.daily, v.daily);
    let d = named(&project);
    assert!(d.style.is_empty(), "red is gone: {:?}", d.style);
}

#[test]
fn a_seats_deck_look_reaches_the_table_and_the_saved_match() {
    let (_d, p) = demo_project();
    let cards = decks::list(p.db()).unwrap()[0].card_ids();
    let setup = BenchSetup {
        scenario: None,
        keep_decks: false,
        format: None,
        decks: vec![cards.clone(), cards],
        seed: Some(1),
        first_player: Some(0),
        developer: false,
        seats: vec![Seat {
            style: Some(DeckStyle {
                sleeve: "red".into(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        always_ask: false,
        leaders: vec![],
        secondary: vec![],
        opponents: vec![],
        background: Default::default(),
    };
    let b = Bench::start(&p, &registry(&p), setup).unwrap();
    b.save_record(&p).unwrap();
    let again = Bench::resume(&p, &registry(&p)).unwrap();
    for b in [&b, &again] {
        let v = b.view(Viewer::Player(1), None).unwrap().view;
        assert_eq!(v.players[0].style.as_ref().unwrap().sleeve, "red");
        assert!(v.players[1].style.is_none());
    }
}

#[test]
fn the_rules_are_checked_and_untouched_games_save_as_before() {
    let (_d, p) = demo_project();
    let rules = setup::get_rules(p.db()).unwrap();
    assert!(!serde_json::to_string(&rules)
        .unwrap()
        .contains("progression"));
    game(&p);
    let rules = setup::get_rules(p.db()).unwrap();
    let bad = |f: &dyn Fn(&mut ProgressionRules)| {
        let mut x = rules.clone();
        f(&mut x.progression);
        message(setup::save_rules(&p, &x))
    };
    assert!(bad(&|x| x.currencies.clear()).contains("currency that is not in the game"));
    assert!(bad(&|x| x.looks.clear()).contains("no longer in the game"));
    assert!(bad(&|x| x.achievements[0].name = " ".into()).contains("needs a name"));
    assert!(bad(&|x| x.achievements[0].count = 0).contains("1 to"));
    assert!(bad(&|x| x.achievements[1].id = "first".into()).contains("own id"));
    assert!(bad(&|x| x.achievements[0].rewards = vec![gems(0)]).contains("1 to"));
    assert!(bad(&|x| x.quests.per_day = 99).contains("at most 10"));
    // An element a goal asks for cannot be deleted from under it.
    let s = state(&p);
    let fire = s.elements.iter().find(|(i, _)| i.name == "Fire").unwrap();
    let e = setup::delete_item(&p, SetupKind::Element, &fire.0.id, true).unwrap_err();
    assert!(e.to_string().contains("Goal fire") || format!("{e:?}").contains("Goal fire"));
}

/// A day so many days from the player's today.
fn day(from_now: i64) -> String {
    let d = cardforge_core::setup::dates::today() + chrono::Duration::days(from_now);
    cardforge_core::setup::dates::day_text(d)
}

fn dates(from: i64, until: i64) -> Dates {
    Dates {
        from: day(from),
        until: day(until),
        yearly: false,
    }
}

#[test]
fn an_events_currency_and_goods_are_there_only_on_their_days() {
    let (_d, mut author) = demo_project();
    game(&author);
    let deck = decks::list(author.db()).unwrap()[0].clone();
    // Stars: 3 to start, 4 a win, gone after the event. The shop sells a
    // title, a pack and a deck, all on the same days.
    let stage = |author: &Project, d: Dates| {
        edit(author, |r| {
            r.progression.achievements.clear();
            r.progression.quests.enabled = false;
            r.progression.currencies.truncate(1);
            r.progression.currencies.push(GameCurrency {
                id: "stars".into(),
                currency: Currency {
                    name: "Stars".into(),
                    starting: 3,
                    per_win: 4,
                    min_turns: 0,
                    ..Default::default()
                },
                dates: d.clone(),
                expires: true,
                converts: None,
            });
            r.packs.packs[0].price = Some(0);
            r.packs.packs[0].dates = d.clone();
            r.packs.shop.decks = vec![ShopDeck {
                deck_id: deck.id.clone(),
                dates: d.clone(),
                ..Default::default()
            }];
            r.campaigns.shops = serde_json::from_value(serde_json::json!([{
                "id": "stall", "name": "Stall", "items": [{
                    "id": "t", "sells": {"type": "title", "title": "Star"},
                    "price": {"currency": "stars", "amount": 2}, "dates": d}]}]))
            .unwrap();
        })
    };
    let key = PublisherKey::generate("Test Studio").unwrap();
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let release = |author: &mut Project, d: Dates, version: &str| {
        stage(author, d);
        let file = publish(author, &key, version);
        lib.install(&file, &sandbox()).unwrap().id
    };

    // The event is on, today being its last day.
    let id = release(&mut author, dates(-3, 0), "1.0.0");
    let stars = |project: &Project| {
        let v = lib.progress(&id, project).unwrap();
        let m = v.money.iter().find(|m| m.id == "stars").unwrap().clone();
        (m.amount, m.closed)
    };
    let win = |project: &Project, seed: u64| {
        let cards = lib.decks(&id, project).unwrap()[0].deck.card_ids();
        let mut b = match_with(project, seed, cards.clone(), cards);
        b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
        lib.match_ended(&id, project, b.game()).unwrap();
    };
    let project = lib.open(&id).unwrap();
    assert_eq!(stars(&project), (3, false));
    win(&project, 1);
    assert_eq!(stars(&project), (7, false));
    let buy = |project: &Project| lib.single_shop(&id, project, "stall", Some("t"), false);
    buy(&project).unwrap();
    assert_eq!(stars(&project), (5, false));
    let open = |project: &Project, pay| lib.open_packs_paying(&id, project, PACK, 1, pay);
    open(&project, PackPayment::Currency).unwrap();
    drop(project);

    // Over: what was left is gone, nothing is earned or sold.
    release(&mut author, dates(-3, -1), "1.0.1");
    let project = lib.open(&id).unwrap();
    assert_eq!(stars(&project), (0, true));
    win(&project, 2);
    assert_eq!(stars(&project), (0, true));
    assert!(message(buy(&project)).contains("not on sale today"));
    assert!(message(open(&project, PackPayment::Currency)).contains("cannot be had today"));
    let sold = lib.pack_status(&id, &project).unwrap().shop_decks;
    assert_eq!(sold[0].dates, dates(-3, -1));
    assert!(message(lib.buy_deck(&id, &project, &sold[0].deck_id)).contains("not on sale today"));
    drop(project);

    // The same event made longer brings the amount back; the next one
    // starts anew.
    release(&mut author, dates(-3, 2), "1.0.2");
    let project = lib.open(&id).unwrap();
    assert_eq!(stars(&project), (5, false));
    drop(project);
    release(&mut author, dates(0, 9), "1.0.3");
    let project = lib.open(&id).unwrap();
    win(&project, 3);
    let running = stars(&project).0;
    drop(project);
    release(&mut author, dates(0, 20), "1.0.4");
    let project = lib.open(&id).unwrap();
    assert_eq!(stars(&project).0, running, "a longer event goes on");

    // Rules that make no sense are refused.
    let save = |change: &dyn Fn(&mut GameRules)| {
        let mut r = setup::get_rules(author.db()).unwrap();
        change(&mut r);
        message(setup::save_rules(&author, &r))
    };
    let forever = save(&|r| r.progression.currencies[1].dates.until.clear());
    assert!(forever.contains("needs a last day"), "{forever}");
    let back = save(&|r| r.packs.shop.decks[0].dates = dates(2, 1));
    assert!(back.contains("before its first"), "{back}");
    let pack = save(&|r| r.packs.packs[0].dates.from = "soon".into());
    assert!(pack.contains("is not a day"), "{pack}");
}
