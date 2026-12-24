//! Card management: type changes, search, filters, sorting, bulk operations,
//! trash, and JSON/CSV import and export.

use cardforge_core::assets;
use cardforge_core::project::Project;
use cardforge_core::setup::card_io::{self, CardImportOptions, ConflictPolicy};
use cardforge_core::setup::cards::{
    self, BulkEdit, BulkOp, CardInput, CardQuery, FieldFilter, FilterOp, SortSpec,
};
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, demo};
use cardforge_core::CoreError;
use serde_json::{json, Value};

struct Demo {
    _dir: tempfile::TempDir,
    p: Project,
    snap: setup::SetupSnapshot,
}

impl Demo {
    fn new() -> Demo {
        let d = tempfile::tempdir().unwrap();
        let p = Project::create(d.path(), "Cards Test", "").unwrap();
        demo::add(&p).unwrap();
        // These tests count and name cards: keep the eight original demo
        // cards (the demo decks' cards were added later).
        p.db().conn().execute("DELETE FROM cards WHERE id > 'cf0de007-0000-4000-8000-000000000008' AND id LIKE 'cf0de007-%'", []).unwrap();
        let snap = setup::snapshot(p.db()).unwrap();
        Demo { _dir: d, p, snap }
    }
    fn id(&self, kind: SetupKind, name: &str) -> String {
        let list = match kind {
            SetupKind::CardType => &self.snap.card_types,
            SetupKind::Element => &self.snap.elements,
            SetupKind::Resource => &self.snap.resources,
            SetupKind::Keyword => &self.snap.keywords,
            SetupKind::Requirement => &self.snap.requirements,
            SetupKind::Rarity => &self.snap.rarities,
            SetupKind::Template => &self.snap.templates,
            SetupKind::VisualEffect => &self.snap.visual_effects,
            SetupKind::AiOpponent => &self.snap.ai_opponents,
            SetupKind::CardSet => &self.snap.card_sets,
            SetupKind::Scenario => &self.snap.scenarios,
        };
        list.iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .id
            .clone()
    }
    fn card(&self, name: &str) -> Card {
        cards::list(
            self.p.db(),
            &CardQuery {
                search: Some(name.into()),
                ..Default::default()
            },
        )
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
    }
    fn names(&self, q: CardQuery) -> Vec<String> {
        cards::query(self.p.db(), &q)
            .unwrap()
            .cards
            .into_iter()
            .map(|c| c.name)
            .collect()
    }
}

fn obj(v: Value) -> serde_json::Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[test]
fn changing_type_parks_values_that_have_no_field() {
    let d = Demo::new();
    let scout = d.card("Ember Scout");
    let spell = d.id(SetupKind::CardType, "Spell");
    // Carry over the fields the Spell type also has; leave the rest to the core.
    let mut values = serde_json::Map::new();
    for k in ["cost", "element", "rarity", "text", "subtypes", "art"] {
        if let Some(v) = scout.values.get(k) {
            values.insert(k.into(), v.clone());
        }
    }
    let moved = cards::save(
        &d.p,
        CardInput {
            id: Some(scout.id.clone()),
            card_type_id: spell.clone(),
            name: scout.name.clone(),
            values,
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    assert_eq!(moved.card_type_id, spell);
    for k in ["attack", "health", "keywords"] {
        let p = moved
            .parked
            .get(k)
            .unwrap_or_else(|| panic!("{k} parked: {:?}", moved.parked));
        assert_eq!(p["fromTypeName"], "Unit");
        assert_eq!(p["value"], scout.values[k]);
    }
    assert!(
        !moved.parked.contains_key("cost"),
        "carried values are not parked"
    );

    // Changing back: the user restores attack into its field and discards keywords.
    let unit = d.id(SetupKind::CardType, "Unit");
    let mut values = moved.values.clone();
    values.insert("attack".into(), moved.parked["attack"]["value"].clone());
    values.insert("health".into(), moved.parked["health"]["value"].clone());
    let mut keep = moved.parked.clone();
    keep.remove("attack");
    keep.remove("health");
    keep.remove("keywords");
    let back = cards::save(
        &d.p,
        CardInput {
            id: Some(scout.id.clone()),
            card_type_id: unit,
            name: scout.name.clone(),
            values,
            parked: Some(keep),
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    assert_eq!(back.values["attack"], scout.values["attack"]);
    assert!(back.parked.is_empty(), "{:?}", back.parked);

    // Parked entries can only be removed, never invented.
    let err = cards::save(
        &d.p,
        CardInput {
            id: Some(scout.id.clone()),
            card_type_id: back.card_type_id.clone(),
            name: back.name.clone(),
            values: back.values.clone(),
            parked: Some(obj(json!({"ghost": 1}))),
            template_id: None,
            layout: None,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("ghost"), "{err}");
}

#[test]
fn full_text_search_matches_names_and_text_by_prefix() {
    let d = Demo::new();
    assert_eq!(
        d.names(CardQuery {
            search: Some("emb".into()),
            ..Default::default()
        }),
        ["Ember Scout"]
    );
    assert_eq!(
        d.names(CardQuery {
            search: Some("damage".into()),
            ..Default::default()
        }),
        ["Fireball", "Spark Archer"],
        "rules text is indexed"
    );
    assert_eq!(
        d.names(CardQuery {
            search: Some("attach unit".into()),
            ..Default::default()
        }),
        ["Iron Blade"],
        "all words must match"
    );
    assert!(d
        .names(CardQuery {
            search: Some("\"; DROP TABLE cards; --".into()),
            ..Default::default()
        })
        .is_empty());
    // Edits are reindexed.
    let blade = d.card("Iron Blade");
    let mut values = blade.values.clone();
    values.insert("text".into(), json!("Équipez une unité."));
    cards::save(
        &d.p,
        CardInput {
            id: Some(blade.id),
            card_type_id: blade.card_type_id,
            name: "Lame".into(),
            values,
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    assert_eq!(
        d.names(CardQuery {
            search: Some("equipez".into()),
            ..Default::default()
        }),
        ["Lame"],
        "accents are ignored"
    );
    assert!(d
        .names(CardQuery {
            search: Some("iron".into()),
            ..Default::default()
        })
        .is_empty());
}

#[test]
fn filters_by_type_element_rarity_keyword_and_field() {
    let d = Demo::new();
    let fire = d.id(SetupKind::Element, "Fire");
    let names = d.names(CardQuery {
        element_ids: vec![fire.clone()],
        ..Default::default()
    });
    assert_eq!(names, ["Ember Scout", "Fireball", "Spark Archer"]);
    let guard = d.id(SetupKind::Keyword, "Guard");
    assert_eq!(
        d.names(CardQuery {
            keyword_ids: vec![guard],
            ..Default::default()
        }),
        ["Moss Golem", "Tide Warden"]
    );
    let rare = d.id(SetupKind::Rarity, "Rare");
    assert_eq!(
        d.names(CardQuery {
            rarity_ids: vec![rare],
            ..Default::default()
        }),
        ["Stone Brute"]
    );
    let spell = d.id(SetupKind::CardType, "Spell");
    assert_eq!(
        d.names(CardQuery {
            card_type_ids: vec![spell],
            ..Default::default()
        }),
        ["Fireball", "Healing Rain"]
    );
    let attack3 = FieldFilter {
        field: "attack".into(),
        op: FilterOp::AtLeast,
        value: Some(json!(2)),
    };
    assert_eq!(
        d.names(CardQuery {
            field_filters: vec![attack3],
            ..Default::default()
        }),
        ["Spark Archer", "Stone Brute", "Tide Warden"]
    );
    let cheap = FieldFilter {
        field: "cost".into(),
        op: FilterOp::AtMost,
        value: Some(json!(1)),
    };
    assert_eq!(
        d.names(CardQuery {
            field_filters: vec![cheap],
            ..Default::default()
        }),
        ["Ember Scout"]
    );
    let no_kw = FieldFilter {
        field: "keywords".into(),
        op: FilterOp::IsEmpty,
        value: None,
    };
    assert!(
        d.names(CardQuery {
            field_filters: vec![no_kw],
            ..Default::default()
        })
        .is_empty(),
        "every demo Unit has Fighter"
    );
    let el = FieldFilter {
        field: "element".into(),
        op: FilterOp::Equals,
        value: Some(json!("water")),
    };
    assert_eq!(
        d.names(CardQuery {
            field_filters: vec![el],
            ..Default::default()
        }),
        ["Healing Rain", "Tide Warden"],
        "equals matches names too, in multi-element fields"
    );
    let text = FieldFilter {
        field: "text".into(),
        op: FilterOp::Contains,
        value: Some(json!("HEALTH")),
    };
    assert_eq!(
        d.names(CardQuery {
            field_filters: vec![text],
            ..Default::default()
        }),
        ["Healing Rain", "Stone Brute"]
    );
}

#[test]
fn sorts_by_fields_with_missing_values_last_and_pages() {
    let d = Demo::new();
    let by = |by: &str, descending| CardQuery {
        sort: SortSpec {
            by: by.into(),
            descending,
        },
        ..Default::default()
    };
    let attack = d.names(by("field:attack", false));
    assert_eq!(
        &attack[..5],
        [
            "Ember Scout",
            "Moss Golem",
            "Spark Archer",
            "Tide Warden",
            "Stone Brute"
        ]
    );
    let attack_desc = d.names(by("field:attack", true));
    assert_eq!(attack_desc[0], "Stone Brute");
    assert!(
        ["Fireball", "Healing Rain", "Iron Blade"].contains(&attack_desc[7].as_str()),
        "no attack goes last both ways: {attack_desc:?}"
    );
    let cost = d.names(by("field:cost", true));
    assert_eq!(cost[0], "Stone Brute");
    let types = d.names(by("type", false));
    assert_eq!(types[0], "Iron Blade", "Equipment sorts first");
    let page = cards::query(
        d.p.db(),
        &CardQuery {
            offset: 3,
            limit: Some(2),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(page.total, 8);
    assert_eq!(
        page.cards
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["Iron Blade", "Moss Golem"]
    );
}

#[test]
fn duplicates_get_copy_names() {
    let d = Demo::new();
    let fb = d.card("Fireball");
    let first = cards::duplicate(&d.p, std::slice::from_ref(&fb.id)).unwrap();
    assert_eq!(first[0].name, "Fireball (copy)");
    assert_eq!(first[0].values, fb.values);
    assert!(!first[0].is_demo);
    let second = cards::duplicate(&d.p, std::slice::from_ref(&fb.id)).unwrap();
    assert_eq!(second[0].name, "Fireball (copy 2)");
    let third = cards::duplicate(&d.p, &[first[0].id.clone()]).unwrap();
    assert_eq!(
        third[0].name, "Fireball (copy 3)",
        "copying a copy does not stack suffixes"
    );
}

#[test]
fn bulk_edit_applies_where_it_fits_and_reports_the_rest() {
    let d = Demo::new();
    let all: Vec<String> = cards::list(d.p.db(), &CardQuery::default())
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    let rare = d.id(SetupKind::Rarity, "Rare");
    let r = cards::bulk_edit(
        &d.p,
        &all,
        &BulkEdit {
            field: "rarity".into(),
            op: BulkOp::Set,
            value: Some(json!(rare)),
        },
    )
    .unwrap();
    assert_eq!((r.updated, r.skipped.len()), (8, 0));

    let swift = d.id(SetupKind::Keyword, "Swift");
    let r = cards::bulk_edit(
        &d.p,
        &all,
        &BulkEdit {
            field: "keywords".into(),
            op: BulkOp::Add,
            value: Some(json!([swift])),
        },
    )
    .unwrap();
    assert_eq!(r.updated, 5, "only Units have keywords: {r:?}");
    assert_eq!(r.skipped.len(), 3);
    assert!(r
        .skipped
        .iter()
        .any(|s| s.starts_with("Fireball: its card type has no field")));
    let scout = d.card("Ember Scout");
    assert_eq!(
        scout.values["keywords"].as_array().unwrap().len(),
        1,
        "Ember Scout already had Swift: no duplicate keyword added"
    );

    let r = cards::bulk_edit(
        &d.p,
        &all,
        &BulkEdit {
            field: "keywords".into(),
            op: BulkOp::Remove,
            value: Some(json!([swift])),
        },
    )
    .unwrap();
    assert_eq!(r.updated, 5);
    assert_eq!(
        d.card("Ember Scout").values["keywords"]
            .as_array()
            .unwrap()
            .len(),
        0,
        "Swift is gone"
    );

    let r = cards::bulk_edit(
        &d.p,
        &all,
        &BulkEdit {
            field: "attack".into(),
            op: BulkOp::Set,
            value: Some(json!(500)),
        },
    )
    .unwrap();
    assert_eq!(r.updated, 0, "invalid for every Unit (max 99)");
    assert!(r.skipped.iter().any(|s| s.contains("between")), "{r:?}");
    let r = cards::bulk_edit(
        &d.p,
        &all,
        &BulkEdit {
            field: "cost".into(),
            op: BulkOp::Clear,
            value: None,
        },
    )
    .unwrap();
    assert_eq!(r.updated, 0, "cost is required");
}

#[test]
fn trash_restore_and_delete_forever() {
    let d = Demo::new();
    let fb = d.card("Fireball");
    assert_eq!(cards::trash(&d.p, std::slice::from_ref(&fb.id)).unwrap(), 1);
    assert!(!d
        .names(CardQuery::default())
        .contains(&"Fireball".to_string()));
    assert_eq!(
        d.names(CardQuery {
            trashed: true,
            ..Default::default()
        }),
        ["Fireball"]
    );
    let snap = setup::snapshot(d.p.db()).unwrap();
    assert_eq!((snap.card_count, snap.trash_count), (7, 1));

    // Trashed cards cannot be edited and still count as uses.
    let err = cards::save(
        &d.p,
        CardInput {
            id: Some(fb.id.clone()),
            card_type_id: fb.card_type_id.clone(),
            name: "X".into(),
            values: fb.values.clone(),
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("trash"), "{err}");
    let usages = setup::usages(d.p.db(), SetupKind::CardType, &fb.card_type_id).unwrap();
    assert!(
        usages.iter().any(|u| u.detail.contains("in trash")),
        "{usages:?}"
    );

    cards::restore(&d.p, std::slice::from_ref(&fb.id)).unwrap();
    assert!(d
        .names(CardQuery::default())
        .contains(&"Fireball".to_string()));

    let live = d.card("Healing Rain");
    let err = cards::delete_forever(&d.p, std::slice::from_ref(&live.id), true).unwrap_err();
    assert!(err.to_string().contains("not in the trash"), "{err}");
    cards::trash(&d.p, &[fb.id.clone(), live.id.clone()]).unwrap();
    assert!(matches!(
        cards::empty_trash(&d.p, false),
        Err(CoreError::Cancelled(_))
    ));
    assert_eq!(cards::empty_trash(&d.p, true).unwrap(), 2);
    assert!(cards::get(d.p.db(), &fb.id).is_err());
    let logged: i64 =
        d.p.db()
            .conn()
            .query_row(
                "SELECT count(*) FROM audit_log WHERE action = 'card.delete'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(
        logged, 2,
        "permanently deleted cards are kept in the audit log"
    );
}

#[test]
fn json_export_round_trips_into_another_project_by_name() {
    let a = Demo::new();
    let file = a._dir.path().join("cards.json");
    assert_eq!(
        card_io::export_json(&a.p, &CardQuery::default(), &file).unwrap(),
        8
    );

    // A second project with the same setup (imported from a rule set) and no cards.
    let b = {
        let d = tempfile::tempdir().unwrap();
        let p = Project::create(d.path(), "Other", "").unwrap();
        let rules = a._dir.path().join("rules.json");
        setup::ruleset::export(&a.p, &rules).unwrap();
        let opts = setup::ruleset::ImportOptions {
            include_rules: true,
            ..Default::default()
        };
        setup::ruleset::import(&p, &setup::ruleset::read_file(&rules).unwrap(), opts).unwrap();
        // Cards name their paintings by file, so the project needs the files.
        for art in assets::list(&a.p).unwrap() {
            let file = assets::resolve(&a.p, &art.id).unwrap().1;
            assets::import(&p, &file, art.kind, assets::ImportOptions::default()).unwrap();
        }
        (d, p)
    };
    let preview = card_io::import(&b.1, &file, CardImportOptions::default()).unwrap();
    assert_eq!(
        (preview.added, preview.problems.len(), preview.committed),
        (8, 0, false),
        "{preview:?}"
    );
    assert_eq!(
        cards::list(b.1.db(), &CardQuery::default()).unwrap().len(),
        0,
        "a preview writes nothing"
    );
    let done = card_io::import(
        &b.1,
        &file,
        CardImportOptions {
            commit: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(done.committed);
    let (ca, cb) = (
        cards::list(a.p.db(), &CardQuery::default()).unwrap(),
        cards::list(b.1.db(), &CardQuery::default()).unwrap(),
    );
    assert_eq!(ca.len(), cb.len());
    // The same painting has another id in each project; its name stays.
    let named = |p: &Project, c: &setup::model::Card| {
        let mut values = c.values.clone();
        if let Some(art) = values.get_mut("art") {
            if let Some(id) = art.as_str().map(String::from) {
                *art = assets::get(p, &id).unwrap().original_filename.into();
            }
        }
        values
    };
    for (x, y) in ca.iter().zip(&cb) {
        assert_eq!(
            (x.id.as_str(), &x.name, named(&a.p, x)),
            (y.id.as_str(), &y.name, named(&b.1, y)),
            "lossless"
        );
        assert!(!y.is_demo, "imported cards are the user's own");
    }

    // Importing again: skip, replace or copy.
    let again = card_io::import(
        &b.1,
        &file,
        CardImportOptions {
            commit: true,
            on_conflict: ConflictPolicy::Skip,
        },
    )
    .unwrap();
    assert_eq!((again.added, again.skipped.len()), (0, 8));
    let copies = card_io::import(
        &b.1,
        &file,
        CardImportOptions {
            commit: true,
            on_conflict: ConflictPolicy::Copy,
        },
    )
    .unwrap();
    assert_eq!(copies.added, 8);
    assert_eq!(
        cards::list(b.1.db(), &CardQuery::default()).unwrap().len(),
        16
    );
    let replaced = card_io::import(
        &b.1,
        &file,
        CardImportOptions {
            commit: true,
            on_conflict: ConflictPolicy::Replace,
        },
    )
    .unwrap();
    assert_eq!(replaced.replaced, 8);
}

#[test]
fn json_import_maps_foreign_ids_through_the_name_table() {
    let a = Demo::new();
    let file = a._dir.path().join("cards.json");
    card_io::export_json(&a.p, &CardQuery::default(), &file).unwrap();
    // Pretend the file came from a project where Fire has another id.
    let b = Demo::new();
    let mut f: card_io::CardsFile = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let fire_old = a.id(SetupKind::Element, "Fire");
    let fake = uuid::Uuid::new_v4().to_string();
    let fire_name = f.names.elements.remove(&fire_old).unwrap();
    f.names.elements.insert(fake.clone(), fire_name);
    for c in f.cards.iter_mut() {
        c.id = None;
        if c.values.get("element") == Some(&json!(fire_old)) {
            c.values.insert("element".into(), json!(fake));
        }
    }
    std::fs::write(&file, serde_json::to_vec(&f).unwrap()).unwrap();
    let r = card_io::import(
        &b.p,
        &file,
        CardImportOptions {
            commit: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!((r.added, r.problems.len()), (8, 0), "{r:?}");
    let fire = b.id(SetupKind::Element, "Fire");
    let fire_cards = b.names(CardQuery {
        element_ids: vec![fire],
        ..Default::default()
    });
    assert_eq!(
        fire_cards.len(),
        6,
        "3 demo + 3 imported Fire cards: {fire_cards:?}"
    );
}

#[test]
fn csv_round_trip_and_problem_report() {
    let d = Demo::new();
    let file = d._dir.path().join("cards.csv");
    assert_eq!(
        card_io::export_csv(&d.p, &CardQuery::default(), &file).unwrap(),
        8
    );
    let text = String::from_utf8(std::fs::read(&file).unwrap()).unwrap();
    assert!(
        text.contains("Ember Scout")
            && text.contains("1 Fire; 2 Any")
            && text.contains("Fire attunement"),
        "{text}"
    );

    // Re-import as copies into the same project: every value maps back.
    let r = card_io::import(
        &d.p,
        &file,
        CardImportOptions {
            commit: true,
            on_conflict: ConflictPolicy::Copy,
        },
    )
    .unwrap();
    assert_eq!((r.added, r.problems.len()), (8, 0), "{r:?}");
    let all = cards::list(
        d.p.db(),
        &CardQuery {
            search: Some("fireball".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].values, all[1].values, "CSV keeps every value");

    // A hand-written sheet with mistakes.
    let sheet = d._dir.path().join("new.csv");
    std::fs::write(
        &sheet,
        "Name,Type,Cost,Element,Attack,Health,Rarity,Keywords,Flavor\n\
         Lava Hound,Unit,1 Fire; 2 Any,fire,3,2,Common,Swift; Guard,Woof\n\
         Bad Cost,Unit,three,Fire,1,1,Common,,\n\
         Ghost,Wraith,1 Fire,Fire,1,1,Common,,\n\
         No Health,Unit,1 Water,Water,1,,Common,,\n\
         ,,,,,,,,\n",
    )
    .unwrap();
    let preview = card_io::import(&d.p, &sheet, CardImportOptions::default()).unwrap();
    assert_eq!(preview.total, 4, "blank rows are ignored");
    assert_eq!(preview.added, 1);
    let msgs: Vec<String> = preview
        .problems
        .iter()
        .map(|p| format!("{} {}: {}", p.row, p.name, p.message))
        .collect();
    assert_eq!(msgs.len(), 3, "{msgs:?}");
    assert!(
        msgs[0].starts_with("3 Bad Cost") && msgs[0].contains("whole number"),
        "{msgs:?}"
    );
    assert!(
        msgs[1].contains("no card type matches \"Wraith\""),
        "{msgs:?}"
    );
    assert!(msgs[2].contains("Health is required"), "{msgs:?}");
    assert!(
        preview.warnings.iter().any(|w| w.contains("Flavor")),
        "{:?}",
        preview.warnings
    );
    assert!(cards::list(
        d.p.db(),
        &CardQuery {
            search: Some("lava".into()),
            ..Default::default()
        }
    )
    .unwrap()
    .is_empty());
    card_io::import(
        &d.p,
        &sheet,
        CardImportOptions {
            commit: true,
            ..Default::default()
        },
    )
    .unwrap();
    let hound = d.card("Lava Hound");
    assert_eq!(hound.values["keywords"].as_array().unwrap().len(), 2);
    assert_eq!(
        hound.values["cost"],
        json!({ d.id(SetupKind::Element, "Fire"): 1, "any": 2 })
    );
}

#[test]
fn import_rejects_wrong_files() {
    let d = Demo::new();
    let f = d._dir.path().join("x.json");
    std::fs::write(
        &f,
        r#"{"format": "cardforge.ruleset", "formatVersion": 1, "cards": []}"#,
    )
    .unwrap();
    assert!(card_io::import(&d.p, &f, CardImportOptions::default())
        .unwrap_err()
        .to_string()
        .contains("not a Homebrew card file"));
    let c = d._dir.path().join("x.csv");
    std::fs::write(&c, "title,kind\nA,Unit\n").unwrap();
    assert!(card_io::import(&d.p, &c, CardImportOptions::default())
        .unwrap_err()
        .to_string()
        .contains("\"name\" column"));
}

#[test]
fn library_queries_stay_fast_with_ten_thousand_cards() {
    let d = Demo::new();
    let template = d.card("Ember Scout");
    {
        let conn = d.p.db().conn();
        let tx = conn.unchecked_transaction().unwrap();
        for i in 0..10_000 {
            let mut v = template.values.clone();
            v.insert("attack".into(), json!(i % 50));
            v.insert(
                "text".into(),
                json!(format!("Generated card number {i} with some rules text.")),
            );
            tx.execute(
                "INSERT INTO cards(id, card_type_id, name, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 'x', 'x')",
                rusqlite::params![uuid::Uuid::new_v4().to_string(), template.card_type_id, format!("Bulk {i:05}"), Value::Object(v).to_string()],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }
    let t = std::time::Instant::now();
    let page = cards::query(
        d.p.db(),
        &CardQuery {
            search: Some("generated".into()),
            field_filters: vec![FieldFilter {
                field: "attack".into(),
                op: FilterOp::AtLeast,
                value: Some(json!(25)),
            }],
            sort: SortSpec {
                by: "field:attack".into(),
                descending: true,
            },
            limit: Some(100),
            ..Default::default()
        },
    )
    .unwrap();
    let elapsed = t.elapsed();
    assert_eq!(page.total, 5000);
    assert_eq!(page.cards.len(), 100);
    // Generous bound for unoptimised debug builds on CI; release builds are far faster.
    assert!(elapsed.as_millis() < 3000, "query took {elapsed:?}");
    eprintln!("10k-card filtered, sorted query: {elapsed:?}");
}

#[test]
fn leader_stats_travel_with_the_card_through_csv_and_json() {
    let d = Demo::new();
    let health = d.id(SetupKind::Resource, "Health");
    let water = d.id(SetupKind::Element, "Water");
    let scout = d.card("Ember Scout");
    let fireball = d.card("Fireball");
    let mut values = scout.values.clone();
    let stats = json!({
        "resources": { health.clone(): { "starting": 30, "perTurn": 1 } },
        "startingHand": 6,
        "startingCards": [{ "cardId": fireball.id, "count": 2 }],
        "deckRules": [{ "name": "No Water", "filter": { "elementId": water }, "max": 0 }]
    });
    values.insert("$leader".into(), stats.clone());
    cards::save(
        &d.p,
        CardInput::values_only(
            Some(scout.id.clone()),
            scout.card_type_id.clone(),
            scout.name.clone(),
            values,
        ),
    )
    .unwrap();
    assert_eq!(d.card("Ember Scout").values["$leader"], stats);

    // CSV names the resource and element instead of using ids.
    let file = d._dir.path().join("cards.csv");
    card_io::export_csv(&d.p, &CardQuery::default(), &file).unwrap();
    let text = String::from_utf8(std::fs::read(&file).unwrap()).unwrap();
    assert!(
        text.contains("$leader")
            && text.contains("\"\"Health\"\"")
            && text.contains("\"\"Water\"\""),
        "{text}"
    );
    let r = card_io::import(
        &d.p,
        &file,
        CardImportOptions {
            commit: true,
            on_conflict: ConflictPolicy::Copy,
        },
    )
    .unwrap();
    assert_eq!(r.problems.len(), 0, "{r:?}");
    let copies: Vec<Card> = cards::list(
        d.p.db(),
        &CardQuery {
            search: Some("Ember Scout".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(copies.len(), 2);
    assert!(
        copies.iter().all(|c| c.values["$leader"] == stats),
        "{copies:?}"
    );

    // JSON keeps it too.
    let json_file = d._dir.path().join("cards.json");
    card_io::export_json(&d.p, &CardQuery::default(), &json_file).unwrap();
    let r = card_io::import(
        &d.p,
        &json_file,
        CardImportOptions {
            commit: true,
            on_conflict: ConflictPolicy::Copy,
        },
    )
    .unwrap();
    assert_eq!(r.problems.len(), 0, "{r:?}");

    // A resource that does not exist is refused when saving.
    let mut bad = d.card("Ember Scout").values.clone();
    bad.insert(
        "$leader".into(),
        json!({ "resources": { "00000000-0000-4000-8000-000000000000": { "starting": 1 } } }),
    );
    assert!(cards::save(
        &d.p,
        CardInput::values_only(
            Some(scout.id.clone()),
            scout.card_type_id.clone(),
            scout.name.clone(),
            bad
        )
    )
    .is_err());
}
