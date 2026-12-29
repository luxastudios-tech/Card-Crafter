//! Card packs: settings in the game rules, opening packs, and what a player
//! of a published game may put in a deck.

use cardforge_core::decks::{self, DeckEntry, DeckInput, ProblemKind};
use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::{Command, Viewer};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::packs;
use cardforge_core::player::{Library, PackPayment};
use cardforge_core::project::Project;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::model::{
    CardPack, CollectionMode, Currency, FoilArea, FoilKind, GameRules, PackEarning, ShopDeck,
    ShopRules,
};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use cardforge_core::CoreError;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

const COMMON: &str = "cf0de001-0000-4000-8000-000000000001";
const UNCOMMON: &str = "cf0de001-0000-4000-8000-000000000002";
const RARE: &str = "cf0de001-0000-4000-8000-000000000003";
const PACK: &str = "6f0a4b1e-2f0e-4c39-9f6a-111111111111";

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn registry(p: &Project) -> Registry {
    extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    )
}

fn message(e: CoreError) -> String {
    match e {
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
    state(p)
        .cards
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
        .id
}

fn pack(cards: Vec<String>) -> CardPack {
    CardPack {
        id: PACK.into(),
        name: "Booster".into(),
        cards_per_pack: 5,
        cards,
        ..CardPack::default()
    }
}

/// Packs on: every card of the first premade deck is locked, and one pack
/// holds all of them.
fn enable_packs(p: &Project, mode: CollectionMode) -> Vec<String> {
    let deck = decks::list(p.db()).unwrap()[0].clone();
    let locked: Vec<String> = deck.cards.iter().map(|e| e.card_id.clone()).collect();
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.enabled = true;
    rules.packs.collection = mode;
    rules.packs.locked_cards = locked.clone();
    rules.packs.packs = vec![pack(locked.clone())];
    setup::save_rules(p, &rules).unwrap();
    locked
}

#[test]
fn pack_rules_are_saved_validated_and_default_to_off() {
    let (_d, p) = demo_project();
    let rules = setup::get_rules(p.db()).unwrap();
    assert!(!rules.packs.enabled);
    // Off: no "packs" key is written, so older rules files stay the same.
    assert!(serde_json::to_value(&rules).unwrap().get("packs").is_none());

    let card = id_of(&p, "Ember Scout");
    let mut r = rules.clone();
    r.packs.enabled = true;
    r.packs.locked_cards = vec![card.clone()];
    r.packs.packs = vec![pack(vec![card.clone()])];
    let saved = setup::save_rules(&p, &r).unwrap();
    assert_eq!(setup::get_rules(p.db()).unwrap(), saved);
    assert!(!saved.packs.unlocked_by_default(&card));
    assert!(saved.packs.unlocked_by_default(&id_of(&p, "Fireball")));

    let bad = |f: &dyn Fn(&mut GameRules)| {
        let mut x = r.clone();
        f(&mut x);
        message(setup::save_rules(&p, &x).unwrap_err())
    };
    assert!(bad(&|x| x.packs.packs[0].name = " ".into()).contains("name"));
    assert!(bad(&|x| x.packs.packs[0].cards_per_pack = 0).contains("1 to 30"));
    assert!(bad(&|x| x.packs.packs[0].look.color = "red".into()).contains("color"));
    assert!(bad(&|x| {
        let again = x.packs.packs[0].clone();
        x.packs.packs.push(again)
    })
    .contains("two card packs"));
    assert!(
        bad(&|x| x.packs.packs[0].look.image_asset_id = Some("missing".into())).contains("missing")
    );
}

#[test]
fn opening_follows_rarity_weights_and_duplicates() {
    let (_d, p) = demo_project();
    let common = id_of(&p, "Ember Scout");
    let uncommon = id_of(&p, "Fireball");
    let rare = id_of(&p, "Stone Brute");
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.enabled = true;
    let mut pk = pack(vec![common.clone(), uncommon.clone(), rare.clone()]);
    pk.rarity_weights = BTreeMap::from([
        (COMMON.to_string(), 0),
        (UNCOMMON.to_string(), 5),
        (RARE.to_string(), 5),
    ]);
    rules.packs.packs = vec![pk];
    setup::save_rules(&p, &rules).unwrap();
    let s = state(&p);

    // A weight of 0 never comes out; the same seed gives the same pack.
    for seed in 0..50 {
        let got = packs::open(&s, PACK, seed).unwrap();
        assert_eq!(got.len(), 5);
        assert!(!got.contains(&common));
        assert_eq!(got, packs::open(&s, PACK, seed).unwrap());
    }
    let odds: HashMap<String, u32> = packs::odds(&s, &s.rules.packs.packs[0])
        .into_iter()
        .collect();
    assert_eq!(odds[&common], 0);
    assert_eq!(odds[&rare], 5);

    // No duplicates: a pack stops when it runs out of different cards.
    rules.packs.packs[0].no_duplicates = true;
    setup::save_rules(&p, &rules).unwrap();
    let got = packs::open(&state(&p), PACK, 7).unwrap();
    assert_eq!(got.len(), 2);
    assert_ne!(got[0], got[1]);

    // Nothing to pull, an unknown pack, packs off.
    rules.packs.packs[0].cards = vec![common];
    setup::save_rules(&p, &rules).unwrap();
    assert!(message(packs::open(&state(&p), PACK, 1).unwrap_err()).contains("no cards"));
    assert!(packs::open(&state(&p), "nope", 1).is_err());
    rules.packs.enabled = false;
    setup::save_rules(&p, &rules).unwrap();
    assert!(message(packs::open(&state(&p), PACK, 1).unwrap_err()).contains("does not use"));
}

#[test]
fn deck_problems_name_locked_cards_and_missing_copies() {
    let (_d, p) = demo_project();
    let locked = enable_packs(&p, CollectionMode::Copies);
    let s = state(&p);
    let a = &locked[0];
    let deck = vec![DeckEntry {
        card_id: a.clone(),
        count: 3,
    }];
    let none = HashMap::new();
    let problems = packs::deck_problems(&s, &deck, None, &none);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].kind, ProblemKind::Locked);
    assert!(problems[0].message.contains("not unlocked"));

    let two = HashMap::from([(a.clone(), 2)]);
    let problems = packs::deck_problems(&s, &deck, None, &two);
    assert!(problems[0].message.contains("you own 2"));
    let three = HashMap::from([(a.clone(), 3)]);
    assert!(packs::deck_problems(&s, &deck, None, &three).is_empty());

    // Unlock mode: one pull is enough for any number of copies.
    enable_packs(&p, CollectionMode::Unlock);
    let s = state(&p);
    let one = HashMap::from([(a.clone(), 1)]);
    assert!(packs::deck_problems(&s, &deck, None, &one).is_empty());
    assert_eq!(packs::allowed_copies(&s.rules, a, 0), Some(0));
    assert_eq!(packs::allowed_copies(&s.rules, a, 1), None);
    // Cards nobody locked are always free.
    let free = id_of(&p, "Stone Brute");
    if !locked.contains(&free) {
        assert_eq!(packs::allowed_copies(&s.rules, &free, 0), None);
    }
}

struct Published {
    _author: tempfile::TempDir,
    author: Project,
    key: PublisherKey,
    file: PathBuf,
}

fn publish_with_packs(mode: CollectionMode) -> Published {
    let (dir, mut p) = demo_project();
    enable_packs(&p, mode);
    let key = PublisherKey::generate("Test Studio").unwrap();
    let mut req: PublishRequest = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    req.decks = decks::list(p.db())
        .unwrap()
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    let reg = registry(&p);
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut p, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;
    Published {
        _author: dir,
        author: p,
        key,
        file,
    }
}

#[test]
fn a_published_game_unlocks_cards_from_packs() {
    let pubd = publish_with_packs(CollectionMode::Unlock);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&pubd.file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();

    // The pack settings came along, with card ids of the installed game.
    let s = state(&project);
    assert!(s.rules.packs.enabled);
    let pk = &s.rules.packs.packs[0];
    assert!(!pk.cards.is_empty());
    assert!(pk
        .cards
        .iter()
        .all(|id| s.cards.iter().any(|c| &c.id == id)));
    assert_eq!(s.rules.packs.locked_cards.len(), pk.cards.len());

    // The premade deck made of locked cards cannot be used yet.
    let premade = lib.decks(&g.id, &project).unwrap()[0].deck.clone();
    let report = lib.check_deck(&g.id, &project, &premade.id).unwrap();
    assert!(!report.valid);
    assert!(report
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::Locked));
    let expanded: Vec<String> = premade
        .cards
        .iter()
        .flat_map(|e| std::iter::repeat_n(e.card_id.clone(), e.count as usize))
        .collect();
    let e = lib
        .check_match_decks(&g.id, &project, &[expanded.clone(), expanded.clone()], &[])
        .unwrap_err();
    assert!(message(e).contains("not unlocked"));

    let status = lib.pack_status(&g.id, &project).unwrap();
    assert!(status.enabled);
    assert_eq!(status.packs_opened, 0);
    assert!(status.cards.iter().any(|c| c.allowed == Some(0)));

    // Open packs until every locked card is unlocked.
    let mut first_new = 0;
    for i in 0..400 {
        let o = lib.open_pack(&g.id, &project, PACK).unwrap();
        assert_eq!(o.cards.len(), 5);
        if i == 0 {
            first_new = o.cards.iter().filter(|c| c.new).count();
        }
        if o.status.cards.iter().all(|c| c.allowed.is_none()) {
            break;
        }
    }
    assert!(first_new >= 1);
    let status = lib.pack_status(&g.id, &project).unwrap();
    assert!(status.cards.iter().all(|c| c.allowed.is_none()));
    assert!(lib.check_deck(&g.id, &project, &premade.id).unwrap().valid);
    lib.check_match_decks(&g.id, &project, &[expanded.clone(), expanded], &[])
        .unwrap();

    // The collection is the player's: it survives an update of the game.
    drop(project);
    let mut author = pubd.author;
    let mut req: PublishRequest = publish::defaults(&author).unwrap().request;
    req.version = "1.0.1".into();
    req.deck_mode = DeckMode::Builder;
    req.decks = decks::list(author.db())
        .unwrap()
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    let reg = registry(&author);
    publish::player_terms::save(&author, "Be kind to each other.").unwrap();
    let v2 = publish::publish(&mut author, &reg, &sandbox(), &pubd.key, &req, None)
        .unwrap()
        .path;
    lib.install(&v2, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let after = lib.pack_status(&g.id, &project).unwrap();
    assert_eq!(after.packs_opened, status.packs_opened);
    assert!(after.cards.iter().all(|c| c.allowed.is_none()));
}

#[test]
fn up_to_five_packs_open_at_once() {
    let pubd = publish_with_packs(CollectionMode::Copies);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&pubd.file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let o = lib.open_packs(&g.id, &project, PACK, 5).unwrap();
    assert_eq!(o.packs.len(), 5);
    assert!(o.packs.iter().all(|p| p.len() == 5));
    assert_eq!(o.cards.len(), 25);
    assert_eq!(o.status.packs_opened, 5);
    // A card pulled twice in one go is new only the first time.
    let mut seen = std::collections::HashSet::new();
    for c in &o.cards {
        assert_eq!(c.new, seen.insert(c.card_id.clone()));
    }
    let total: u32 = o.status.cards.iter().map(|c| c.pulled).sum();
    assert_eq!(total, 25);
    assert!(message(lib.open_packs(&g.id, &project, PACK, 6).unwrap_err()).contains("1 to 5"));
    assert!(lib.open_packs(&g.id, &project, PACK, 0).is_err());
    assert_eq!(lib.pack_status(&g.id, &project).unwrap().packs_opened, 5);
}

#[test]
fn copies_mode_counts_each_pull() {
    let pubd = publish_with_packs(CollectionMode::Copies);
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&pubd.file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    let o = lib.open_pack(&g.id, &project, PACK).unwrap();
    let first = &o.cards[0];
    let owned = o
        .status
        .cards
        .iter()
        .find(|c| c.card_id == first.card_id)
        .unwrap();
    assert_eq!(owned.allowed, Some(owned.pulled));
    assert!(owned.pulled >= 1);

    // A deck may hold what was pulled, and no more.
    let save = |n: u32| {
        let d = lib
            .save_deck(
                &g.id,
                &project,
                DeckInput {
                    format_id: None,
                    secondary_id: None,
                    kind: Default::default(),
                    id: None,
                    name: format!("Deck {n}"),
                    description: String::new(),
                    cards: vec![DeckEntry {
                        card_id: first.card_id.clone(),
                        count: n,
                    }],
                    leader_id: None,
                    prints: Default::default(),
                },
            )
            .unwrap();
        lib.check_deck(&g.id, &project, &d.deck.id).unwrap()
    };
    let r = save(owned.pulled);
    assert!(!r.problems.iter().any(|x| x.kind == ProblemKind::Locked));
    let r = save(owned.pulled + 1);
    assert!(r
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::Locked && x.message.contains("you own")));

    // "Finish my deck" keeps to the player's own copies too.
    let plan = lib
        .finish_deck(&g.id, &project, &Default::default())
        .unwrap();
    let status = lib.pack_status(&g.id, &project).unwrap();
    assert!(!plan.adds.is_empty());
    for a in &plan.adds {
        let c = status.cards.iter().find(|c| c.card_id == a.card_id);
        let most = c.unwrap().allowed.unwrap_or(u32::MAX);
        assert!(a.count <= most, "{} of {most}", a.count);
    }
    assert!(!plan
        .after
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::Locked));
}

/// Publish with packs earned by playing: 2 to start, 2 per win, 1 per
/// loss, from turn 3 on.
fn publish_earning() -> Published {
    let (dir, mut p) = demo_project();
    enable_packs(&p, CollectionMode::Unlock);
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.earning = PackEarning {
        enabled: true,
        starting_packs: 2,
        per_win: 2,
        per_loss: 1,
        min_turns: 3,
        ..Default::default()
    };
    setup::save_rules(&p, &rules).unwrap();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let mut req: PublishRequest = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    let reg = registry(&p);
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut p, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;
    Published {
        _author: dir,
        author: p,
        key,
        file,
    }
}

fn some_deck(p: &Project) -> Vec<String> {
    let s = state(p);
    s.cards.iter().take(20).map(|c| c.id.clone()).collect()
}

fn table(p: &Project, seed: u64) -> Bench {
    let d = some_deck(p);
    Bench::start(
        p,
        &registry(p),
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![d.clone(), d],
            seed: Some(seed),
            first_player: Some(0),
            developer: false,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap()
}

#[test]
fn packs_can_be_earned_by_playing() {
    let pubd = publish_earning();
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&pubd.file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();

    // A new player gets the starting packs and can open only those.
    let st = lib.pack_status(&g.id, &project).unwrap();
    assert_eq!(st.packs_to_open, Some(2));
    assert!(
        message(lib.open_packs(&g.id, &project, PACK, 3).unwrap_err()).contains("only 2 packs")
    );
    let o = lib.open_packs(&g.id, &project, PACK, 2).unwrap();
    assert_eq!(o.status.packs_to_open, Some(0));
    assert!(message(lib.open_pack(&g.id, &project, PACK).unwrap_err()).contains("no packs to open"));

    // An unfinished match earns nothing.
    let mut b = table(&project, 11);
    assert_eq!(lib.reward_match(&g.id, &project, b.game()).unwrap(), None);

    // Conceding at once earns nothing (the match must reach turn 3).
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    let r = lib
        .reward_match(&g.id, &project, b.game())
        .unwrap()
        .unwrap();
    assert!(r.won);
    assert_eq!(r.packs, 0);
    assert!(r.note.unwrap().contains("turn 3"));

    // A win that lasts long enough: 2 packs, once, even after a restart.
    let mut b = table(&project, 12);
    for _ in 0..3 {
        let p = b.game().state().active_player;
        b.apply(p, Command::EndTurn, Viewer::Player(p)).unwrap();
    }
    assert!(b.game().state().turn >= 3);
    b.apply(1, Command::Concede, Viewer::Player(0)).unwrap();
    let r = lib
        .reward_match(&g.id, &project, b.game())
        .unwrap()
        .unwrap();
    assert_eq!((r.packs, r.won, r.packs_to_open), (2, true, 2));
    let again = lib
        .reward_match(&g.id, &project, b.game())
        .unwrap()
        .unwrap();
    assert_eq!(again.packs_to_open, 2, "a match pays out once");

    // A loss earns the loss reward.
    let mut b = table(&project, 13);
    for _ in 0..3 {
        let p = b.game().state().active_player;
        b.apply(p, Command::EndTurn, Viewer::Player(p)).unwrap();
    }
    let p = b.game().state().active_player;
    b.apply(0, Command::Concede, Viewer::Player(p)).unwrap();
    let r = lib
        .reward_match(&g.id, &project, b.game())
        .unwrap()
        .unwrap();
    assert_eq!((r.packs, r.won, r.packs_to_open), (1, false, 3));
    assert_eq!(
        lib.pack_status(&g.id, &project).unwrap().packs_to_open,
        Some(3)
    );
    lib.open_packs(&g.id, &project, PACK, 3).unwrap();
    assert_eq!(
        lib.pack_status(&g.id, &project).unwrap().packs_to_open,
        Some(0)
    );
    let _ = &pubd.author;
}

#[test]
fn earning_settings_are_validated_and_free_games_ignore_rewards() {
    let (_d, p) = demo_project();
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.enabled = true;
    rules.packs.earning.enabled = true;
    rules.packs.earning.per_win = 10_001;
    assert!(message(setup::save_rules(&p, &rules).unwrap_err()).contains("0 to 10000"));
    rules.packs.earning = PackEarning::default();
    setup::save_rules(&p, &rules).unwrap();
    let json = serde_json::to_string(&setup::get_rules(p.db()).unwrap()).unwrap();
    assert!(!json.contains("earning"), "nothing is written when off");
}

#[test]
fn the_pack_test_opens_into_a_pretend_collection() {
    let (_d, p) = demo_project();
    let locked = enable_packs(&p, CollectionMode::Copies);
    let s = state(&p);
    let rules_before = setup::get_rules(p.db()).unwrap();

    // A new player: the locked cards are not usable yet, the rest are.
    let fresh = packs::TestCollection::default();
    let st = packs::test_status(&s, &fresh);
    assert!(st.enabled);
    assert_eq!(st.packs_opened, 0);
    for c in &st.cards {
        let want = if locked.contains(&c.card_id) {
            Some(0)
        } else {
            None
        };
        assert_eq!(c.allowed, want, "card {}", c.card_id);
    }

    // Opening adds copies to the collection that was passed in.
    let o = packs::test_open(&s, &fresh, PACK, 2).unwrap();
    assert_eq!(o.packs.len(), 2);
    assert_eq!(o.cards.len(), o.packs.iter().map(Vec::len).sum::<usize>());
    assert_eq!(o.status.packs_opened, 2);
    assert!(o.cards.iter().all(|c| locked.contains(&c.card_id)));
    let first = &o.cards[0];
    assert!(first.new);
    assert_eq!(first.pulled, 1);
    let owned = o
        .status
        .cards
        .iter()
        .find(|c| c.card_id == first.card_id)
        .unwrap();
    assert!(owned.allowed.unwrap() >= 1);

    // Carrying the collection forward: a card already owned is not new.
    let carried = packs::TestCollection {
        cards: HashMap::from([(locked[0].clone(), 4)]),
        packs_opened: 7,
        ..Default::default()
    };
    let o = packs::test_open(&s, &carried, PACK, 5).unwrap();
    assert_eq!(o.status.packs_opened, 12);
    for c in o.cards.iter().filter(|c| c.card_id == locked[0]) {
        assert!(!c.new);
        assert!(c.pulled > 4);
    }

    // Same limits as the Player, and nothing is written to the project.
    assert!(packs::test_open(&s, &fresh, PACK, 0).is_err());
    assert!(packs::test_open(&s, &fresh, PACK, 6).is_err());
    assert_eq!(setup::get_rules(p.db()).unwrap(), rules_before);
}

fn foil(id: &str, area: FoilArea, weight: u32) -> FoilKind {
    FoilKind {
        id: id.into(),
        name: id.to_uppercase(),
        area,
        weight,
        ..Default::default()
    }
}

#[test]
fn foils_come_out_by_chance_and_kind_and_are_kept_apart() {
    let (_d, p) = demo_project();
    let locked = enable_packs(&p, CollectionMode::Copies);
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.foils = vec![
        foil("art", FoilArea::Art, 1),
        foil("full", FoilArea::Full, 1),
        foil("frame", FoilArea::Frame, 0),
    ];
    // Every card is a foil, and only Art or Full can come out.
    rules.packs.packs[0].foil_chance = 100.0;
    rules.packs.packs[0].foil_kinds = vec!["art".into(), "full".into(), "frame".into()];
    setup::save_rules(&p, &rules).unwrap();
    let s = state(&p);
    let pack = &s.rules.packs.packs[0];

    // Foils use their own stream: the same seed pulls the same cards.
    let plain = packs::pull(&s, pack, 42).unwrap();
    let shine = packs::roll_foils(&s.rules.packs, pack, plain.len(), 42);
    assert_eq!(packs::pull(&s, pack, 42).unwrap(), plain);
    assert_eq!(
        packs::roll_foils(&s.rules.packs, pack, plain.len(), 42),
        shine
    );
    assert!(shine
        .iter()
        .all(|f| matches!(f.as_deref(), Some("art") | Some("full"))));

    // A 0% chance never gives a foil.
    let mut none = pack.clone();
    none.foil_chance = 0.0;
    assert!(packs::roll_foils(&s.rules.packs, &none, 5, 42)
        .iter()
        .all(Option::is_none));
    // About the chance asked for.
    let mut some = pack.clone();
    some.foil_chance = 25.0;
    let rolled: Vec<Option<String>> = (0..200)
        .flat_map(|seed| packs::roll_foils(&s.rules.packs, &some, 5, seed))
        .collect();
    let n = rolled.iter().filter(|f| f.is_some()).count();
    assert!((150..350).contains(&n), "{n} of 1000");

    // The pretend collection keeps foils apart from the card count.
    let o = packs::test_open(&s, &packs::TestCollection::default(), PACK, 2).unwrap();
    assert!(o.cards.iter().all(|c| c.foil.is_some()));
    let first = &o.cards[0];
    let owned = o
        .status
        .cards
        .iter()
        .find(|c| c.card_id == first.card_id)
        .unwrap();
    assert_eq!(
        owned.foils.values().sum::<u32>(),
        owned.pulled,
        "every copy is a foil"
    );
    assert!(locked.contains(&first.card_id));

    // Bad foil settings are refused.
    let bad = |f: &dyn Fn(&mut GameRules)| {
        let mut x = rules.clone();
        f(&mut x);
        setup::save_rules(&p, &x).is_err()
    };
    assert!(bad(&|r| r.packs.packs[0].foil_chance = 101.0));
    assert!(bad(&|r| r.packs.packs[0].foil_kinds = vec!["gone".into()]));
    assert!(bad(&|r| r.packs.foils[0].look.colors = vec![]));
    assert!(bad(&|r| r.packs.foils[1].id = "art".into()));
    assert!(bad(&|r| r.packs.foils[0].look.intensity = 2.0));
}

#[test]
fn a_published_game_keeps_foil_copies_for_the_player() {
    let (_dir, mut p) = demo_project();
    enable_packs(&p, CollectionMode::Copies);
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.foils = vec![foil("holo", FoilArea::Full, 1)];
    rules.packs.packs[0].foil_chance = 100.0;
    setup::save_rules(&p, &rules).unwrap();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let mut req: PublishRequest = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    let reg = registry(&p);
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut p, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    assert_eq!(state(&project).rules.packs.foils.len(), 1);
    let o = lib.open_pack(&g.id, &project, PACK).unwrap();
    assert!(o.cards.iter().all(|c| c.foil.as_deref() == Some("holo")));
    let status = lib.pack_status(&g.id, &project).unwrap();
    let foils: u32 = status
        .cards
        .iter()
        .map(|c| c.foils.get("holo").copied().unwrap_or(0))
        .sum();
    assert_eq!(foils, 5, "five foil copies kept");
    // Stored by card key, so they survive a restart.
    drop(project);
    let project = lib.open(&g.id).unwrap();
    let again = lib.pack_status(&g.id, &project).unwrap();
    assert_eq!(again.cards, status.cards);

    // A deck of the player's can show an owned foil for a card.
    let foil_card = o.cards[0].card_id.clone();
    let other = state(&project)
        .cards
        .iter()
        .find(|c| c.id != foil_card && !o.cards.iter().any(|x| x.card_id == c.id))
        .unwrap()
        .id
        .clone();
    let deck = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                id: None,
                name: "Shiny".into(),
                cards: vec![
                    DeckEntry {
                        card_id: foil_card.clone(),
                        count: 1,
                    },
                    DeckEntry {
                        card_id: other.clone(),
                        count: 1,
                    },
                ],
                ..Default::default()
            },
        )
        .unwrap();
    // Shown without asking; the player can turn it off, and back on.
    let pick = BTreeMap::from([("holo".to_string(), 1)]);
    assert_eq!(deck.deck.prints.get(&foil_card), Some(&pick));
    assert!(deck.chosen_prints.is_empty());
    let none = BTreeMap::new();
    let set = |deck_id: &str, card: &str, p: Option<&BTreeMap<String, u32>>| {
        lib.set_deck_prints(&g.id, &project, deck_id, card, p)
    };
    let plain = set(&deck.deck.id, &foil_card, Some(&none)).unwrap();
    assert!(plain.deck.prints.is_empty());
    assert_eq!(plain.chosen_prints, vec![foil_card.clone()]);
    set(&deck.deck.id, &foil_card, Some(&pick)).unwrap();
    let kept = lib.decks(&g.id, &project).unwrap();
    let kept = kept.iter().find(|d| d.deck.id == deck.deck.id).unwrap();
    assert_eq!(kept.deck.prints.get(&foil_card), Some(&pick));
    let auto = set(&deck.deck.id, &foil_card, None).unwrap();
    assert!(auto.chosen_prints.is_empty());
    // Not a foil they own, more than the deck has, or not a deck of theirs.
    assert!(set(&deck.deck.id, &other, Some(&pick)).is_err());
    let two = BTreeMap::from([("holo".to_string(), 99)]);
    assert!(set(&deck.deck.id, &foil_card, Some(&two)).is_err());
    assert!(set("not-a-deck", &foil_card, Some(&pick)).is_err());
    set(&deck.deck.id, &foil_card, Some(&pick)).unwrap();
    // Taking the card out of the deck forgets its foil.
    let saved = lib
        .save_deck(
            &g.id,
            &project,
            DeckInput {
                id: Some(deck.deck.id.clone()),
                name: "Shiny".into(),
                cards: vec![DeckEntry {
                    card_id: other.clone(),
                    count: 1,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    assert!(saved.deck.prints.is_empty());
    assert!(saved.chosen_prints.is_empty());
}

/// Play a match on the table that lasts until turn 3, and end it with
/// Player 1 winning or losing.
fn finish_match(project: &Project, seed: u64, win: bool) -> Bench {
    let mut b = table(project, seed);
    for _ in 0..3 {
        let p = b.game().state().active_player;
        b.apply(p, Command::EndTurn, Viewer::Player(p)).unwrap();
    }
    let p = b.game().state().active_player;
    b.apply(if win { 1 } else { 0 }, Command::Concede, Viewer::Player(p))
        .unwrap();
    b
}

#[test]
fn the_shop_sells_packs_and_premade_decks_for_a_currency_earned_by_playing() {
    let (dir, mut p) = demo_project();
    enable_packs(&p, CollectionMode::Copies);
    let all_decks = decks::list(p.db()).unwrap();
    assert!(all_decks.len() >= 2);
    let sold = all_decks[1].clone();
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.earning = PackEarning {
        enabled: true,
        starting_packs: 2,
        per_win: 2,
        min_turns: 3,
        name: "Tokens".into(),
        ..Default::default()
    };
    rules.packs.packs[0].point_cost = Some(2);
    rules.packs.packs[0].price = Some(40);
    rules.packs.shop = ShopRules {
        enabled: true,
        currency: Currency {
            name: "Gold".into(),
            icon: "G".into(),
            starting: 50,
            per_win: 30,
            per_loss: 5,
            per_match: 5,
            min_turns: 3,
            icon_asset_id: None,
        },
        decks: vec![ShopDeck {
            deck_id: sold.id.clone(),
            price: 50,
            currency: String::new(),
            ..Default::default()
        }],
    };
    setup::save_rules(&p, &rules).unwrap();
    // A pack can't cost 0 points, and the shop's deck must be published.
    let mut bad = rules.clone();
    bad.packs.packs[0].point_cost = Some(0);
    assert!(setup::save_rules(&p, &bad).is_err());
    let key = PublisherKey::generate("Test Studio").unwrap();
    let mut req: PublishRequest = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    let reg = registry(&p);
    for d in [&all_decks[0].id, &sold.id] {
        if !req.decks.contains(d) {
            req.decks.push(d.clone());
        }
    }
    let mut without = req.clone();
    without.decks.retain(|d| d != &sold.id);
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let err = publish::publish(&mut p, &reg, &sandbox(), &key, &without, None).unwrap_err();
    assert!(message(err).contains("not one of the premade decks"));
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut p, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;
    let _keep = dir;

    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();

    // A new player: starting points and money; the sold deck is hidden.
    let st = lib.pack_status(&g.id, &project).unwrap();
    assert_eq!((st.packs_to_open, st.currency), (Some(2), Some(50)));
    assert!(st.bought_decks.is_empty());
    assert_eq!(st.shop_decks.len(), 1);
    assert_eq!(
        (
            st.shop_decks[0].name.as_str(),
            st.shop_decks[0].price,
            st.shop_decks[0].bought
        ),
        (sold.name.as_str(), 50, false)
    );
    let names = |lib: &Library| -> Vec<String> {
        lib.decks(&g.id, &project)
            .unwrap()
            .into_iter()
            .filter(|d| d.premade)
            .map(|d| d.deck.name)
            .collect()
    };
    assert!(!names(&lib).contains(&sold.name));
    let installed_sold = decks::list(project.db())
        .unwrap()
        .into_iter()
        .find(|d| d.name == sold.name)
        .unwrap()
        .id;
    let shop = setup::get_rules(project.db()).unwrap().packs.shop;
    assert_eq!(
        shop.decks[0].deck_id, installed_sold,
        "the shop names the installed deck"
    );

    // The pack costs 2 points, or 40 Gold.
    let o = lib.open_packs(&g.id, &project, PACK, 1).unwrap();
    assert_eq!(o.status.packs_to_open, Some(0));
    assert!(
        message(lib.open_packs(&g.id, &project, PACK, 1).unwrap_err()).contains("costs 2 Tokens")
    );
    let o = lib
        .open_packs_paying(&g.id, &project, PACK, 1, PackPayment::Currency)
        .unwrap();
    assert_eq!(o.status.currency, Some(10));
    assert!(message(
        lib.open_packs_paying(&g.id, &project, PACK, 1, PackPayment::Currency)
            .unwrap_err()
    )
    .contains("costs 40 Gold"));

    // Matches earn both: a win 2 points and 30 + 5 Gold, a loss 5 + 5 Gold.
    let b = finish_match(&project, 21, true);
    let r = lib
        .reward_match(&g.id, &project, b.game())
        .unwrap()
        .unwrap();
    assert_eq!((r.packs, r.currency, r.currency_total), (2, 35, Some(45)));
    let again = lib
        .reward_match(&g.id, &project, b.game())
        .unwrap()
        .unwrap();
    assert_eq!(again.currency_total, Some(45), "a match pays out once");
    assert!(
        message(lib.buy_deck(&g.id, &project, &installed_sold).unwrap_err())
            .contains("costs 50 Gold")
    );
    let b = finish_match(&project, 22, false);
    let r = lib
        .reward_match(&g.id, &project, b.game())
        .unwrap()
        .unwrap();
    assert_eq!((r.packs, r.currency, r.currency_total), (0, 10, Some(55)));

    // Buying the deck: it shows among the player's decks, with its cards.
    let other = decks::list(project.db())
        .unwrap()
        .into_iter()
        .find(|d| d.name != sold.name)
        .unwrap()
        .id;
    assert!(message(lib.buy_deck(&g.id, &project, &other).unwrap_err()).contains("not for sale"));
    let before = lib.pulled(&g.id, &project).unwrap();
    let bought = lib.buy_deck(&g.id, &project, &installed_sold).unwrap();
    assert_eq!(bought.status.currency, Some(5));
    assert_eq!(bought.status.bought_decks, vec![installed_sold.clone()]);
    assert!(bought.status.shop_decks[0].bought);
    assert!(names(&lib).contains(&sold.name));
    let after = lib.pulled(&g.id, &project).unwrap();
    let deck = decks::get(project.db(), &installed_sold).unwrap();
    for e in &deck.cards {
        assert_eq!(
            after.get(&e.card_id).copied().unwrap_or(0),
            before.get(&e.card_id).copied().unwrap_or(0) + e.count
        );
    }
    assert_eq!(
        bought.cards.len(),
        deck.cards.len()
            + usize::from(
                deck.leader_id
                    .as_ref()
                    .is_some_and(|l| !deck.cards.iter().any(|e| &e.card_id == l))
            )
    );
    assert!(
        message(lib.buy_deck(&g.id, &project, &installed_sold).unwrap_err())
            .contains("already have")
    );
}
