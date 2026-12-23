//! The spreadsheet view: cards as text, and saving changed cells.

use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput, CardQuery, SortSpec};
use cardforge_core::setup::grid::{self, CellEdit, Grid, RowEdit, NAME};
use cardforge_core::setup::model::*;
use cardforge_core::setup::{demo, history};
use serde_json::json;

const UNIT: &str = "cf0de006-0000-4000-8000-000000000001";

fn project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Grid", "").unwrap();
    demo::add(&p).unwrap();
    p.db()
        .conn()
        .execute("UPDATE cards SET updated_at = '2026-01-01T00:00:00Z'", [])
        .unwrap();
    (d, p)
}

fn named(p: &Project, name: &str) -> Card {
    cards::list(p.db(), &CardQuery::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
}

fn text(g: &Grid, id: &str, col: &str) -> String {
    let row = g.rows.iter().find(|r| r.id == id).unwrap();
    row.cells.get(col).cloned().unwrap_or_default()
}

fn edit(g: &Grid, id: &str, cells: &[(&str, &str)]) -> RowEdit {
    RowEdit {
        id: id.into(),
        cells: cells
            .iter()
            .map(|(c, t)| {
                let was = text(g, id, c);
                (
                    c.to_string(),
                    CellEdit {
                        was,
                        text: t.to_string(),
                    },
                )
            })
            .collect(),
    }
}

#[test]
fn every_editable_cell_reads_back_as_the_value_it_shows() {
    let (_d, p) = project();
    let types: Vec<String> = {
        let s = cardforge_core::setup::snapshot(p.db()).unwrap();
        s.card_types.iter().map(|t| t.id.clone()).collect()
    };
    let before = cards::list(p.db(), &CardQuery::default()).unwrap();
    let mut rows = 0;
    for t in types {
        let g = grid::load(&p, &t, &CardQuery::default()).unwrap();
        rows += g.rows.len();
        assert_eq!(g.columns[0].id, NAME);
        // Write every editable cell again as it is.
        let edits: Vec<RowEdit> = g
            .rows
            .iter()
            .map(|r| {
                let cells: Vec<(&str, &str)> = g
                    .columns
                    .iter()
                    .filter(|c| c.editable)
                    .filter_map(|c| Some((c.id.as_str(), r.cells.get(&c.id)?.as_str())))
                    .collect();
                edit(&g, &r.id, &cells)
            })
            .collect();
        let r = grid::apply(&p, &edits, true).unwrap();
        assert!(r.problems.is_empty(), "{:?}", r.problems);
    }
    assert_eq!(rows, before.len());
    for c in &before {
        assert_eq!(
            cards::get(p.db(), &c.id).unwrap().values,
            c.values,
            "{}",
            c.name
        );
    }
}

#[test]
fn rows_follow_the_search_and_its_order() {
    let (_d, p) = project();
    let q = CardQuery {
        search: Some("golem".into()),
        sort: SortSpec {
            by: "name".into(),
            descending: true,
        },
        limit: Some(1),
        ..Default::default()
    };
    let g = grid::load(&p, UNIT, &q).unwrap();
    let names: Vec<&str> = g.rows.iter().map(|r| r.cells[NAME].as_str()).collect();
    assert!(names.len() > 1, "all of them, whatever the page size");
    let mut sorted = names.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(names, sorted);
    assert!(grid::load(&p, "nope", &q).is_err());
    let art = g
        .columns
        .iter()
        .find(|c| c.kind == Some(FieldKind::Image))
        .unwrap();
    assert!(!art.editable);
    let element = g.columns.iter().find(|c| c.id == "element").unwrap();
    assert!(element.options.contains(&"Fire".to_string()));
}

#[test]
fn good_rows_save_and_bad_cells_say_why() {
    let (_d, p) = project();
    let (scout, golem, drake) = (
        named(&p, "Ember Scout"),
        named(&p, "Iron Golem"),
        named(&p, "Ashwing Drake"),
    );
    let g = grid::load(&p, UNIT, &CardQuery::default()).unwrap();
    let edits = [
        edit(
            &g,
            &scout.id,
            &[
                (NAME, "Ember Captain"),
                ("attack", "7"),
                ("element", "water"),
            ],
        ),
        edit(
            &g,
            &golem.id,
            &[("attack", "lots"), ("element", "Cheese"), (NAME, " ")],
        ),
        edit(&g, &drake.id, &[("attack", "")]),
    ];
    // Checking alone changes nothing.
    let checked = grid::apply(&p, &edits, false).unwrap();
    assert_eq!(checked.fine, std::slice::from_ref(&scout.id));
    assert_eq!(named(&p, "Ember Scout").values, scout.values);

    let r = grid::apply(&p, &edits, true).unwrap();
    assert_eq!(r, checked);
    let saved = cards::get(p.db(), &scout.id).unwrap();
    assert_eq!(saved.name, "Ember Captain");
    assert_eq!(saved.values["attack"], json!(7));
    assert_ne!(saved.values["element"], scout.values["element"]);
    assert_eq!(
        (saved.template_id, saved.layout),
        (scout.template_id, scout.layout)
    );
    assert_eq!(history::list(p.db(), &scout.id).unwrap().len(), 1);
    assert_eq!(cards::get(p.db(), &golem.id).unwrap(), golem);

    let of = |id: &str| -> Vec<(Option<&str>, &str)> {
        r.problems
            .iter()
            .filter(|x| x.id == id)
            .map(|x| (x.column.as_deref(), x.message.as_str()))
            .collect()
    };
    let bad = of(&golem.id);
    assert_eq!(bad.len(), 3, "{bad:?}");
    assert!(bad.contains(&(Some("attack"), "\"lots\" is not a number")));
    assert!(bad.contains(&(Some("element"), "no element named \"Cheese\"")));
    assert!(bad.contains(&(Some(NAME), "a card needs a name")));
    // Found by the card's own checks, and still on the right cell.
    let missing = of(&drake.id);
    assert_eq!(missing[0].0, Some("attack"), "{missing:?}");
}

#[test]
fn a_cell_changed_somewhere_else_is_not_written_over() {
    let (_d, p) = project();
    let scout = named(&p, "Ember Scout");
    let g = grid::load(&p, UNIT, &CardQuery::default()).unwrap();
    let mine = [
        edit(&g, &scout.id, &[("attack", "7")]),
        edit(&g, "gone", &[]),
    ];
    let elsewhere = |field: &str, v: i64| {
        let c = cards::get(p.db(), &scout.id).unwrap();
        let mut values = c.values.clone();
        values.insert(field.into(), json!(v));
        cards::save(
            &p,
            CardInput {
                id: Some(c.id),
                card_type_id: c.card_type_id,
                name: c.name,
                values,
                parked: None,
                template_id: None,
                layout: None,
            },
        )
        .unwrap();
    };
    // Another field of the same card is no conflict: both changes stay.
    elsewhere("health", 9);
    let r = grid::apply(&p, &mine[..1], false).unwrap();
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    elsewhere("attack", 5);
    let r = grid::apply(&p, &mine, true).unwrap();
    assert!(r.fine.is_empty());
    assert!(r.problems[0].message.contains("now says \"5\""));
    assert!(r.problems[1].message.contains("not in the library"));
    let c = cards::get(p.db(), &scout.id).unwrap();
    assert_eq!(
        (&c.values["attack"], &c.values["health"]),
        (&json!(5), &json!(9))
    );
}
