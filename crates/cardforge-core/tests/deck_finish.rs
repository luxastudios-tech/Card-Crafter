//! "Finish my deck": suggestions keep to the deck rules, fill what the deck
//! lacks and come out the same every time.

use cardforge_core::decks::finish::{finish, for_project, FinishRequest};
use cardforge_core::decks::{self, DeckEntry};
use cardforge_core::project::Project;
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use std::collections::HashMap;

const FIRE: &str = "cf0de003-0000-4000-8000-000000000001";
const WATER: &str = "cf0de003-0000-4000-8000-000000000002";
const UNIT: &str = "cf0de006-0000-4000-8000-000000000001";
const SPELL: &str = "cf0de006-0000-4000-8000-000000000002";
const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";
const FIRE_DECK: &str = "cf0de00c-0000-4000-8000-000000000001";

fn project(with_decks: bool) -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Finish", "").unwrap();
    demo::add(&p).unwrap();
    if with_decks {
        decks::add_demo(&p).unwrap();
    }
    (d, p)
}

fn simple_rules(p: &Project, f: impl FnOnce(&mut DeckRules)) {
    let mut r = setup::get_rules(p.db()).unwrap();
    r.deck = DeckRules {
        min_size: 30,
        max_size: Some(30),
        max_copies: Some(3),
        ..Default::default()
    };
    f(&mut r.deck);
    setup::save_rules(p, &r).unwrap();
}

fn entry(id: &str, count: u32) -> DeckEntry {
    DeckEntry {
        card_id: id.into(),
        count,
    }
}

#[test]
fn a_leader_deck_is_finished_like_the_games_other_decks() {
    let (_d, p) = project(true);
    let whole = decks::get(p.db(), FIRE_DECK).unwrap();
    // Take most cards out of a demo deck and finish it again.
    let part: Vec<DeckEntry> = whole.cards.iter().take(6).cloned().collect();
    let kept: u32 = part.iter().map(|e| e.count).sum();
    let req = FinishRequest {
        cards: part.clone(),
        leader_id: whole.leader_id.clone(),
        deck_id: Some(whole.id.clone()),
        ..Default::default()
    };
    let plan = for_project(&p, &req).unwrap();
    assert!(plan.after.valid, "{:?}", plan.after.problems);
    assert_eq!(plan.after.size, plan.target);
    assert_eq!(plan.target, plan.after.min_size);
    assert!(plan.learned_from_decks > 5);
    let added: u32 = plan.adds.iter().map(|a| a.count).sum();
    assert_eq!(plan.size_before + added, plan.target);
    assert!(kept > 0 && added > 0);
    assert!(plan.adds.iter().all(|a| !a.reasons.is_empty()));

    // The card types come out about as the other decks have them.
    let state = State::load(&p.db().conn()).unwrap();
    let share = |cards: &[DeckEntry], ty: &str| {
        let n = |f: &dyn Fn(&str) -> bool| -> f64 {
            cards
                .iter()
                .filter(|e| f(&e.card_id))
                .map(|e| e.count as f64)
                .sum()
        };
        let is = |id: &str| {
            state
                .cards
                .iter()
                .any(|c| c.id == id && c.card_type_id == ty)
        };
        n(&is) / n(&|_| true)
    };
    let mut finished = part;
    for a in &plan.adds {
        finished.push(entry(&a.card_id, a.count));
    }
    let others: Vec<decks::Deck> = decks::list(p.db())
        .unwrap()
        .into_iter()
        .filter(|d| d.id != whole.id)
        .collect();
    for (t, _) in &state.card_types {
        let usual: f64 =
            others.iter().map(|d| share(&d.cards, &t.id)).sum::<f64>() / others.len() as f64;
        let got = share(&finished, &t.id);
        assert!(
            (usual - got).abs() < 0.2,
            "{}: usually {usual:.2}, got {got:.2}",
            t.name
        );
    }

    // The same request gives the same answer.
    let again = for_project(&p, &req).unwrap();
    assert_eq!(plan.adds, again.adds);
}

#[test]
fn rules_that_ask_for_cards_come_first_and_limits_hold() {
    let (_d, p) = project(false);
    simple_rules(&p, |d| {
        d.allowed_elements = vec![FIRE.into(), WATER.into()];
        d.custom = vec![
            DeckRule {
                name: "Spells".into(),
                filter: DeckCardFilter {
                    card_type_id: Some(SPELL.into()),
                    ..Default::default()
                },
                min: Some(12),
                ..Default::default()
            },
            DeckRule {
                name: "Units".into(),
                filter: DeckCardFilter {
                    card_type_id: Some(UNIT.into()),
                    ..Default::default()
                },
                max: Some(5),
                ..Default::default()
            },
        ];
    });
    let plan = for_project(
        &p,
        &FinishRequest {
            cards: vec![entry(EMBER_SCOUT, 2)],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(plan.after.valid, "{:?}", plan.after.problems);
    assert_eq!(plan.after.size, 30);
    assert_eq!(plan.learned_from_decks, 0);
    let rule = |n: &str| plan.after.rules.iter().find(|r| r.name == n).unwrap().count;
    assert!(rule("Spells") >= 12);
    assert!(rule("Units") <= 5);
    assert!(plan
        .adds
        .iter()
        .any(|a| a.reasons.iter().any(|r| r.contains("needs at least 12"))));
    // The deck was Fire, so it stays Fire.
    assert_eq!(plan.after.elements, [FIRE]);
    // Copies within the limit, which only Lands are free of in this game.
    let state = State::load(&p.db().conn()).unwrap();
    let ty = |id: &str| {
        let c = state.cards.iter().find(|c| c.id == id).unwrap();
        state.name_of(SetupKind::CardType, &c.card_type_id).unwrap()
    };
    for a in &plan.adds {
        assert!(a.count <= 3 || ty(&a.card_id) == "Land", "{a:?}");
    }
}

#[test]
fn excluded_and_locked_cards_stay_out_and_a_larger_size_can_be_asked_for() {
    let (_d, p) = project(false);
    simple_rules(&p, |d| {
        d.min_size = 10;
        d.max_size = Some(20);
    });
    let base = FinishRequest {
        cards: vec![entry(EMBER_SCOUT, 1)],
        target: Some(16),
        ..Default::default()
    };
    let first = for_project(&p, &base).unwrap();
    assert_eq!(first.after.size, 16);
    let skip = first.adds[0].card_id.clone();
    let without = for_project(
        &p,
        &FinishRequest {
            exclude: vec![skip.clone()],
            ..base.clone()
        },
    )
    .unwrap();
    assert!(without.adds.iter().all(|a| a.card_id != skip));
    assert_eq!(without.after.size, 16);
    // Never past the largest legal size.
    let capped = for_project(
        &p,
        &FinishRequest {
            target: Some(99),
            ..base.clone()
        },
    )
    .unwrap();
    assert_eq!((capped.target, capped.after.size), (20, 20));

    // A player's own cards: nothing beyond what they have, the deck's too.
    let state = State::load(&p.db().conn()).unwrap();
    let mut limits: HashMap<String, u32> = state.cards.iter().map(|c| (c.id.clone(), 0)).collect();
    limits.insert(EMBER_SCOUT.into(), 3);
    limits.insert(skip.clone(), 2);
    let own = finish(state, &base, &[], Some(&limits)).unwrap();
    let got: HashMap<&str, u32> = own
        .adds
        .iter()
        .map(|a| (a.card_id.as_str(), a.count))
        .collect();
    let expected = if skip == EMBER_SCOUT {
        HashMap::from([(EMBER_SCOUT, 1)])
    } else {
        HashMap::from([(EMBER_SCOUT, 2), (skip.as_str(), 2)])
    };
    assert_eq!(got, expected);
    assert!(!own.after.valid, "too few cards is still said");
}

#[test]
fn a_full_deck_needs_nothing_and_an_empty_one_starts_from_the_best_elements() {
    let (_d, p) = project(true);
    let whole = decks::get(p.db(), FIRE_DECK).unwrap();
    let done = for_project(
        &p,
        &FinishRequest {
            cards: whole.cards.clone(),
            leader_id: whole.leader_id.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(done.adds.is_empty() && done.after.valid);

    simple_rules(&p, |d| d.max_elements = Some(1));
    let new = for_project(&p, &FinishRequest::default()).unwrap();
    assert!(new.after.valid, "{:?}", new.after.problems);
    assert_eq!(new.after.size, 30);
    assert!(new.after.elements.len() <= 1);
}
