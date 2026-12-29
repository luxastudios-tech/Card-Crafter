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
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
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

// ------------------------------------------------------------ bulk artwork

use cardforge_core::setup::artwork::{self, ArtPick, ArtTarget};

fn card_named(p: &Project, name: &str) -> cardforge_core::setup::model::Card {
    let state = State::load(&p.db().conn()).unwrap();
    state.cards.iter().find(|c| c.name == name).unwrap().clone()
}

fn image_field(p: &Project, type_id: &str) -> String {
    let state = State::load(&p.db().conn()).unwrap();
    let ty = state.card_type(type_id).unwrap();
    ty.fields
        .iter()
        .find(|f| f.kind == cardforge_core::setup::model::FieldKind::Image)
        .unwrap()
        .id
        .clone()
}

#[test]
fn a_folder_lists_its_pictures_only() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("units")).unwrap();
    std::fs::write(d.path().join("Fireball.png"), png(1)).unwrap();
    std::fs::write(d.path().join("units").join("Ember Scout.png"), png(2)).unwrap();
    std::fs::write(d.path().join("notes.txt"), "hello").unwrap();
    std::fs::write(d.path().join("fake.png"), "not a picture").unwrap();
    let f = artwork::find_pictures(&[d.path().to_path_buf()]).unwrap();
    let names: Vec<_> = f.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Fireball", "Ember Scout"]);
    assert_eq!((f.others, f.cut_short), (2, false));
    assert!(artwork::preview(&f.files[0].path)
        .unwrap()
        .starts_with("data:image/png;base64,"));
    assert!(artwork::preview(&d.path().join("notes.txt")).is_err());
    assert!(artwork::find_pictures(&[d.path().join("gone")]).is_err());
}

#[test]
fn bulk_artwork_reaches_fronts_and_backs_and_can_be_put_back() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Art", "").unwrap();
    demo::add(&p).unwrap();
    let old = card_with_picture(&p, 9);
    let fire = card_named(&p, "Fireball");
    let field = image_field(&p, &fire.card_type_id);
    let mut values = fire.values.clone();
    values.insert("$back".into(), json!({ "mode": "info" }));
    cards::save(
        &p,
        CardInput::values_only(
            Some(fire.id.clone()),
            fire.card_type_id.clone(),
            fire.name.clone(),
            values,
        ),
    )
    .unwrap();
    let before = card_named(&p, "Fireball").values;

    let front = d.path().join("Fireball.png");
    let back = d.path().join("Fireball (back).png");
    std::fs::write(&front, png(1)).unwrap();
    std::fs::write(&back, png(2)).unwrap();
    let target = |back: bool, field: &str| ArtTarget {
        card_id: fire.id.clone(),
        field: field.into(),
        back,
    };
    let r = artwork::apply(
        &p,
        &[
            ArtPick {
                path: front.clone(),
                targets: vec![target(false, &field), target(false, "name")],
            },
            ArtPick {
                path: back,
                targets: vec![target(true, &field)],
            },
            ArtPick {
                path: d.path().join("gone.png"),
                targets: vec![target(false, &field)],
            },
        ],
    )
    .unwrap();
    assert_eq!((r.imported, r.reused, r.updated), (2, 0, 2));
    assert_eq!(r.problems.len(), 2, "{:?}", r.problems);
    let now = card_named(&p, "Fireball").values;
    assert_ne!(now[&field], json!(old.id));
    assert!(now["$back"]["values"][&field].is_string());

    // The same picture again changes nothing.
    let again = artwork::apply(
        &p,
        &[ArtPick {
            path: front,
            targets: vec![target(false, &field)],
        }],
    )
    .unwrap();
    assert_eq!((again.imported, again.reused, again.updated), (0, 1, 0));

    let undone = artwork::set_images(&p, &r.before).unwrap();
    assert_eq!(undone.updated, 2);
    let after = card_named(&p, "Fireball").values;
    assert_eq!(after[&field], before[&field]);
    assert!(after["$back"]["values"]
        .get(&field)
        .is_none_or(Value::is_null));
}

#[test]
fn a_touched_up_picture_is_a_new_file_that_remembers_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Touch up", "").unwrap();
    let art = import(&p, "hero.png", 1);
    assets::set_credit(&p, std::slice::from_ref(&art.id), &credit("Ana")).unwrap();
    let edits = json!({ "turns": 1 });
    let data = format!("data:image/png;base64,{}", b64(&png(2)));
    let new = assets::save_edited(&p, &art.id, "hero (edited).png", &data, edits.clone()).unwrap();
    let stored = assets::get(&p, &new.id).unwrap();
    assert_eq!(stored.edited.as_ref().unwrap().from, art.id);
    assert_eq!(stored.edited.unwrap().edits, edits);
    assert_eq!(stored.credit, Some(credit("Ana")));
    // The original is as it was.
    let old = assets::get(&p, &art.id).unwrap();
    assert_eq!((old.sha256, old.edited), (art.sha256, None));
    // The same result again is the same picture, and never rewrites the original.
    let again = assets::save_edited(&p, &art.id, "x.png", &data, json!({})).unwrap();
    assert_eq!(again.id, new.id);
    let same = format!("data:image/png;base64,{}", b64(&png(1)));
    assert_eq!(
        assets::save_edited(&p, &art.id, "x.png", &same, json!({}))
            .unwrap()
            .id,
        art.id
    );
    assert_eq!(assets::get(&p, &art.id).unwrap().edited, None);
    assert!(assets::save_edited(&p, &art.id, "x.png", "not base64!", json!({})).is_err());
    assert!(assets::save_edited(&p, &art.id, "x.png", &b64(b"hello"), json!({})).is_err());
}

#[test]
fn growing_boxes_are_checked() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Grow", "").unwrap();
    let save = |grow: Value| {
        setup::save_item(
            &p,
            SetupKind::Template,
            ItemInput {
                id: None,
                name: format!("T {grow}").chars().take(50).collect(),
                data: json!({ "components": [{ "id": "rules", "grow": grow }] }),
            },
        )
    };
    let saved = save(json!({ "direction": "up", "min": 40, "max": 300,
        "others": [{ "id": "art", "how": "shrink" }, { "id": "gone", "how": "move" }] }))
    .unwrap();
    assert_eq!(
        saved.data["components"][0]["grow"]["others"][0]["how"],
        "shrink"
    );
    assert!(save(json!({ "min": 300, "max": 40 })).is_err());
    assert!(save(json!({ "min": -1 })).is_err());
    assert!(save(json!({ "others": [{ "id": "art", "how": "explode" }] })).is_err());
}

#[test]
fn the_game_style_is_checked_and_its_colors_are_accepted_where_they_can_be_followed() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Style", "").unwrap();
    let font = match assets::import_bytes(
        &p,
        "Title.ttf",
        b"\x00\x01\x00\x00font",
        AssetKind::Fonts,
        ImportOptions::default(),
    )
    .unwrap()
    {
        ImportOutcome::Imported { asset } => asset.id,
        ImportOutcome::Duplicate { existing } => existing.id,
    };
    let rules = setup::snapshot(p.db()).unwrap().rules;
    let plain = serde_json::to_value(&rules).unwrap();
    assert!(plain.get("style").is_none());
    let save = |change: &dyn Fn(&mut Value)| {
        let mut v = plain.clone();
        change(&mut v);
        setup::save_rules(&p, &serde_json::from_value(v).unwrap())
    };
    let style = json!({
        "colors": [{ "id": "fire", "name": "Fire", "color": "#c0392b" }],
        "fonts": [{ "id": "titles", "name": "Titles", "assetId": font, "family": "serif" }]
    });
    save(&|v| {
        v["style"] = style.clone();
        v["table"] = json!({ "theme": { "matColor": "#c0392b@fire", "namedFont": "titles" } });
        v["frontEnd"] = json!({ "theme": { "accentColor": "#c0392b@fire" } });
    })
    .unwrap();
    // The font file is in use now.
    let state = State::load(&p.db().conn()).unwrap();
    assert!(cardforge_core::setup::refs::usages_of(
        &state,
        &cardforge_core::setup::refs::Target::Asset(font.clone())
    )
    .iter()
    .any(|u| u.detail.contains("Titles")));
    for bad in [
        json!({ "colors": [{ "id": "fire", "name": "Fire", "color": "red" }] }),
        json!({ "colors": [{ "id": "Fire!", "name": "Fire", "color": "#c0392b" }] }),
        json!({ "colors": [{ "id": "a", "name": "A", "color": "#c0392b" }, { "id": "a", "name": "B", "color": "#c0392b" }] }),
        json!({ "fonts": [{ "id": "a", "name": "A", "family": "comic" }] }),
    ] {
        assert!(save(&|v| v["style"] = bad.clone()).is_err(), "{bad}");
    }
    let template = |color: &str| {
        setup::save_item(
            &p,
            SetupKind::Template,
            ItemInput {
                id: None,
                name: format!("T {color}"),
                data: json!({ "components": [{ "id": "a", "fill": { "type": "fixed", "color": color }, "font": { "namedFont": "titles" } }] }),
            },
        )
    };
    template("#c0392b@fire").unwrap();
    assert!(template("#c0392b@").is_err());
    assert!(template("red@fire").is_err());
}

#[test]
fn curves_soft_edges_and_blending_are_checked_and_off_by_default() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Curves", "").unwrap();
    let n = std::cell::Cell::new(0);
    let save = |component: Value| {
        n.set(n.get() + 1);
        setup::save_item(
            &p,
            SetupKind::Template,
            ItemInput {
                id: None,
                name: format!("T{}", n.get()),
                data: json!({ "components": [component] }),
            },
        )
    };
    let saved =
        save(json!({ "id": "a", "font": { "curve": -90 }, "softEdge": 20, "blend": "soft-light" }))
            .unwrap();
    assert_eq!(saved.data["components"][0]["blend"], "soft-light");
    assert_eq!(saved.data["components"][0]["font"]["curve"], -90.0);
    for bad in [
        json!({ "id": "a", "font": { "curve": 200 } }),
        json!({ "id": "a", "softEdge": -1 }),
        json!({ "id": "a", "blend": "explode" }),
    ] {
        assert!(save(bad.clone()).is_err(), "{bad}");
    }
    let plain = save(json!({ "id": "a" })).unwrap();
    let c = &plain.data["components"][0];
    assert!(
        c.get("softEdge").is_none() && c.get("blend").is_none() && c["font"].get("curve").is_none()
    );
}

#[test]
fn the_rulebook_keeps_only_what_was_changed() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Book", "").unwrap();
    let mut rules = setup::snapshot(p.db()).unwrap().rules;
    assert!(!serde_json::to_string(&rules).unwrap().contains("rulebook"));
    rules.rulebook = serde_json::from_value(json!({
        "title": "The Book",
        "sections": [
            { "id": "own_1", "title": "Story", "text": "Long ago" },
            { "id": "goal", "part": "goal", "text": "", "basis": "abc-1", "hidden": true }
        ],
        "look": { "paper": "a5", "columns": 1, "accent": "#112233@gold" }
    }))
    .unwrap();
    setup::save_rules(&p, &rules).unwrap();
    let back = setup::snapshot(p.db()).unwrap().rules;
    assert_eq!(back.rulebook, rules.rulebook);
    // An emptied section stays empty instead of being written again.
    assert_eq!(back.rulebook.sections[1].text.as_deref(), Some(""));

    for bad in [
        json!({ "sections": [{ "id": "a", "text": "no title" }] }),
        json!({ "sections": [{ "id": "goal", "part": "goal" }, { "id": "goal", "part": "need" }] }),
        json!({ "look": { "paper": "napkin" } }),
        json!({ "look": { "columns": 3 } }),
        json!({ "look": { "accent": "red" } }),
    ] {
        let mut r = rules.clone();
        r.rulebook = serde_json::from_value(bad.clone()).unwrap();
        assert!(setup::save_rules(&p, &r).is_err(), "{bad}");
    }
}
