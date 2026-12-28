//! Cards that only come up during a match (tokens): kept out of decks and
//! the collection by their card type or by the card itself.

use cardforge_core::decks::{self, finish::for_project, finish::FinishRequest, DeckEntry};
use cardforge_core::project::Project;
use cardforge_core::setup::card_io::{self, CardImportOptions, ConflictPolicy};
use cardforge_core::setup::cards::{self, CardInput, CardQuery, CARD_KEPT_OUT_KEY};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use cardforge_core::{packs, CoreError};
use serde_json::{json, Value};
use std::collections::HashMap;

fn demo_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Five Realms", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    (dir, p)
}

fn state(p: &Project) -> State {
    State::load(&p.db().conn()).unwrap()
}

fn card(p: &Project, name: &str) -> Card {
    let found = state(p).cards.into_iter().find(|c| c.name == name);
    found.unwrap()
}

fn set_value(p: &Project, c: &Card, v: Value) -> Result<Card, CoreError> {
    let mut values = c.values.clone();
    values.insert(CARD_KEPT_OUT_KEY.into(), v);
    cards::save(
        p,
        CardInput {
            id: Some(c.id.clone()),
            card_type_id: c.card_type_id.clone(),
            name: c.name.clone(),
            values,
            ..serde_json::from_value(json!({
                "cardTypeId": c.card_type_id, "name": c.name, "values": {}
            }))
            .unwrap()
        },
    )
}

fn problems(p: &Project, id: &str) -> Vec<String> {
    let deck = [DeckEntry {
        card_id: id.into(),
        count: 1,
    }];
    let report = decks::check(&state(p), &deck, None);
    report.problems.into_iter().map(|x| x.message).collect()
}

const NOT_FOR_DECKS: &str = "not for decks, only during a match: Ember Scout";

#[test]
fn a_single_card_is_kept_out_of_decks_packs_and_the_collection() {
    let (_d, p) = demo_project();
    let scout = card(&p, "Ember Scout");
    let booster = CardPack {
        id: "0a000000-0000-4000-8000-000000000001".into(),
        name: "Booster".into(),
        cards_per_pack: 1,
        cards: vec![scout.id.clone(), card(&p, "Fireball").id],
        ..CardPack::default()
    };
    let holds = |s: &State| {
        packs::odds(s, &booster)
            .iter()
            .any(|(id, _)| *id == scout.id)
    };
    let owns = |s: &State| {
        packs::ownership(s, &HashMap::new(), &Default::default())
            .iter()
            .any(|o| o.card_id == scout.id)
    };
    assert!(holds(&state(&p)) && owns(&state(&p)));
    assert!(!problems(&p, &scout.id).iter().any(|m| m == NOT_FOR_DECKS));

    let saved = set_value(&p, &scout, json!(true)).unwrap();
    assert!(problems(&p, &scout.id).iter().any(|m| m == NOT_FOR_DECKS));
    assert!(!holds(&state(&p)) && !owns(&state(&p)));

    // "Finish my deck" does not suggest it.
    let deck = decks::list(p.db())
        .unwrap()
        .into_iter()
        .find(|d| d.cards.iter().any(|e| e.card_id == scout.id));
    let rest: Vec<DeckEntry> = deck.unwrap().cards.into_iter().take(1).collect();
    let req: FinishRequest = serde_json::from_value(json!({ "cards": rest })).unwrap();
    let plan = for_project(&p, &req).unwrap();
    assert!(!plan.adds.is_empty());
    assert!(plan.adds.iter().all(|a| a.card_id != scout.id));

    // Off is not stored, and anything else is refused.
    let off = set_value(&p, &saved, json!(false)).unwrap();
    assert!(!off.values.contains_key(CARD_KEPT_OUT_KEY));
    assert!(set_value(&p, &off, json!("yes")).is_err());
}

#[test]
fn a_card_type_keeps_all_its_cards_out() {
    let (_d, p) = demo_project();
    let scout = card(&p, "Ember Scout");
    let item = setup::get_item(&p.db().conn(), SetupKind::CardType, &scout.card_type_id).unwrap();
    let mut item = serde_json::to_value(item).unwrap();
    assert!(item["data"]["restrictions"].get("keptOut").is_none());
    item["data"]["restrictions"]["keptOut"] = json!(true);
    let input = json!({ "id": item["id"], "name": item["name"], "data": item["data"] });
    setup::save_item(
        &p,
        SetupKind::CardType,
        serde_json::from_value(input).unwrap(),
    )
    .unwrap();
    let s = state(&p);
    assert!(cards::kept_out(&s, &scout));
    assert!(!cards::kept_out(&s, &card(&p, "Fireball")));
    assert!(problems(&p, &scout.id).iter().any(|m| m == NOT_FOR_DECKS));
}

#[test]
fn the_setting_survives_export_and_import() {
    let (d, p) = demo_project();
    set_value(&p, &card(&p, "Ember Scout"), json!(true)).unwrap();
    let q = CardQuery::default();
    let (json_file, csv_file) = (d.path().join("c.json"), d.path().join("c.csv"));
    card_io::export_json(&p, &q, &json_file).unwrap();
    card_io::export_csv(&p, &q, &csv_file).unwrap();
    for file in [json_file, csv_file] {
        let r = card_io::import(
            &p,
            &file,
            CardImportOptions {
                commit: true,
                on_conflict: ConflictPolicy::Copy,
            },
        )
        .unwrap();
        assert!(r.committed && r.problems.is_empty(), "{r:?}");
    }
    let kept: Vec<Card> = (state(&p).cards.into_iter())
        .filter(|c| c.values.contains_key(CARD_KEPT_OUT_KEY))
        .collect();
    // The demo's Skeleton has it too.
    for name in ["Ember Scout", "Skeleton"] {
        let n = kept.iter().filter(|c| c.name.starts_with(name)).count();
        assert_eq!(n, 3, "{name}");
    }
    assert_eq!(kept.len(), 6);
}
