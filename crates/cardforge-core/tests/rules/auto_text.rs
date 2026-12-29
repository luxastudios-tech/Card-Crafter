//! Rules text written from a card's abilities: the setting on the card, the
//! texts stored for it, and what happens to both elsewhere.

use crate::world::World;
use cardforge_core::setup::auto_text::{self, NewText, CARD_AUTO_TEXT_KEY};
use cardforge_core::setup::card_io::{self, CardImportOptions, ConflictPolicy};
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::history;
use cardforge_core::setup::model::*;
use serde_json::{json, Value};

fn text(id: &str, back: bool, text: &str) -> NewText {
    NewText {
        id: id.into(),
        back,
        field: "rules".into(),
        text: text.into(),
    }
}

fn get(w: &World, id: &str) -> Card {
    cards::get(w.p.db(), id).unwrap()
}

fn auto() -> Value {
    json!({"field": "rules", "keywords": true})
}

fn two_sided(w: &World) -> String {
    w.card(
        &w.unit,
        "Moth",
        json!({"health": 1, "$autoText": auto(), "$back": {
            "mode": "face", "name": "Moon Moth",
            "values": {"health": 2, "$autoText": {"field": "rules"}}
        }}),
    )
}

#[test]
fn texts_are_stored_only_where_a_card_asks_for_them() {
    let w = World::new();
    let id = two_sided(&w);
    let plain = w.card(&w.unit, "Plain", json!({"health": 1, "rules": "Mine."}));
    let asked: Vec<String> = auto_text::cards(&w.p)
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(asked, vec![id.clone()]);

    // The card was saved a while ago, not within this second.
    w.p.db()
        .conn()
        .execute("UPDATE cards SET updated_at = '2026-01-01T00:00:00Z'", [])
        .unwrap();
    let before = history::list(w.p.db(), &id).unwrap().len();
    let all = [
        text(&id, false, "Front."),
        text(&id, true, "Back."),
        text(&plain, false, "Lost."),
    ];
    assert_eq!(auto_text::save(&w.p, &all).unwrap(), 1);
    let c = get(&w, &id);
    assert_eq!(c.values["rules"], json!("Front."));
    assert_eq!(c.values["$back"]["values"]["rules"], json!("Back."));
    assert_eq!(get(&w, &plain).values["rules"], json!("Mine."));
    assert_eq!(history::list(w.p.db(), &id).unwrap().len(), before);
    // The search finds the new words.
    let q = CardQuery {
        search: Some("Front".into()),
        ..Default::default()
    };
    assert_eq!(cards::list(w.p.db(), &q).unwrap().len(), 1);

    // The same again changes nothing; no abilities left empties the field.
    assert_eq!(auto_text::save(&w.p, &all).unwrap(), 0);
    assert_eq!(auto_text::save(&w.p, &[text(&id, false, "")]).unwrap(), 1);
    assert!(!get(&w, &id).values.contains_key("rules"));

    let long = "x".repeat(5001);
    assert!(auto_text::save(&w.p, &[text(&id, false, &long)]).is_err());
    let gone = auto_text::save(&w.p, &[text("no-such-card", false, "x")]).unwrap();
    assert_eq!(gone, 0);

    cards::trash(&w.p, &[id]).unwrap();
    assert!(auto_text::cards(&w.p).unwrap().is_empty());
}

#[test]
fn the_setting_must_name_a_long_text_field() {
    let w = World::new();
    // A field the type lacks, or of another kind: the card has no such text.
    for field in ["nope", "health"] {
        let id = w.card(
            &w.unit,
            field,
            json!({"health": 1, "$autoText": {"field": field}}),
        );
        assert!(
            !get(&w, &id).values.contains_key(CARD_AUTO_TEXT_KEY),
            "{field}"
        );
    }
    let bad = CardInput::values_only(
        None,
        w.unit.clone(),
        "Bad".into(),
        json!({"health": 1, "$autoText": {"fields": 1}})
            .as_object()
            .unwrap()
            .clone(),
    );
    let e = cards::save(&w.p, bad).unwrap_err().to_string();
    assert!(e.contains("text written from the abilities"), "{e}");
}

#[test]
fn copies_exports_and_imports_keep_the_setting() {
    let w = World::new();
    let id = two_sided(&w);
    let saved = get(&w, &id).values;
    let copy = cards::duplicate(&w.p, std::slice::from_ref(&id))
        .unwrap()
        .remove(0);
    assert_eq!(copy.values, saved);
    let q = CardQuery::default();
    for ext in ["json", "csv"] {
        let file = w._dir.path().join(format!("cards.{ext}"));
        if ext == "json" {
            card_io::export_json(&w.p, &q, &file).unwrap();
        } else {
            card_io::export_csv(&w.p, &q, &file).unwrap();
        }
        let opts = CardImportOptions {
            on_conflict: ConflictPolicy::Copy,
            commit: true,
        };
        let r = card_io::import(&w.p, &file, opts).unwrap();
        assert!(r.problems.is_empty(), "{ext}: {:?}", r.problems);
    }
    let all = cards::list(w.p.db(), &q).unwrap();
    let moths: Vec<_> = all.iter().filter(|c| c.name.starts_with("Moth")).collect();
    assert_eq!(moths.len(), 8);
    for c in moths {
        assert_eq!(c.values[CARD_AUTO_TEXT_KEY], auto(), "{}", c.name);
        assert_eq!(c.values["$back"], saved["$back"], "{}", c.name);
    }
}

#[test]
fn a_text_is_undone_together_with_the_change_that_made_it_so() {
    let w = World::new();
    let id = two_sided(&w);
    let front = |t: &str| {
        let save = || auto_text::save(&w.p, &[text(&id, false, t)]);
        w.p.db().follow(save).unwrap()
    };
    // With nothing to undo it is only stored.
    front("Old.");
    let c = get(&w, &id);
    let edit = |health: i64, name: &str| {
        let mut values = c.values.clone();
        values.insert("health".into(), json!(health));
        let input = CardInput {
            id: Some(id.clone()),
            card_type_id: c.card_type_id.clone(),
            name: name.into(),
            values,
            parked: None,
            template_id: None,
            layout: None,
        };
        let save = || cards::save(&w.p, input);
        w.p.db().record("Save card", "cards", save).unwrap();
    };
    edit(5, "Moth");
    edit(5, "Mothra");
    front("New.");
    assert_eq!(w.p.db().undo_state().unwrap().undo_steps, 2);

    w.p.db().undo(false).unwrap();
    let c = get(&w, &id);
    assert_eq!(
        (c.name.as_str(), &c.values["rules"]),
        ("Moth", &json!("Old."))
    );
    w.p.db().undo(true).unwrap();
    let c = get(&w, &id);
    assert_eq!(
        (c.name.as_str(), &c.values["rules"]),
        ("Mothra", &json!("New."))
    );
    // The earlier step was not lost.
    w.p.db().undo(false).unwrap();
    w.p.db().undo(false).unwrap();
    assert_eq!(get(&w, &id).values["health"], json!(1));
}
