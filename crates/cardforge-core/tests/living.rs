//! Living cards: artwork layers are checked, kept in use, and travel with
//! the card.

use cardforge_core::assets::{self, AssetKind, ImportOutcome};
use cardforge_core::project::Project;
use cardforge_core::setup::card_io::{self, CardImportOptions, ConflictPolicy};
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::living::CARD_LIVING_KEY;
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, demo};
use serde_json::{json, Value};

fn png(tag: u8) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    v.extend([tag; 32]);
    v
}

fn add(p: &Project, dir: &std::path::Path, name: &str, tag: u8) -> String {
    let file = dir.join(name);
    std::fs::write(&file, png(tag)).unwrap();
    match assets::import(p, &file, AssetKind::Artwork, Default::default()).unwrap() {
        ImportOutcome::Imported { asset } => asset.id,
        ImportOutcome::Duplicate { existing } => existing.id,
    }
}

fn setup_project(dir: &std::path::Path, name: &str) -> Project {
    let p = Project::create(dir, name, "").unwrap();
    demo::add(&p).unwrap();
    p
}

fn first(p: &Project) -> (Card, String) {
    let types = setup::snapshot(p.db()).unwrap().card_types;
    for c in cards::list(p.db(), &CardQuery::default()).unwrap() {
        let ty = types.iter().find(|t| t.id == c.card_type_id).unwrap();
        let fields = ty.data["fields"].as_array().unwrap();
        if let Some(f) = fields.iter().find(|f| f["kind"] == "image") {
            return (c.clone(), f["id"].as_str().unwrap().to_string());
        }
    }
    panic!("no card with a picture field");
}

fn save(p: &Project, c: &Card, key: &str, v: Value) -> Result<Card, String> {
    let mut values = c.values.clone();
    values.insert(key.into(), v);
    cards::save(
        p,
        CardInput {
            id: Some(c.id.clone()),
            card_type_id: c.card_type_id.clone(),
            name: c.name.clone(),
            values,
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .map_err(|e| e.to_string())
}

#[test]
fn layers_are_checked_and_their_pictures_stay() {
    let d = tempfile::tempdir().unwrap();
    let p = setup_project(d.path(), "Living");
    let a = add(&p, d.path(), "hero.png", 10);
    let (card, field) = first(&p);
    let living = |layers: Value| json!({ &field: { "move": 20.0, "layers": layers } });
    let one = json!({ "assetId": a, "move": -60.0 });

    let saved = save(&p, &card, CARD_LIVING_KEY, living(json!([one]))).unwrap();
    assert_eq!(saved.values[CARD_LIVING_KEY], living(json!([one])));
    assert!(
        assets::remove(&p, &a, true).is_err(),
        "the picture is in use"
    );

    for wrong in [
        json!([one, one, one, one]),
        json!([{ "assetId": a, "move": 101.0 }]),
        json!([{ "assetId": "11111111-1111-4111-8111-111111111111", "move": 1.0 }]),
    ] {
        save(&p, &card, CARD_LIVING_KEY, living(wrong)).unwrap_err();
    }
    // Nothing to move, or a field that is not there: no setting at all.
    for none in [
        living(json!([])),
        json!({ "gone": { "move": 0.0, "layers": [one] } }),
    ] {
        let c = save(&p, &card, CARD_LIVING_KEY, none).unwrap();
        assert!(!c.values.contains_key(CARD_LIVING_KEY));
    }
    // A version and the back side can have layers of their own.
    let version = json!([{ "id": "full", "name": "Full art", "values": { CARD_LIVING_KEY: living(json!([one])) } }]);
    let c = save(&p, &card, "$versions", version).unwrap();
    assert_eq!(
        c.values["$versions"][0]["values"][CARD_LIVING_KEY],
        living(json!([one]))
    );
    let back = json!({ "mode": "info", "values": { CARD_LIVING_KEY: living(json!([one])) } });
    let c = save(&p, &card, "$back", back).unwrap();
    assert_eq!(
        c.values["$back"]["values"][CARD_LIVING_KEY],
        living(json!([one]))
    );
    assert!(assets::remove(&p, &a, true).is_err(), "still in use");
}

#[test]
fn layers_travel_in_card_files() {
    let d = tempfile::tempdir().unwrap();
    let p = setup_project(d.path(), "From");
    let a = add(&p, d.path(), "hero.png", 10);
    let (card, field) = first(&p);
    let living =
        |id: &str| json!({ &field: { "move": 0.0, "layers": [{ "assetId": id, "move": 50.0 }] } });
    let card = save(&p, &card, CARD_LIVING_KEY, living(&a)).unwrap();
    let back = json!({ "mode": "info", "values": { CARD_LIVING_KEY: living(&a) } });
    let card = save(&p, &card, "$back", back).unwrap();

    let q = setup_project(d.path(), "To");
    let b = add(&q, d.path(), "hero.png", 10);
    assert_ne!(a, b);
    let empty = setup_project(d.path(), "Without");
    for ext in ["json", "csv"] {
        let file = d.path().join(format!("cards.{ext}"));
        let only = CardQuery {
            ids: vec![card.id.clone()],
            ..Default::default()
        };
        match ext {
            "json" => card_io::export_json(&p, &only, &file),
            _ => card_io::export_csv(&p, &only, &file),
        }
        .unwrap();
        let options = CardImportOptions {
            on_conflict: ConflictPolicy::Replace,
            commit: true,
        };
        let find = |p: &Project| {
            cards::list(p.db(), &CardQuery::default())
                .unwrap()
                .into_iter()
                .find(|c| c.name == card.name)
                .unwrap()
        };
        card_io::import(&q, &file, options).unwrap();
        let there = find(&q);
        assert_eq!(there.values[CARD_LIVING_KEY], living(&b), "{ext}");
        assert_eq!(
            there.values["$back"]["values"][CARD_LIVING_KEY],
            living(&b),
            "{ext}"
        );

        let r = card_io::import(&empty, &file, options).unwrap();
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("living artwork layer")),
            "{ext}: {:?}",
            r.warnings
        );
        assert!(!find(&empty).values.contains_key(CARD_LIVING_KEY));
    }
}
