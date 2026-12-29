//! Sealed and draft: settings in the game rules, opening a sealed pool,
//! drafting against computer drafters, deck checks against the pool, rival
//! decks and matches, and events in CardForge Player.

use cardforge_core::decks::{self, DeckEntry, ProblemKind};
use cardforge_core::engine::ai::AiLevel;
use cardforge_core::engine::bench::Bench;
use cardforge_core::engine::Viewer;
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::limited::{self, LimitedMode, SEALED_RIVALS};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::model::{CardPack, GameRules, PackCount};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use cardforge_core::CoreError;
use std::collections::HashMap;

const PACK: &str = "6f0a4b1e-2f0e-4c39-9f6a-222222222222";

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

fn state(p: &Project) -> State {
    State::load(&p.db().conn()).unwrap()
}

fn demo_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Five Realms", "Five elements.").unwrap();
    demo::add(&project).unwrap();
    decks::add_demo(&project).unwrap();
    (dir, project)
}

/// Sealed (6 packs) and draft (4 seats, 3 rounds) from one pack of every
/// demo card, 5 cards a pack. Packs do not unlock cards.
fn enable_limited(p: &Project) -> GameRules {
    let all: Vec<String> = state(p).cards.into_iter().map(|c| c.id).collect();
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.packs = vec![CardPack {
        id: PACK.into(),
        name: "Booster".into(),
        cards_per_pack: 5,
        cards: all,
        ..CardPack::default()
    }];
    let l = &mut rules.packs.limited;
    l.sealed.enabled = true;
    l.sealed.packs = vec![PackCount {
        pack_id: PACK.into(),
        count: 6,
    }];
    l.draft.enabled = true;
    l.draft.seats = 4;
    l.draft.rounds = vec![PACK.into(); 3];
    l.deck.min_cards = Some(20);
    setup::save_rules(p, &rules).unwrap()
}

fn total(es: &[DeckEntry]) -> u32 {
    es.iter().map(|e| e.count).sum()
}

#[test]
fn limited_rules_are_saved_and_validated() {
    let (_d, p) = demo_project();
    let rules = setup::get_rules(p.db()).unwrap();
    // Untouched: nothing is written, so older rules stay the same.
    assert!(serde_json::to_value(&rules).unwrap().get("packs").is_none());
    let saved = enable_limited(&p);
    assert_eq!(setup::get_rules(p.db()).unwrap(), saved);
    assert!(
        !saved.packs.enabled,
        "sealed and draft work without unlocking"
    );

    let bad = |f: &dyn Fn(&mut GameRules)| {
        let mut x = saved.clone();
        f(&mut x);
        message(setup::save_rules(&p, &x).unwrap_err())
    };
    assert!(bad(&|x| x.packs.limited.sealed.packs.clear()).contains("choose the packs"));
    assert!(bad(&|x| x.packs.limited.sealed.packs[0].count = 31).contains("1 to 30"));
    assert!(
        bad(&|x| x.packs.limited.sealed.packs[0].pack_id = "nope".into())
            .contains("not in the game")
    );
    assert!(bad(&|x| x.packs.limited.draft.seats = 1).contains("2 to 8"));
    assert!(bad(&|x| x.packs.limited.draft.seats = 9).contains("2 to 8"));
    assert!(bad(&|x| x.packs.limited.draft.rounds = vec![PACK.into(); 7]).contains("at most 6"));
    assert!(bad(&|x| x.packs.limited.draft.rounds.clear()).contains("each round"));
    assert!(bad(&|x| {
        x.packs.limited.deck.min_cards = Some(30);
        x.packs.limited.deck.max_cards = Some(20);
    })
    .contains("fewest"));
}

#[test]
fn sealed_opens_the_same_packs_for_everyone_and_repeats_by_seed() {
    let (_d, p) = demo_project();
    enable_limited(&p);
    let s = state(&p);
    let ev = limited::start(&s, LimitedMode::Sealed, 42).unwrap();
    assert_eq!(ev.pool.len(), 30);
    assert_eq!(ev.rivals.len(), SEALED_RIVALS);
    assert!(ev.rivals.iter().all(|r| r.pool.len() == 30));
    assert!(ev.ready());
    assert_eq!(
        limited::start(&s, LimitedMode::Sealed, 42).unwrap().pool,
        ev.pool
    );
    assert_ne!(
        limited::start(&s, LimitedMode::Sealed, 43).unwrap().pool,
        ev.pool
    );
    // Picking is for drafts.
    let mut e = ev.clone();
    assert!(message(limited::pick(&s, &mut e, &ev.pool[0]).unwrap_err()).contains("not a draft"));
}

#[test]
fn a_draft_passes_packs_until_every_card_is_taken() {
    let (_d, p) = demo_project();
    enable_limited(&p);
    let s = state(&p);
    let mut ev = limited::start(&s, LimitedMode::Draft, 7).unwrap();
    assert!(!ev.ready());
    assert_eq!(ev.rivals.len(), 3);
    let v = limited::view(&s, &ev);
    let d = v.draft.as_ref().unwrap();
    assert_eq!((d.round, d.rounds, d.pick, d.pack.len()), (1, 3, 1, 5));
    assert!(d.pass_left);
    // Rivals' leanings are hidden until the draft is over.
    assert!(v.rivals.iter().all(|r| r.elements.is_empty()));

    // A card that is not in the player's pack is refused.
    let not_mine = s
        .cards
        .iter()
        .find(|c| !d.pack.contains(&c.id))
        .unwrap()
        .id
        .clone();
    assert!(
        message(limited::pick(&s, &mut ev, &not_mine).unwrap_err()).contains("not in your pack")
    );
    // A deck cannot be built yet.
    assert!(limited::set_deck(&s, &mut ev, vec![], None).is_err());

    let mut picks = 0;
    let mut saw_round_two = false;
    while !ev.ready() {
        let v = limited::view(&s, &ev);
        let d = v.draft.unwrap();
        if d.round == 2 {
            saw_round_two = true;
            assert!(!d.pass_left, "round 2 passes the other way");
        }
        limited::pick(&s, &mut ev, &d.pack[0]).unwrap();
        picks += 1;
    }
    assert!(saw_round_two);
    assert_eq!(picks, 15);
    assert_eq!(ev.pool.len(), 15);
    assert!(ev.rivals.iter().all(|r| r.pool.len() == 15));
    let v = limited::view(&s, &ev);
    assert!(v.draft.unwrap().done);
    assert!(v.rivals.iter().all(|r| !r.elements.is_empty()));
    let first = ev.pool[0].clone();
    assert!(message(limited::pick(&s, &mut ev, &first).unwrap_err()).contains("over"));

    // The same seed and the same picks give the same draft.
    let mut again = limited::start(&s, LimitedMode::Draft, 7).unwrap();
    while !again.ready() {
        let first = again.draft.as_ref().unwrap().packs[0][0].clone();
        limited::pick(&s, &mut again, &first).unwrap();
    }
    assert_eq!(again.rivals, ev.rivals);
}

#[test]
fn computer_drafters_stick_to_their_elements() {
    let (_d, p) = demo_project();
    enable_limited(&p);
    let s = state(&p);
    // Most of the rivals' late picks share their two elements (or have none).
    // One rival can be passed poor packs, so several drafts count together.
    let (mut on, mut late) = (0, 0);
    for seed in 90..100 {
        let mut ev = limited::start(&s, LimitedMode::Draft, seed).unwrap();
        while !ev.ready() {
            let first = ev.draft.as_ref().unwrap().packs[0][0].clone();
            limited::pick(&s, &mut ev, &first).unwrap();
        }
        let v = limited::view(&s, &ev);
        for (r, rv) in ev.rivals.iter().zip(&v.rivals) {
            late += r.pool[8..].len();
            on += (r.pool[8..].iter())
                .filter(|id| {
                    (limited::card_elements(&s, id).iter())
                        .all(|e| rv.elements.iter().any(|x| x == e))
                })
                .count();
        }
    }
    assert!(
        on * 2 >= late,
        "{on} of {late} late picks on their elements"
    );
}

#[test]
fn decks_are_checked_against_the_pool_and_free_cards() {
    let (_d, p) = demo_project();
    let mut rules = enable_limited(&p);
    // The demo game has a leader rule; this test is about the pool.
    rules.deck.leader = None;
    setup::save_rules(&p, &rules).unwrap();
    let s = state(&p);
    let ev = limited::start(&s, LimitedMode::Sealed, 5).unwrap();
    let mut counts: HashMap<String, u32> = HashMap::new();
    for id in &ev.pool {
        *counts.entry(id.clone()).or_default() += 1;
    }
    let all: Vec<DeckEntry> = counts
        .iter()
        .map(|(id, n)| DeckEntry {
            card_id: id.clone(),
            count: *n,
        })
        .collect();
    // Every opened card: 30 cards, copy limits do not apply.
    let r = limited::check_deck(&s, &ev.pool, &all, None);
    assert!(r.valid, "{:?}", r.problems);
    assert_eq!(r.min_size, 20);

    // One copy more than opened, and a card not opened at all.
    let mut more = all.clone();
    more[0].count += 1;
    let outside = s
        .cards
        .iter()
        .find(|c| !counts.contains_key(&c.id))
        .unwrap()
        .id
        .clone();
    more.push(DeckEntry {
        card_id: outside.clone(),
        count: 1,
    });
    let r = limited::check_deck(&s, &ev.pool, &more, None);
    assert!(!r.valid);
    assert_eq!(
        r.problems
            .iter()
            .filter(|x| x.kind == ProblemKind::Pool)
            .count(),
        2
    );

    // Too few cards breaks the event's size.
    let few = vec![all[0].clone()];
    assert!(limited::check_deck(&s, &ev.pool, &few, None)
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::TooFew));

    // A free card can be added as often as wanted.
    rules.packs.limited.deck.free_cards = vec![outside.clone()];
    setup::save_rules(&p, &rules).unwrap();
    let s = state(&p);
    let mut with_free = all.clone();
    with_free.push(DeckEntry {
        card_id: outside,
        count: 12,
    });
    let r = limited::check_deck(&s, &ev.pool, &with_free, None);
    assert!(r.valid, "{:?}", r.problems);

    // Keeping the game's copy limits brings them back.
    rules.packs.limited.deck.keep_copy_limits = true;
    rules.deck.max_copies = Some(1);
    setup::save_rules(&p, &rules).unwrap();
    let s = state(&p);
    if all.iter().any(|e| e.count > 1) {
        assert!(limited::check_deck(&s, &ev.pool, &all, None)
            .problems
            .iter()
            .any(|x| x.kind == ProblemKind::Copies));
    }
}

#[test]
fn rivals_build_valid_decks_and_matches_start() {
    let (_d, p) = demo_project();
    let mut rules = enable_limited(&p);
    // A free card that fits every deck: the cheapest element-less card, or any.
    let s = state(&p);
    rules.packs.limited.deck.free_cards = vec![s.cards[0].id.clone()];
    setup::save_rules(&p, &rules).unwrap();
    let s = state(&p);
    let mut ev = limited::start(&s, LimitedMode::Sealed, 11).unwrap();
    for r in &ev.rivals {
        // The demo's leader must match every card's elements, which a
        // 30-card pool rarely allows: the deck is still full, from the pool.
        let (deck, leader) = limited::auto_deck(&s, &r.pool);
        assert!(leader.is_some());
        assert_eq!(total(&deck), 20);
        let rep = limited::check_deck(&s, &r.pool, &deck, leader.as_deref());
        assert!(
            !rep.problems.iter().any(|x| matches!(
                x.kind,
                ProblemKind::Pool | ProblemKind::TooFew | ProblemKind::Leader
            )),
            "{}: {:?}",
            r.name,
            rep.problems
        );
    }
    // Without the leader rule, rivals' decks follow every rule.
    let mut plain = rules.clone();
    plain.deck.leader = None;
    setup::save_rules(&p, &plain).unwrap();
    let s2 = state(&p);
    for r in &ev.rivals {
        let (deck, leader) = limited::auto_deck(&s2, &r.pool);
        assert!(leader.is_none());
        assert_eq!(total(&deck), 20);
        let rep = limited::check_deck(&s2, &r.pool, &deck, None);
        assert!(rep.valid, "{}: {:?}", r.name, rep.problems);
    }
    setup::save_rules(&p, &rules).unwrap();
    // A broken deck cannot start a match.
    assert!(
        message(limited::match_setup(&s, &ev, 0, AiLevel::Normal, "Me").unwrap_err())
            .contains("your deck")
    );
    let (deck, leader) = limited::auto_deck(&s, &ev.pool);
    limited::set_deck(&s, &mut ev, deck, leader).unwrap();
    // Element rules can stand in the way (see above): leave them out here.
    let mut plain = rules.clone();
    plain.deck.leader = None;
    setup::save_rules(&p, &plain).unwrap();
    let s = state(&p);
    let (deck, leader) = limited::auto_deck(&s, &ev.pool);
    limited::set_deck(&s, &mut ev, deck, leader).unwrap();
    assert!(limited::view(&s, &ev).report.valid);
    assert!(limited::match_setup(&s, &ev, 9, AiLevel::Normal, "Me").is_err());
    let setup = limited::match_setup(&s, &ev, 1, AiLevel::Easy, "Me").unwrap();
    assert!(!setup.developer);
    assert_eq!(setup.decks[0].len(), 20);
    assert_eq!(setup.decks[1].len(), 20);
    assert_eq!(setup.seats[1].name, "Rival 2");
    assert_eq!(setup.seats[1].ai, Some(AiLevel::Easy));
    let bench = Bench::start(&p, &registry(&p), setup).unwrap();
    bench.view(Viewer::Player(0), None).unwrap();
}

#[test]
fn tidy_drops_cards_that_are_gone() {
    let (_d, p) = demo_project();
    enable_limited(&p);
    let s = state(&p);
    let mut ev = limited::start(&s, LimitedMode::Sealed, 3).unwrap();
    let gone = ev.pool[0].clone();
    let mut s2 = state(&p);
    s2.cards.retain(|c| c.id != gone);
    let n = limited::tidy(&s2, &mut ev);
    assert!(n >= 1);
    assert!(!ev.pool.contains(&gone));
}

#[test]
fn player_events_are_kept_by_card_key_and_played() {
    let (_dir, mut p) = demo_project();
    let mut rules = enable_limited(&p);
    rules.deck.leader = None;
    setup::save_rules(&p, &rules).unwrap();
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

    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    let project = lib.open(&g.id).unwrap();
    assert!(lib.limited_event(&g.id, &project).unwrap().is_none());
    assert!(lib.limited_pick(&g.id, &project, "x").is_err());

    // A draft, picked to the end through the library.
    let mut v = lib
        .limited_start(&g.id, &project, LimitedMode::Draft)
        .unwrap();
    while !v.ready {
        let first = v.draft.as_ref().unwrap().pack[0].clone();
        v = lib.limited_pick(&g.id, &project, &first).unwrap();
    }
    assert_eq!(v.pool.len(), 15);
    // Stored by key, read back by id.
    let stored =
        std::fs::read_to_string(data.path().join("limited").join(format!("{}.json", g.id)))
            .unwrap();
    assert!(!stored.contains(&v.pool[0]), "stored by card key, not id");
    let again = lib.limited_event(&g.id, &project).unwrap().unwrap();
    assert_eq!(again.pool, v.pool);

    // A built deck, then a match against a rival.
    let v = lib
        .limited_save_deck(&g.id, &project, vec![], None, true)
        .unwrap();
    assert_eq!(total(&v.deck), 15, "a draft of 15 cards fills what it can");
    assert!(v.leader_id.is_none());
    // 15 is below the event's 20: the match is refused until the deck is fixed.
    assert!(lib
        .limited_match_setup(&g.id, &project, 0, AiLevel::Normal, "Me")
        .is_err());

    // Sealed: 30 cards, enough for a full deck.
    lib.limited_start(&g.id, &project, LimitedMode::Sealed)
        .unwrap();
    let v = lib
        .limited_save_deck(&g.id, &project, vec![], None, true)
        .unwrap();
    assert!(v.report.valid, "{:?}", v.report.problems);
    let setup = lib
        .limited_match_setup(&g.id, &project, 0, AiLevel::Normal, "Me")
        .unwrap();
    Bench::start(&project, &registry(&project), setup).unwrap();

    lib.limited_end(&g.id).unwrap();
    assert!(lib.limited_event(&g.id, &project).unwrap().is_none());
}
