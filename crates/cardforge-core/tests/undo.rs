//! Undo and redo: a whole project goes back and forth step by step, and a
//! step that no longer fits changes nothing.

use cardforge_core::assets::{self, AssetKind, ImportOutcome};
use cardforge_core::db::undo::{MAX_STEPS, WATCHED};
use cardforge_core::decks::{self, DeckInput};
use cardforge_core::error::{CoreError, CoreResult};
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, BulkEdit, CardInput, CardQuery};
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, demo, ItemInput};
use rusqlite::types::Value as Sql;
use serde_json::json;

const TABLES: &[&str] = &[
    "cards",
    "decks",
    "deck_versions",
    "card_types",
    "elements",
    "resources",
    "keywords",
    "rarities",
    "game_rules",
    "templates",
    "template_versions",
];

fn project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Undo", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    (d, p)
}

/// Everything in the project but the times things were saved.
fn everything(p: &Project) -> Vec<String> {
    let conn = p.db().conn();
    let mut out = vec![];
    for table in TABLES {
        let mut stmt = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
            .unwrap();
        let names: Vec<String> = stmt.column_names().map(|s| s.to_string()).collect();
        let rows = stmt
            .query_map([], |r| {
                Ok(names
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| *n != "updated_at")
                    .map(|(i, n)| format!("{n}={:?}", r.get::<_, Sql>(i).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap();
        out.extend(rows.map(|r| format!("{table}: {}", r.unwrap())));
    }
    out
}

fn named(p: &Project, name: &str) -> Card {
    find(p, name).unwrap_or_else(|| panic!("no card {name}"))
}

fn find(p: &Project, name: &str) -> Option<Card> {
    cards::list(p.db(), &CardQuery::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
}

fn rename(p: &Project, from: &str, to: &str) -> CoreResult<Card> {
    let c = named(p, from);
    p.db().record("Save card", "cards", || {
        cards::save(
            p,
            CardInput {
                id: Some(c.id),
                card_type_id: c.card_type_id,
                name: to.into(),
                values: c.values,
                parked: None,
                template_id: Some(c.template_id),
                layout: Some(c.layout),
            },
        )
    })
}

fn item(p: &Project, kind: SetupKind, name: &str) -> SetupItem {
    let conn = p.db().conn();
    setup::list_items(&conn, kind)
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
}

#[test]
fn all_of_game_setup_is_watched() {
    for kind in SetupKind::ALL {
        assert!(WATCHED.contains(&kind.table()), "{}", kind.table());
    }
}

#[test]
fn every_kind_of_change_goes_back_and_forth() {
    let (_d, p) = project();
    let db = p.db();
    assert_eq!(db.undo_state().unwrap(), Default::default());
    let mut points = vec![everything(&p)];
    let mut labels: Vec<String> = vec![];
    let done = |points: &mut Vec<Vec<String>>, labels: &mut Vec<String>, label: &str| {
        let now = everything(&p);
        assert_ne!(&now, points.last().unwrap(), "{label} changes something");
        assert_eq!(db.undo_state().unwrap().undo.as_deref(), Some(label));
        points.push(now);
        labels.push(label.to_string());
    };

    // A card: changed, made, copied, changed with others, put in the trash.
    rename(&p, "Ember Scout", "Ember \"Zephyrine\" Scout ü").unwrap();
    done(
        &mut points,
        &mut labels,
        "Save card: Ember \"Zephyrine\" Scout ü",
    );
    let golem = named(&p, "Iron Golem");
    db.record("Save card", "cards", || {
        cards::save(
            &p,
            CardInput {
                id: None,
                card_type_id: golem.card_type_id.clone(),
                name: "Steel Golem".into(),
                values: golem.values.clone(),
                parked: None,
                template_id: None,
                layout: None,
            },
        )
    })
    .unwrap();
    done(&mut points, &mut labels, "Save card: Steel Golem");
    let some: Vec<String> = cards::list(db, &CardQuery::default())
        .unwrap()
        .into_iter()
        .take(12)
        .map(|c| c.id)
        .collect();
    db.record("Duplicate", "cards", || cards::duplicate(&p, &some))
        .unwrap();
    done(&mut points, &mut labels, "Duplicate: 12 cards");
    let edit: BulkEdit =
        serde_json::from_value(json!({ "field": "$name", "op": "set", "value": "x" })).unwrap();
    // Refused as a whole: nothing to undo.
    let _ = db.record("Edit cards", "cards", || cards::bulk_edit(&p, &[], &edit));
    assert_eq!(db.undo_state().unwrap().undo_steps, 3);
    db.record("Move to trash", "cards", || cards::trash(&p, &some))
        .unwrap();
    done(&mut points, &mut labels, "Move to trash: 12 cards");

    // Decks: renamed, changed, copied, deleted together with their versions.
    let deck = decks::list(db).unwrap().remove(0);
    let mut fewer = deck.cards.clone();
    fewer.pop();
    db.record("Save deck", "decks", || {
        decks::save(
            &p,
            DeckInput {
                id: Some(deck.id.clone()),
                name: deck.name.clone(),
                cards: fewer,
                ..serde_json::from_value(json!({ "name": "", "cards": [] })).unwrap()
            },
        )
    })
    .unwrap();
    done(
        &mut points,
        &mut labels,
        &format!("Save deck: {}", deck.name),
    );
    db.record("Delete deck", "decks", || decks::delete(&p, &deck.id, true))
        .unwrap();
    done(
        &mut points,
        &mut labels,
        &format!("Delete deck: {}", deck.name),
    );

    // Game setup: a type that all its cards follow, an element others name.
    let unit = item(&p, SetupKind::CardType, "Unit");
    let mut data = unit.data.clone();
    data["fields"].as_array_mut().unwrap().push(json!({
        "id": "lore", "label": "Lore", "kind": "text", "default": "Once"
    }));
    db.record("Save card type", "card_types", || {
        setup::save_item(
            &p,
            SetupKind::CardType,
            ItemInput {
                id: Some(unit.id.clone()),
                name: "Creature".into(),
                data,
            },
        )
    })
    .unwrap();
    done(&mut points, &mut labels, "Save card type: Creature");
    db.record("Save element", "elements", || {
        setup::save_item(
            &p,
            SetupKind::Element,
            ItemInput {
                id: None,
                name: "Void".into(),
                data: json!({ "color": "#223344" }),
            },
        )
    })
    .unwrap();
    done(&mut points, &mut labels, "Save element: Void");
    let void = item(&p, SetupKind::Element, "Void");
    db.record("Delete element", "elements", || {
        setup::delete_item(&p, SetupKind::Element, &void.id, true)
    })
    .unwrap();
    done(&mut points, &mut labels, "Delete element: Void");
    let mut rules = setup::get_rules(db).unwrap();
    rules.deck.min_size = 12;
    rules.deck.max_size = Some(90);
    db.record("Save game rules", "", || setup::save_rules(&p, &rules))
        .unwrap();
    done(&mut points, &mut labels, "Save game rules");

    // All the way back, forth, and back again.
    for _ in 0..2 {
        for i in (0..labels.len()).rev() {
            let r = db.undo(false).unwrap();
            assert_eq!(r.label, labels[i]);
            assert_eq!(everything(&p), points[i], "undo {}", labels[i]);
            assert_eq!(r.state.redo.as_deref(), Some(labels[i].as_str()));
        }
        assert!(matches!(db.undo(false), Err(CoreError::NotFound(_))));
        for i in 0..labels.len() {
            let r = db.undo(true).unwrap();
            assert_eq!(r.label, labels[i]);
            assert_eq!(everything(&p), points[i + 1], "redo {}", labels[i]);
        }
        assert!(matches!(db.undo(true), Err(CoreError::NotFound(_))));
    }
    assert_eq!(p.db().integrity_problems().unwrap(), Vec::<String>::new());

    // The search follows, and the earlier states are in the card's history.
    db.undo(false).unwrap();
    while find(&p, "Ember Scout").is_none() {
        db.undo(false).unwrap();
    }
    let q = |text: &str| CardQuery {
        search: Some(text.into()),
        ..Default::default()
    };
    let found = |text: &str, name: &str| {
        let all = cards::list(db, &q(text)).unwrap();
        all.iter().any(|c| c.name.contains(name))
    };
    assert!(!found("zephyrine", "Scout"));
    assert!(found("ember scout", "Ember Scout"));

    // A new change ends what could be redone.
    rename(&p, "Kindle", "Rekindle").unwrap();
    let s = db.undo_state().unwrap();
    assert_eq!((s.undo_steps, s.redo_steps), (1, 0));
}

#[test]
fn names_that_trade_places_and_a_type_with_its_cards_go_back() {
    let (_d, p) = project();
    let db = p.db();
    let before = everything(&p);
    let (a, b) = (
        item(&p, SetupKind::Element, "Fire"),
        item(&p, SetupKind::Element, "Water"),
    );
    let save = |i: &SetupItem, name: &str| {
        setup::save_item(
            &p,
            i.kind,
            ItemInput {
                id: Some(i.id.clone()),
                name: name.into(),
                data: i.data.clone(),
            },
        )
        .map(|_| ())
    };
    db.record("Swap", "", || {
        save(&a, "x")?;
        save(&b, "Fire")?;
        save(&a, "Water")
    })
    .unwrap();
    db.undo(false).unwrap();
    assert_eq!(everything(&p), before);
    db.undo(true).unwrap();
    assert_eq!(item(&p, SetupKind::Element, "Water").id, a.id);

    // A template and its versions go and come back together.
    let made = db
        .record("Save template", "templates", || {
            let t = setup::list_items(&p.db().conn(), SetupKind::Template)?.remove(0);
            setup::save_item(
                &p,
                SetupKind::Template,
                ItemInput {
                    id: None,
                    name: "Second".into(),
                    data: t.data,
                },
            )
        })
        .unwrap();
    let with = everything(&p);
    db.record("Delete template", "templates", || {
        setup::delete_item(&p, SetupKind::Template, &made.id, true)
    })
    .unwrap();
    db.undo(false).unwrap();
    assert_eq!(everything(&p), with);
    db.undo(false).unwrap();
    db.undo(true).unwrap();
    assert_eq!(everything(&p), with);
}

#[test]
fn a_change_that_can_not_be_undone_never_loses_newer_work() {
    let (_d, p) = project();
    let db = p.db();
    rename(&p, "Ember Scout", "Ember Captain").unwrap();
    rename(&p, "Kindle", "Rekindle").unwrap();
    let golem = named(&p, "Iron Golem");

    // Something else changes one of the two, outside any step.
    let c = named(&p, "Ember Captain");
    db.with_transaction(|tx| {
        tx.execute(
            "UPDATE cards SET name = 'Ember General' WHERE id = ?1",
            [&c.id],
        )?;
        Ok(())
    })
    .unwrap();
    let s = db.undo_state().unwrap();
    assert_eq!(
        (s.undo.as_deref(), s.undo_steps),
        (Some("Save card: Rekindle"), 1)
    );

    // Emptying the trash: the trash step goes, and so does a deck change that
    // would bring back a card that is gone for good.
    let deck = decks::list(db)
        .unwrap()
        .into_iter()
        .find(|d| d.cards.iter().any(|e| e.card_id == golem.id))
        .expect("a deck with a golem");
    db.record("Take cards out of decks", "decks", || {
        decks::remove_cards(&p, std::slice::from_ref(&golem.id))
    })
    .unwrap();
    db.record("Move to trash", "cards", || {
        cards::trash(&p, std::slice::from_ref(&golem.id))
    })
    .unwrap();
    assert_eq!(db.undo_state().unwrap().undo_steps, 3);
    cards::empty_trash(&p, true).unwrap();
    let s = db.undo_state().unwrap();
    assert_eq!(
        (s.undo.as_deref(), s.undo_steps),
        (Some("Save card: Rekindle"), 1)
    );
    assert!(decks::get(db, &deck.id)
        .unwrap()
        .cards
        .iter()
        .all(|e| e.card_id != golem.id));

    // A name taken since: refused, nothing changed, and the list goes on.
    rename(&p, "Fireball", "Fire Storm").unwrap();
    let fire = item(&p, SetupKind::Element, "Fire");
    let save = |id: Option<String>, name: &str| {
        setup::save_item(
            &p,
            SetupKind::Element,
            ItemInput {
                id,
                name: name.into(),
                data: fire.data.clone(),
            },
        )
    };
    db.record("Save element", "elements", || {
        save(Some(fire.id.clone()), "Flame")
    })
    .unwrap();
    save(None, "Fire").unwrap();
    let now = everything(&p);
    let err = db.undo(false).unwrap_err().to_string();
    assert!(err.contains("Save element: Flame"), "{err}");
    assert!(err.contains("off the list"), "{err}");
    assert_eq!(everything(&p), now);
    assert_eq!(db.undo(false).unwrap().label, "Save card: Fire Storm");
    assert!(find(&p, "Fireball").is_some());
}

#[test]
fn a_deleted_picture_does_not_come_back_on_a_card() {
    let (d, p) = project();
    let db = p.db();
    let png = d.path().join("a.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\nrest-of-file").unwrap();
    let ImportOutcome::Imported { asset: art } =
        assets::import(&p, &png, AssetKind::Artwork, Default::default()).unwrap()
    else {
        panic!("the picture is new");
    };
    let c = named(&p, "Ember Scout");
    let ty = item(&p, SetupKind::CardType, "Unit");
    let field = ty.data["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "image")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let with = |value: Option<&str>| {
        let mut values = c.values.clone();
        match value {
            Some(v) => values.insert(field.clone(), json!(v)),
            None => values.remove(&field),
        };
        db.record("Save card", "cards", || {
            cards::save(
                &p,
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
        })
        .unwrap();
    };
    rename(&p, "Kindle", "Rekindle").unwrap();
    with(Some(&art.id));
    with(None);
    assert_eq!(db.undo_state().unwrap().undo_steps, 3);
    assets::remove(&p, &art.id, true).unwrap();
    let s = db.undo_state().unwrap();
    assert_eq!(
        (s.undo.as_deref(), s.undo_steps),
        (Some("Save card: Rekindle"), 1)
    );
}

#[test]
fn errors_empty_changes_and_old_steps_leave_the_list() {
    let (d, p) = project();
    let db = p.db();
    // Saved as it was: nothing to undo.
    let c = named(&p, "Kindle");
    rename(&p, "Kindle", &c.name).unwrap();
    let after_first = db.undo_state().unwrap().undo_steps;
    rename(&p, "Kindle", &c.name).unwrap();
    assert_eq!(db.undo_state().unwrap().undo_steps, after_first);
    // An action that fails half way is one step with what it saved.
    let r: CoreResult<()> = db.record("Broken", "cards", || {
        cards::trash(&p, std::slice::from_ref(&c.id))?;
        Err(CoreError::Validation("no".into()))
    });
    assert!(r.is_err());
    assert_eq!(
        db.undo_state().unwrap().undo.as_deref(),
        Some("Broken: Kindle")
    );
    db.undo(false).unwrap();
    assert!(find(&p, "Kindle").is_some());

    for i in 0..MAX_STEPS + 5 {
        let from = if i == 0 {
            "Kindle".to_string()
        } else {
            format!("Kindle {}", i - 1)
        };
        rename(&p, &from, &format!("Kindle {i}")).unwrap();
    }
    assert_eq!(db.undo_state().unwrap().undo_steps, MAX_STEPS);

    // Gone when the project closes, and nothing of it is in the file.
    let root = p.root().to_path_buf();
    drop(p);
    let p = Project::open(&root, Default::default()).unwrap();
    assert_eq!(p.db().undo_state().unwrap(), Default::default());
    let kept: i64 = p
        .db()
        .conn()
        .query_row(
            "SELECT count(*) FROM main.sqlite_schema WHERE name LIKE 'undo%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(kept, 0);
    drop(d);
}
