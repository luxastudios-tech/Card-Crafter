//! What players of a published game collect and earn: guaranteed pulls,
//! crafting and their match record.

use cardforge_core::crafting::{BreakDown, CraftAction};
use cardforge_core::decks::{self, DeckInput};
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::{Command, Seat, Viewer};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::packs::{self, PackCounters, TestCollection};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::model::{CardPack, CollectionMode, FoilKind, GameRules, SetupKind};
use cardforge_core::setup::progression::{CraftValue, PullGuarantee};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use cardforge_core::stats::Outcome;
use cardforge_core::CoreError;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

const COMMON: &str = "cf0de001-0000-4000-8000-000000000001";
const UNCOMMON: &str = "cf0de001-0000-4000-8000-000000000002";
const RARE: &str = "cf0de001-0000-4000-8000-000000000003";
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

fn promise(id: &str, rarity: &str, count: u32, every: u32) -> PullGuarantee {
    PullGuarantee {
        id: id.into(),
        rarity_ids: vec![rarity.into()],
        count,
        every,
    }
}

/// Packs on, one pack with a common, an uncommon and a rare card, all locked.
fn three_card_pack(p: &Project) -> [String; 3] {
    let ids = [
        id_of(p, "Ember Scout"),
        id_of(p, "Fireball"),
        id_of(p, "Stone Brute"),
    ];
    let cards = ids.to_vec();
    edit(p, move |r| {
        r.packs.enabled = true;
        r.packs.locked_cards = cards.clone();
        r.packs.packs = vec![CardPack {
            id: PACK.into(),
            name: "Booster".into(),
            cards_per_pack: 5,
            cards,
            rarity_weights: BTreeMap::from([(RARE.to_string(), 0)]),
            ..CardPack::default()
        }];
    });
    ids
}

#[test]
fn every_pack_keeps_its_promise_and_other_pulls_stay_the_same() {
    let (_d, p) = demo_project();
    let [common, _, rare] = three_card_pack(&p);
    let plain: Vec<_> = (0..40)
        .map(|s| packs::open(&state(&p), PACK, s).unwrap())
        .collect();
    // Weight 0: a rare never comes out by itself...
    assert!(plain.iter().all(|o| !o.contains(&rare)));
    edit(&p, |r| {
        r.packs.packs[0].guarantees = vec![promise("a", RARE, 1, 1), promise("b", COMMON, 2, 1)]
    });
    let s = state(&p);
    for (seed, before) in plain.iter().enumerate() {
        let got = packs::open(&s, PACK, seed as u64).unwrap();
        assert_eq!(got.len(), 5);
        // ...but its guarantee brings exactly one, and the second promise
        // does not push it out again.
        assert_eq!(got.iter().filter(|c| **c == rare).count(), 1);
        assert!(got.iter().filter(|c| **c == common).count() >= 2);
        // The rest of the pack is as it was: at most three cards changed.
        let changed = got.iter().zip(before).filter(|(a, b)| a != b).count();
        assert!((1..=3).contains(&changed), "{got:?} {before:?}");
        // Sealed and draft open the same pack.
        assert_eq!(
            packs::pull(&s, &s.rules.packs.packs[0], seed as u64).unwrap(),
            got
        );
    }
}

#[test]
fn a_promise_over_several_packs_counts_up_and_resets() {
    let (_d, p) = demo_project();
    let [_, _, rare] = three_card_pack(&p);
    edit(&p, |r| {
        r.packs.packs[0].guarantees = vec![promise("pity", RARE, 1, 4)]
    });
    let s = state(&p);
    let pack = &s.rules.packs.packs[0];
    let mut c = PackCounters::new();
    let hits: Vec<bool> = (0..12)
        .map(|n| {
            packs::pull_counting(&s, pack, n, &mut c)
                .unwrap()
                .contains(&rare)
        })
        .collect();
    let every_fourth: Vec<bool> = (1..=12).map(|n| n % 4 == 0).collect();
    assert_eq!(hits, every_fourth);

    // The pack test counts the same way and says how close it is.
    let mut coll = TestCollection::default();
    let st = packs::test_status(&s, &coll);
    assert_eq!((st.guarantees[0].since, st.guarantees[0].within), (0, 4));
    let o = packs::test_open(&s, &coll, PACK, 3).unwrap();
    assert_eq!(o.status.guarantees[0].within, 1);
    coll.guarantees = BTreeMap::from([(PACK.to_string(), BTreeMap::from([("pity".into(), 3)]))]);
    let o = packs::test_open(&s, &coll, PACK, 1).unwrap();
    assert!(o.cards.iter().any(|x| x.card_id == rare));
    assert_eq!(o.status.guarantees[0].within, 4);
}

#[test]
fn a_promise_that_cannot_be_kept_waits_instead_of_failing() {
    let (_d, p) = demo_project();
    let [_, _, rare] = three_card_pack(&p);
    edit(&p, |r| {
        r.packs.packs[0].cards.retain(|c| *c != rare);
        r.packs.packs[0].guarantees = vec![promise("pity", RARE, 1, 2)];
    });
    let s = state(&p);
    let mut c = PackCounters::new();
    for n in 0..5 {
        assert_eq!(
            packs::pull_counting(&s, &s.rules.packs.packs[0], n, &mut c)
                .unwrap()
                .len(),
            5
        );
    }
    assert_eq!(c["pity"], 2);
    // No duplicates: the promised card is a new one, or none.
    edit(&p, |r| {
        r.packs.packs[0].cards.push(rare.clone());
        r.packs.packs[0].no_duplicates = true;
        r.packs.packs[0].guarantees = vec![promise("two", RARE, 2, 1)];
    });
    let got = packs::open(&state(&p), PACK, 3).unwrap();
    assert_eq!(got.iter().filter(|x| **x == rare).count(), 1);
    assert_eq!(got.len(), 3);
}

#[test]
fn guarantees_and_crafting_are_checked_and_forget_deleted_rarities() {
    let (_d, p) = demo_project();
    three_card_pack(&p);
    let rules = setup::get_rules(p.db()).unwrap();
    let json = serde_json::to_string(&rules).unwrap();
    assert!(!json.contains("guarantees") && !json.contains("crafting"));
    let bad = |f: &dyn Fn(&mut GameRules)| {
        let mut x = rules.clone();
        f(&mut x);
        message(setup::save_rules(&p, &x))
    };
    assert!(
        bad(&|x| x.packs.packs[0].guarantees = vec![promise("a", RARE, 6, 1)]).contains("1 to 5")
    );
    assert!(
        bad(&|x| x.packs.packs[0].guarantees = vec![promise("a", RARE, 1, 0)])
            .contains("1 to 1000")
    );
    assert!(bad(&|x| {
        x.packs.packs[0].guarantees = vec![promise("a", RARE, 1, 1), promise("a", COMMON, 1, 1)]
    })
    .contains("own id"));
    assert!(bad(&|x| x.packs.packs[0].guarantees = vec![PullGuarantee {
        id: "a".into(),
        ..Default::default()
    }])
    .contains("at least one rarity"));
    assert!(bad(&|x| {
        x.packs.crafting.enabled = true;
        x.packs.crafting.name = " ".into();
    })
    .contains("needs a name"));
    assert!(bad(&|x| x.packs.crafting.other = CraftValue {
        gives: Some(50),
        costs: Some(40)
    })
    .contains("cannot give more"));

    edit(&p, |r| {
        r.packs.packs[0].guarantees = vec![promise("a", RARE, 1, 1)];
        r.packs.crafting.enabled = true;
        r.packs
            .crafting
            .rarities
            .insert(RARE.into(), CraftValue::default());
    });
    // Nothing uses the rarity but packs and crafting once the cards let go of it.
    p.db()
        .with_transaction(|tx| {
            tx.execute("DELETE FROM cards", [])?;
            Ok(())
        })
        .unwrap();
    edit(&p, |r| {
        r.packs.locked_cards.clear();
        r.packs.packs[0].cards.clear();
    });
    setup::delete_item(&p, SetupKind::Rarity, RARE, true).unwrap();
    let r = setup::get_rules(p.db()).unwrap();
    assert!(r.packs.packs[0].guarantees.is_empty());
    assert!(r.packs.packs[0].rarity_weights.is_empty());
    assert!(r.packs.crafting.rarities.is_empty());
    setup::save_rules(&p, &r).unwrap();
}

fn craft_game(p: &Project, mode: CollectionMode) -> [String; 3] {
    let ids = three_card_pack(p);
    edit(p, |r| {
        r.packs.collection = mode;
        r.deck.max_copies = Some(3);
        r.packs.foils = vec![FoilKind {
            id: "holo".into(),
            name: "Holo".into(),
            weight: 1,
            ..Default::default()
        }];
        let c = &mut r.packs.crafting;
        c.enabled = true;
        c.rarities.insert(
            COMMON.into(),
            CraftValue {
                gives: Some(5),
                costs: Some(40),
            },
        );
        c.rarities.insert(
            UNCOMMON.into(),
            CraftValue {
                gives: Some(20),
                costs: None,
            },
        );
        c.rarities.insert(
            RARE.into(),
            CraftValue {
                gives: None,
                costs: Some(100),
            },
        );
    });
    ids
}

fn down(card: &str, foil: Option<&str>, count: u32) -> CraftAction {
    CraftAction::BreakDown {
        items: vec![BreakDown {
            card_id: card.into(),
            foil: foil.map(Into::into),
            count,
        }],
    }
}

#[test]
fn spare_copies_become_material_that_makes_cards() {
    let (_d, p) = demo_project();
    let [common, uncommon, rare] = craft_game(&p, CollectionMode::Copies);
    let s = state(&p);
    let coll = TestCollection {
        cards: HashMap::from([(common.clone(), 7), (uncommon.clone(), 4)]),
        foils: HashMap::from([(common.clone(), BTreeMap::from([("holo".to_string(), 2)]))]),
        ..Default::default()
    };
    let st = packs::test_status(&s, &coll).crafting.unwrap();
    let of = |id: &str| st.cards.iter().find(|c| c.card_id == id).unwrap().clone();
    // Seven copies, three stay for a deck: four spare, at most two of them foil.
    let c = of(&common);
    assert_eq!(
        (c.gives, c.foil_gives, c.costs),
        (Some(5), Some(20), Some(40))
    );
    assert_eq!((c.spare, c.spare_foils["holo"], c.makeable), (4, 2, false));
    assert_eq!((of(&uncommon).spare, of(&uncommon).makeable), (1, false));
    assert_eq!((of(&rare).spare, of(&rare).makeable), (0, true));

    assert!(message(packs::test_craft(&s, &coll, &down(&common, None, 5))).contains("only 4"));
    assert!(
        message(packs::test_craft(&s, &coll, &down(&rare, None, 1))).contains("cannot be broken")
    );
    let make_rare = CraftAction::Make {
        card_id: rare.clone(),
    };
    assert!(message(packs::test_craft(&s, &coll, &make_rare)).contains("costs 100 Dust"));

    // One foil first, then every spare: foils are never taken along.
    let o = packs::test_craft(&s, &coll, &down(&common, Some("holo"), 1)).unwrap();
    assert_eq!(o.gained, 20);
    let coll = o.collection.unwrap();
    let o = packs::test_craft(&s, &coll, &CraftAction::AllSpares).unwrap();
    assert_eq!(o.gained, 3 * 5 + 20);
    let coll = o.collection.unwrap();
    assert_eq!(
        (coll.cards[&common], coll.cards[&uncommon], coll.dust),
        (3, 3, 55)
    );
    assert_eq!(coll.foils[&common]["holo"], 1);
    assert!(message(packs::test_craft(&s, &coll, &CraftAction::AllSpares)).contains("no spare"));

    let rich = TestCollection {
        dust: 130,
        ..coll.clone()
    };
    let o = packs::test_craft(&s, &rich, &make_rare).unwrap();
    assert_eq!((o.spent, o.collection.unwrap().dust), (100, 30));
    let c = CraftAction::Make { card_id: common };
    assert!(message(packs::test_craft(&s, &rich, &c)).contains("every copy"));
    let u = CraftAction::Make { card_id: uncommon };
    assert!(message(packs::test_craft(&s, &rich, &u)).contains("cannot be made"));
}

#[test]
fn unlock_games_keep_one_copy_and_games_without_crafting_refuse() {
    let (_d, p) = demo_project();
    let [common, _, rare] = craft_game(&p, CollectionMode::Unlock);
    let s = state(&p);
    let coll = TestCollection {
        cards: HashMap::from([(common.clone(), 3)]),
        dust: 200,
        ..Default::default()
    };
    let o = packs::test_craft(&s, &coll, &CraftAction::AllSpares).unwrap();
    assert_eq!(o.collection.unwrap().cards[&common], 1);
    let o = packs::test_craft(
        &s,
        &coll,
        &CraftAction::Make {
            card_id: rare.clone(),
        },
    )
    .unwrap();
    let own = o.status.cards.iter().find(|c| c.card_id == rare).unwrap();
    assert_eq!(own.allowed, None, "a made card is unlocked");
    // Breaking down needed copies is a choice of the game.
    edit(&p, |r| r.packs.crafting.any_copy = true);
    let o = packs::test_craft(&state(&p), &coll, &down(&common, None, 3)).unwrap();
    assert!(!o.collection.unwrap().cards.contains_key(&common));

    edit(&p, |r| r.packs.crafting.enabled = false);
    let s = state(&p);
    assert!(packs::test_status(&s, &coll).crafting.is_none());
    assert!(message(packs::test_craft(&s, &coll, &CraftAction::AllSpares)).contains("no crafting"));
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

#[test]
fn a_player_crafts_and_keeps_a_record_across_updates() {
    let (_d, mut author) = demo_project();
    let [common, ..] = craft_game(&author, CollectionMode::Copies);
    // Commons only, always foil, with a promise that needs counting.
    edit(&author, |r| {
        r.deck.max_copies = Some(4);
        r.packs.locked_cards = vec![common.clone()];
        let pk = &mut r.packs.packs[0];
        pk.cards = vec![common.clone()];
        pk.foil_chance = 100.0;
        pk.guarantees = vec![promise("pity", RARE, 1, 9)];
    });
    let key = PublisherKey::generate("Test Studio").unwrap();
    let v1 = publish(&mut author, &key, "1.0.0");
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&v1, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let scout = id_of(&project, "Ember Scout");

    // A deck showing a foil that is then broken down shows it no longer.
    lib.open_packs(&g.id, &project, PACK, 2).unwrap();
    let premade = lib.decks(&g.id, &project).unwrap()[0].deck.clone();
    let mut cards = premade.cards.clone();
    cards.retain(|c| c.card_id != scout);
    cards.push(cardforge_core::decks::DeckEntry {
        card_id: scout.clone(),
        count: 2,
    });
    let own = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                id: None,
                name: "My deck".into(),
                description: String::new(),
                cards,
                leader_id: premade.leader_id.clone(),
                kind: Default::default(),
                secondary_id: None,
                format_id: None,
                prints: Default::default(),
            },
        )
        .unwrap();
    lib.set_deck_prints(
        &g.id,
        &project,
        &own.deck.id,
        &scout,
        Some(&BTreeMap::from([("holo".to_string(), 1)])),
    )
    .unwrap();
    let o = lib
        .craft(&g.id, &project, &down(&scout, Some("holo"), 6))
        .unwrap();
    assert_eq!(o.gained, 6 * 20);
    assert_eq!(o.status.crafting.as_ref().unwrap().dust, 120);
    assert_eq!(o.status.guarantees[0].since, 2);
    let foils = |lib: &Library, project: &Project| {
        lib.decks(&g.id, project)
            .unwrap()
            .into_iter()
            .find(|d| d.deck.name == "My deck")
            .unwrap()
            .deck
            .prints
    };
    assert_eq!(foils(&lib, &project).len(), 1, "four foils are left");

    // The record: a win with my deck, a loss with the premade one.
    let mine = own.deck.card_ids();
    let theirs = premade.card_ids();
    let mut b = match_with(&project, 21, mine.clone(), theirs.clone());
    lib.match_ended(&g.id, &project, b.game()).unwrap();
    assert_eq!(lib.stats(&g.id, &project).unwrap().total.played(), 0);
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    for _ in 0..3 {
        lib.match_ended(&g.id, &project, b.game()).unwrap();
    }
    let st = lib.stats(&g.id, &project).unwrap();
    assert_eq!((st.total.won, st.total.played(), st.streak), (1, 1, 1));
    assert_eq!(st.first.won, 1);
    assert_eq!(st.decks[&own.deck.id].name, "My deck");
    assert_eq!(st.recent[0].opponent, "Robin");
    let mut b = match_with(&project, 22, theirs, mine);
    b.apply(0, Command::Concede, Viewer::Player(0)).unwrap();
    lib.match_ended(&g.id, &project, b.game()).unwrap();
    let st = lib.stats(&g.id, &project).unwrap();
    assert_eq!((st.total.lost, st.streak, st.best_streak), (1, 0, 1));
    assert_eq!(st.recent[0].outcome, Outcome::Lost);
    assert_eq!(st.decks[&format!("premade:{}", premade.name)].tally.lost, 1);

    // An update keeps the material, the counters and the record.
    drop(project);
    let v2 = publish(&mut author, &key, "1.0.1");
    lib.install(&v2, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let ps = lib.pack_status(&g.id, &project).unwrap();
    assert_eq!(ps.crafting.unwrap().dust, 120);
    assert_eq!(ps.guarantees[0].since, 2);
    assert_eq!(lib.stats(&g.id, &project).unwrap().total.played(), 2);

    lib.clear_stats(&g.id).unwrap();
    lib.match_ended(&g.id, &project, b.game()).unwrap();
    assert_eq!(lib.stats(&g.id, &project).unwrap().total.played(), 0);
}
