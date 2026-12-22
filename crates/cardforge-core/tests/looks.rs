//! Card looks and printing: artist credits, the frame library, repeated
//! symbols, and the files the UI hands over for writing.

use base64::Engine;
use cardforge_core::assets::{self, AssetCredit, AssetKind, ImportOptions, ImportOutcome};
use cardforge_core::extensions;
use cardforge_core::frames::{self, FrameField};
use cardforge_core::project::Project;
use cardforge_core::publish::key::KeyStore;
use cardforge_core::publish::{self, game};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo, ItemInput};
use cardforge_core::{exports, CoreError};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

fn png(tag: u8) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.push(tag);
    v
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

fn import(p: &Project, name: &str, tag: u8) -> assets::Asset {
    match assets::import_bytes(
        p,
        name,
        &png(tag),
        AssetKind::Artwork,
        ImportOptions::default(),
    )
    .unwrap()
    {
        ImportOutcome::Imported { asset } => asset,
        ImportOutcome::Duplicate { existing } => existing,
    }
}

fn credit(artist: &str) -> AssetCredit {
    AssetCredit {
        artist: artist.into(),
        source: "https://example.com/art".into(),
        license: "CC BY 4.0".into(),
    }
}

/// Give a demo card a picture; returns the picture.
fn card_with_picture(p: &Project, tag: u8) -> assets::Asset {
    let art = import(p, "hero.png", tag);
    let state = State::load(&p.db().conn()).unwrap();
    let card = state.cards.iter().find(|c| c.name == "Fireball").unwrap();
    let field = state
        .card_type(&card.card_type_id)
        .unwrap()
        .fields
        .iter()
        .find(|f| serde_json::to_value(f).unwrap()["kind"] == "image")
        .unwrap()
        .id
        .clone();
    let mut values = card.values.clone();
    values.insert(field, json!(art.id));
    cards::save(
        p,
        CardInput {
            id: Some(card.id.clone()),
            card_type_id: card.card_type_id.clone(),
            name: card.name.clone(),
            values,
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    art
}

#[test]
fn credits_are_cleaned_saved_and_cleared() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Credits", "").unwrap();
    let a = import(&p, "a.png", 1);
    let b = import(&p, "b.png", 2);
    assert_eq!(assets::get(&p, &a.id).unwrap().credit, None);

    let ids = [a.id.clone(), b.id.clone()];
    assets::set_credit(&p, &ids, &credit("  Mira Vale ")).unwrap();
    let got = assets::get(&p, &b.id).unwrap().credit.unwrap();
    assert_eq!(got.artist, "Mira Vale");
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.artists[&a.id], "Mira Vale");

    // Too long, or several lines, is refused and changes nothing.
    assert!(assets::set_credit(&p, &ids, &credit(&"x".repeat(101))).is_err());
    assert!(assets::set_credit(&p, &ids, &credit("two\nlines")).is_err());
    // One unknown asset refuses the whole change.
    let bad = [a.id.clone(), "nope".to_string()];
    assert!(assets::set_credit(&p, &bad, &credit("Other")).is_err());
    assert_eq!(
        assets::get(&p, &a.id).unwrap().credit.unwrap().artist,
        "Mira Vale"
    );

    // An empty credit clears it.
    assets::set_credit(&p, &ids, &AssetCredit::default()).unwrap();
    assert_eq!(assets::get(&p, &a.id).unwrap().credit, None);
    assert!(setup::snapshot(p.db()).unwrap().artists.is_empty());

    // Names that would leave the project stay inside it.
    let odd = import(&p, "../../escape.png", 3);
    assert!(odd.relative_path.starts_with("assets/artwork/"));
}

#[test]
fn credits_travel_with_a_published_game() {
    let d = tempfile::tempdir().unwrap();
    let mut p = Project::create(d.path(), "Five Realms", "").unwrap();
    demo::add(&p).unwrap();
    let art = card_with_picture(&p, 7);
    assets::set_credit(&p, std::slice::from_ref(&art.id), &credit("Mira Vale")).unwrap();

    let sandbox = Sandbox::new(Limits::default()).unwrap();
    let registry = extensions::discover(&[], &sandbox);
    let key = KeyStore::new(&d.path().join("config"))
        .create("Test Studio")
        .unwrap();
    let mut req = publish::defaults(&p).unwrap().request;
    req.decks.clear();
    req.deck_mode = game::DeckMode::Builder;
    let out = publish::publish(&mut p, &registry, &sandbox, &key, &req, None).unwrap();

    let target = tempfile::tempdir().unwrap();
    let g = game::read(&out.path).unwrap();
    let installed = publish::install_game(&g, target.path(), &sandbox).unwrap();
    let credited: Vec<_> = assets::list(&installed.project)
        .unwrap()
        .into_iter()
        .filter_map(|a| a.credit)
        .collect();
    assert_eq!(credited, vec![credit("Mira Vale")]);
    assert_eq!(
        setup::snapshot(installed.project.db())
            .unwrap()
            .artists
            .len(),
        1
    );
}

fn frame_layout(image: &str) -> Value {
    json!({
        "width": 750, "height": 1050,
        "components": [
            { "id": "bg", "name": "Background", "kind": "image", "imageAssetId": image, "w": 750, "h": 1050 },
            { "id": "level", "name": "Level", "kind": "symbols", "field": "level", "shape": "star",
              "symbols": { "max": 12, "gap": 0.1 } }
        ]
    })
}

#[test]
fn a_frame_saved_in_one_project_works_in_another() {
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("Frames");
    let a = Project::create(&d.path().join("a"), "First", "").unwrap();
    let b = Project::create(&d.path().join("b"), "Second", "").unwrap();
    let art = import(&a, "border.png", 9);
    assets::set_credit(&a, std::slice::from_ref(&art.id), &credit("Mira Vale")).unwrap();
    let fields = vec![FrameField {
        id: "level".into(),
        label: "Level".into(),
        kind: "number".into(),
    }];
    assert!(frames::list(&lib).unwrap().frames.is_empty());

    let file = frames::save(
        &lib,
        &a,
        " Gold / border ",
        frame_layout(&art.id),
        fields.clone(),
    )
    .unwrap();
    // A second frame of the same name never replaces the first.
    let second = frames::save(
        &lib,
        &a,
        "Gold / border",
        frame_layout(&art.id),
        fields.clone(),
    )
    .unwrap();
    assert_ne!(file, second);

    let list = frames::list(&lib).unwrap();
    assert_eq!(list.frames.len(), 2);
    assert_eq!(list.frames[0].name, "Gold / border");
    assert_eq!(list.frames[0].fields, fields);
    assert!(list.frames[0].images[&art.id].starts_with("data:image/png;base64,"));

    let data = frames::bring_in(&lib, &b, &file).unwrap();
    let new = data["components"][0]["imageAssetId"].as_str().unwrap();
    assert_ne!(new, art.id);
    let imported = assets::get(&b, new).unwrap();
    assert_eq!(imported.original_filename, "border.png");
    assert_eq!(imported.credit.unwrap().artist, "Mira Vale");
    // Using it again reuses the picture, and it saves as a template.
    frames::bring_in(&lib, &b, &file).unwrap();
    assert_eq!(assets::list(&b).unwrap().len(), 1);
    setup::save_item(
        &b,
        SetupKind::Template,
        ItemInput {
            id: None,
            name: "From frame".into(),
            data,
        },
    )
    .unwrap();

    frames::rename(&lib, &second, "Silver").unwrap();
    let kept = frames::remove(&lib, &file).unwrap();
    assert!(kept.is_file());
    let list = frames::list(&lib).unwrap();
    assert_eq!(
        list.frames.iter().map(|f| &f.name).collect::<Vec<_>>(),
        ["Silver"]
    );
}

#[test]
fn damaged_or_foreign_frame_files_are_reported_not_used() {
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("Frames");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("broken.cfframe"), "{ nope").unwrap();
    std::fs::write(
        lib.join("later.cfframe"),
        json!({ "format": "cardforge.frame", "formatVersion": 99, "name": "x", "data": {} })
            .to_string(),
    )
    .unwrap();
    std::fs::write(lib.join("notes.txt"), "hello").unwrap();
    let list = frames::list(&lib).unwrap();
    assert!(list.frames.is_empty());
    assert_eq!(list.problems.len(), 2);
    let p = Project::create(d.path(), "P", "").unwrap();
    for file in ["../p.cfframe", "/etc/passwd", "notes.txt", ""] {
        assert!(frames::bring_in(&lib, &p, file).is_err(), "{file}");
        assert!(frames::remove(&lib, file).is_err(), "{file}");
    }
}

#[test]
fn symbols_are_checked_and_old_templates_save_back_unchanged() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Symbols", "").unwrap();
    let save = |symbols: Value| {
        setup::save_item(
            &p,
            SetupKind::Template,
            ItemInput {
                id: None,
                name: format!("T {symbols}").chars().take(50).collect(),
                data: json!({ "components": [{ "id": "s", "kind": "symbols", "field": "level", "symbols": symbols }] }),
            },
        )
    };
    save(json!({ "max": 5, "empty": { "type": "fixed", "color": "#cccccc" } })).unwrap();
    assert!(save(json!({ "max": 0 })).is_err());
    assert!(save(json!({ "max": 31 })).is_err());
    assert!(save(json!({ "gap": -1 })).is_err());

    let plain = setup::save_item(
        &p,
        SetupKind::Template,
        ItemInput {
            id: None,
            name: "Plain".into(),
            data: json!({ "components": [{ "id": "a" }] }),
        },
    )
    .unwrap();
    assert!(plain.data["components"][0].get("symbols").is_none());
}

#[test]
fn exported_files_are_checked_and_never_replaced_by_accident() {
    let d = tempfile::tempdir().unwrap();
    let write = |name: &str, bytes: &[u8], over: bool| {
        exports::write_file(&d.path().join(name), &b64(bytes), over)
    };
    write("deck.json", b"{\"a\":1}", false).unwrap();
    assert!(matches!(
        write("deck.json", b"{}", false),
        Err(CoreError::AlreadyExists(_))
    ));
    write("deck.json", b"{}", true).unwrap();
    write("sheet.pdf", b"%PDF-1.4 rest", false).unwrap();
    write("page.html", b"<!doctype html>", false).unwrap();
    write("sheet.jpg", &[0xFF, 0xD8, 0xFF, 0xE0], false).unwrap();
    for (name, bytes) in [
        ("a.pdf", &b"no"[..]),
        ("a.json", b"{"),
        ("a.exe", b"MZ"),
        ("noext", b"x"),
        ("a.png", b"%PDF-"),
    ] {
        assert!(write(name, bytes, true).is_err(), "{name}");
        assert!(!Path::new(&d.path().join(name)).exists());
    }
}

#[test]
fn printed_slips_are_remembered_per_card() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Slips", "").unwrap();
    assert!(exports::printed_slips(&p).unwrap().is_empty());
    let one = |k: &str, v: &str| BTreeMap::from([(k.to_string(), v.to_string())]);
    exports::mark_printed(&p, one("a", "1")).unwrap();
    exports::mark_printed(&p, one("b", "2")).unwrap();
    exports::mark_printed(&p, one("a", "3")).unwrap();
    let all = exports::printed_slips(&p).unwrap();
    assert_eq!((all["a"].as_str(), all["b"].as_str()), ("3", "2"));
}
