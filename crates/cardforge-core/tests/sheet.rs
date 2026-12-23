//! Importing cards from any spreadsheet, with the columns chosen by hand.

use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardQuery};
use cardforge_core::setup::demo;
use cardforge_core::setup::model::*;
use cardforge_core::setup::sheet::{
    import_sheet, read_sheet, ExistingCard, SheetColumn, SheetImport,
};
use serde_json::json;
use std::path::PathBuf;

struct T {
    dir: tempfile::TempDir,
    p: Project,
}

fn new() -> T {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Sheet Test", "").unwrap();
    demo::add(&p).unwrap();
    T { dir, p }
}

impl T {
    fn cards(&self, name: &str) -> Vec<Card> {
        cards::list(self.p.db(), &CardQuery::default())
            .unwrap()
            .into_iter()
            .filter(|c| c.name == name)
            .collect()
    }
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.dir.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}

fn workbook() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sheets/cards.xlsx")
}

fn columns(list: &[(usize, &str)]) -> Vec<SheetColumn> {
    list.iter()
        .map(|(c, t)| SheetColumn {
            column: *c,
            target: t.to_string(),
        })
        .collect()
}

fn options() -> SheetImport {
    SheetImport {
        sheet: 1,
        header_row: 3,
        columns: columns(&[
            (0, "name"),
            (1, "type"),
            (2, "field:cost"),
            (3, "field:attack"),
            (4, "field:health"),
            (5, "field:rarity"),
            (6, "field:keywords"),
            (7, "field:text"),
            (9, "field:element"),
        ]),
        card_type_id: None,
        existing: ExistingCard::Keep,
        commit: true,
    }
}

#[test]
fn a_workbook_lists_its_sheets_and_finds_the_headings() {
    let s = read_sheet(&workbook(), 1, None).unwrap();
    assert_eq!(s.sheets, ["Notes", "Cards"], "hidden sheets are left out");
    assert_eq!(s.header_row, 3, "the title above the table is passed over");
    assert_eq!(s.headers[..3], ["Title", "Kind", "Costs"]);
    assert_eq!(s.rows, 5);
    assert_eq!(
        s.sample[0],
        [
            "Lava Hound",
            "Unit",
            "2 Fire; 1 Any",
            "3",
            "2",
            "Rare",
            "Swift, Guard",
            "Bites.",
            "2026-12-01",
            "Fire"
        ]
    );
    let other = read_sheet(&workbook(), 1, Some(4)).unwrap();
    assert_eq!(other.headers[0], "Lava Hound");
    assert!(read_sheet(&workbook(), 2, None).is_err());
}

#[test]
fn rows_become_cards_and_bad_rows_are_named() {
    let t = new();
    let preview = import_sheet(
        &t.p,
        &workbook(),
        &SheetImport {
            commit: false,
            ..options()
        },
    )
    .unwrap();
    assert!(!preview.committed && t.cards("Lava Hound").is_empty());
    let r = import_sheet(&t.p, &workbook(), &options()).unwrap();
    assert!(r.committed);
    assert_eq!(
        (preview.added, preview.problems.len()),
        (r.added, r.problems.len())
    );
    assert_eq!(
        (r.total, r.added, r.replaced),
        (5, 2, 0),
        "{:?}",
        r.problems
    );
    assert_eq!(r.skipped, ["Ember Scout"]);
    let rows: Vec<usize> = r.problems.iter().map(|p| p.row).collect();
    assert_eq!(rows, [7, 8], "the rows the spreadsheet shows");
    assert!(r.problems[0].message.contains("\"lots\" is not a number"));
    // A spell has no attack.
    assert_eq!(r.warnings.len(), 1);
    assert!(r.warnings[0].contains("\"Atk\""), "{:?}", r.warnings);

    let c = &t.cards("Lava Hound")[0];
    assert_eq!(c.values["attack"], json!(3));
    assert_eq!(c.values["cost"].as_object().unwrap().len(), 2);
    assert_eq!(
        c.values["keywords"].as_array().unwrap().len(),
        2,
        "commas work too"
    );
    assert!(!c.is_demo);
}

#[test]
fn updating_changes_only_the_fields_with_a_column() {
    let t = new();
    let before = t.cards("Ember Scout").remove(0);
    assert!(before.values.get("keywords").is_some());
    let mut o = options();
    o.existing = ExistingCard::Update;
    // No columns for the cost, the keywords and the element.
    o.columns.retain(|c| ![2, 6, 9].contains(&c.column));
    let r = import_sheet(&t.p, &workbook(), &o).unwrap();
    assert_eq!(r.replaced, 1);
    let after = t.cards("Ember Scout").remove(0);
    assert_eq!(after.id, before.id);
    assert_eq!(after.values["attack"], json!(4));
    assert_eq!(after.values["text"], json!("Now stronger."));
    for k in ["cost", "keywords", "element"] {
        assert_eq!(after.values.get(k), before.values.get(k), "{k} stays");
    }
}

#[test]
fn updating_never_guesses_between_cards() {
    let t = new();
    let scout = t.cards("Ember Scout").remove(0);
    let file = t.file(
        "two.csv",
        b"name,attack,cost,health\nember scout,5,1 Fire,1\nEmber Scout,6,1 Fire,1\n",
    );
    let o = SheetImport {
        sheet: 0,
        header_row: 1,
        columns: columns(&[
            (0, "name"),
            (1, "field:attack"),
            (2, "field:cost"),
            (3, "field:health"),
        ]),
        card_type_id: Some(scout.card_type_id.clone()),
        existing: ExistingCard::Update,
        commit: true,
    };
    let r = import_sheet(&t.p, &file, &o).unwrap();
    assert_eq!((r.replaced, r.problems.len()), (1, 1));
    assert!(r.problems[0].message.contains("row 2"));
    assert_eq!(t.cards("ember scout")[0].id, scout.id);

    // With two cards of that name, neither is changed.
    let add = SheetImport {
        existing: ExistingCard::Add,
        ..o.clone()
    };
    import_sheet(&t.p, &file, &add).unwrap();
    let r = import_sheet(&t.p, &file, &o).unwrap();
    assert_eq!((r.replaced, r.added), (0, 0));
    assert!(r.problems.iter().all(|p| p.message.contains("not clear")));
    // An id column says which one.
    let by_id = t.file(
        "id.csv",
        format!(
            "name,attack,cost,health,id\nEmber Scout,9,1 Fire,1,{}\n",
            scout.id
        )
        .as_bytes(),
    );
    let mut o = o;
    o.columns.extend(columns(&[(4, "id")]));
    assert_eq!(import_sheet(&t.p, &by_id, &o).unwrap().replaced, 1);
}

#[test]
fn text_files_of_every_kind_are_read() {
    let t = new();
    let head = |name: &str, bytes: &[u8]| {
        let s = read_sheet(&t.file(name, bytes), 0, None).unwrap();
        (s.headers, s.sample)
    };
    let want = (
        vec!["Name".to_string(), "Text".into()],
        vec![vec!["É, one".to_string(), "a;b".into()]],
    );
    assert_eq!(
        head("a.csv", "Name,Text\n\"É, one\",a;b\n".as_bytes()),
        want
    );
    assert_eq!(
        head(
            "b.csv",
            "\u{feff}Name;Text\r\nÉ, one;\"a;b\"\r\n".as_bytes()
        ),
        want
    );
    assert_eq!(head("c.txt", "Name\tText\nÉ, one\ta;b\n".as_bytes()), want);
    let utf16: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain(
            "Name\tText\nÉ, one\ta;b\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        )
        .collect();
    assert_eq!(head("d.txt", &utf16), want);
    assert_eq!(head("e.csv", b"Name;Text\n\xC9, one;\"a;b\"\n"), want);
}

#[test]
fn row_numbers_count_empty_and_long_rows() {
    let t = new();
    let unit = t.cards("Ember Scout")[0].card_type_id.clone();
    let file = t.file("gaps.csv", b"name,attack\n\n\"Two\nlines\",1\n\nBad,x\n");
    let r = import_sheet(
        &t.p,
        &file,
        &SheetImport {
            sheet: 0,
            header_row: 1,
            columns: columns(&[(0, "name"), (1, "field:attack")]),
            card_type_id: Some(unit),
            existing: ExistingCard::Keep,
            commit: false,
        },
    )
    .unwrap();
    assert_eq!(r.problems.last().unwrap().row, 5, "{:?}", r.problems);
}

#[test]
fn other_files_and_missing_choices_are_explained() {
    let t = new();
    let old = t.file("old.xls", &[0xD0, 0xCF, 0x11, 0xE0, 0, 0]);
    let e = read_sheet(&old, 0, None).unwrap_err().to_string();
    assert!(e.contains(".xlsx"), "{e}");
    assert!(read_sheet(&t.file("x.xlsx", b"PK\x03\x04nope"), 0, None).is_err());
    assert_eq!(
        read_sheet(&t.file("empty.csv", b""), 0, None).unwrap().rows,
        0
    );
    let mut o = options();
    o.columns.remove(0);
    let e = import_sheet(&t.p, &workbook(), &o).unwrap_err().to_string();
    assert!(e.contains("card names"), "{e}");
    let mut o = options();
    o.columns.remove(1);
    assert!(import_sheet(&t.p, &workbook(), &o).is_err());
    let mut o = options();
    o.columns.extend(columns(&[(8, "field:text")]));
    assert!(import_sheet(&t.p, &workbook(), &o).is_err());
}
