//! Cards from any spreadsheet: Excel workbooks (which Google Sheets and
//! LibreOffice also save) and text files with commas, semicolons or tabs.
//!
//! The creator says which column becomes which field, so the file needs no
//! special headings. Unlike a Homebrew CSV, a row that names a card already
//! in the project changes only the fields that have a column; everything else
//! on the card (abilities, look, notes) stays.

use super::card_io::{
    preview_or_commit, read_bytes, CardImportReport, NameTable, Resolver, RowProblem, MAX_ROWS,
};
use super::cards::{self, CardInput};
use super::model::*;
use super::refs::State;
use crate::error::{CoreError, CoreResult};
use crate::project::Project;
use calamine::{Data, DataRef, Reader, SheetType, SheetVisible, Xlsx};
use rusqlite::Transaction;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

const MAX_COLUMNS: usize = 300;
const MAX_CELLS: usize = 3_000_000;
/// A workbook is a ZIP file; refuse one that unpacks to more than this.
const MAX_UNPACKED: u64 = 400 * 1024 * 1024;
/// Rows searched for the headings when the caller does not say.
const HEADER_SEARCH: usize = 20;
const SAMPLE_ROWS: usize = 5;

type Rows = Vec<Vec<String>>;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetPreview {
    /// Names of the workbook's sheets; one for a text file.
    pub sheets: Vec<String>,
    pub sheet: usize,
    /// 1-based row the headings are in.
    pub header_row: usize,
    pub headers: Vec<String>,
    /// The first rows below the headings.
    pub sample: Rows,
    /// Rows below the headings that are not empty.
    pub rows: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExistingCard {
    /// Leave cards that are already in the project alone.
    #[default]
    Keep,
    /// Change the fields that have a column.
    Update,
    /// Always add a new card.
    Add,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetColumn {
    /// 0-based column of the sheet.
    pub column: usize,
    /// "name", "type", "id" or "field:<key>".
    pub target: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetImport {
    #[serde(default)]
    pub sheet: usize,
    pub header_row: usize,
    pub columns: Vec<SheetColumn>,
    /// Card type of rows without one of their own.
    #[serde(default)]
    pub card_type_id: Option<String>,
    #[serde(default)]
    pub existing: ExistingCard,
    /// False: preview only, nothing is written.
    #[serde(default)]
    pub commit: bool,
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::Validation(message.into())
}

// ----------------------------------------------------------------- reading

/// A number the way people write it: no ".0" on whole numbers.
fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 9e15 {
        format!("{}", n as i64)
    } else {
        // Sums in a sheet carry noise in the last digits (0.30000000000000004).
        let rounded = (n * 1e9).round() / 1e9;
        format!("{rounded}")
    }
}

fn cell_text(d: &Data) -> String {
    match d {
        Data::String(s) => s.trim().to_string(),
        Data::Float(n) => number(*n),
        Data::Int(n) => n.to_string(),
        Data::Bool(b) => if *b { "yes" } else { "no" }.into(),
        Data::DateTime(t) if t.is_datetime() => {
            let (y, m, d, ..) = t.to_ymd_hms_milli();
            format!("{y:04}-{m:02}-{d:02}")
        }
        Data::DateTime(t) => number(t.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        // "#REF!" and the like say nothing about the card.
        _ => String::new(),
    }
}

fn too_large() -> CoreError {
    invalid(format!(
        "this sheet is too large (at most {MAX_ROWS} rows and {MAX_COLUMNS} columns)"
    ))
}

fn read_workbook(bytes: Vec<u8>, sheet: usize) -> CoreResult<(Vec<String>, Rows)> {
    let bad = |e: String| invalid(format!("this Excel file could not be read: {e}"));
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes.as_slice())).map_err(|e| bad(e.to_string()))?;
    let mut unpacked = 0u64;
    for i in 0..zip.len() {
        unpacked =
            unpacked.saturating_add(zip.by_index_raw(i).map_err(|e| bad(e.to_string()))?.size());
    }
    if unpacked > MAX_UNPACKED {
        return Err(invalid("this Excel file is too large"));
    }
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
    let names: Vec<String> = book
        .sheets_metadata()
        .iter()
        .filter(|s| s.typ == SheetType::WorkSheet && s.visible == SheetVisible::Visible)
        .map(|s| s.name.clone())
        .collect();
    let name = names
        .get(sheet)
        .ok_or_else(|| invalid("this file has no such sheet"))?;
    // Cell by cell: one stray cell in the last row and column would make the
    // whole grid take gigabytes.
    let mut reader = book
        .worksheet_cells_reader(name)
        .map_err(|e| bad(e.to_string()))?;
    let mut rows: Rows = vec![];
    let mut cells = 0;
    while let Some(c) = reader.next_cell().map_err(|e| bad(e.to_string()))? {
        let (row, col) = c.get_position();
        let text = cell_text(&match c.get_value() {
            DataRef::SharedString(s) => Data::String(s.to_string()),
            other => Data::from(other.clone()),
        });
        if text.is_empty() {
            continue;
        }
        let (row, col) = (row as usize, col as usize);
        if row > MAX_ROWS + HEADER_SEARCH || col >= MAX_COLUMNS {
            return Err(too_large());
        }
        if rows.len() <= row {
            rows.resize(row + 1, vec![]);
        }
        let r = &mut rows[row];
        if r.len() <= col {
            cells += col + 1 - r.len();
            if cells > MAX_CELLS {
                return Err(too_large());
            }
            r.resize(col + 1, String::new());
        }
        r[col] = text;
    }
    Ok((names, rows))
}

/// Text in whatever way Excel saved it: UTF-8, UTF-16 or Windows-1252.
fn decode(bytes: &[u8]) -> String {
    if let Some(b) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b
            .iter()
            .map(|c| match c {
                0x80..=0x9F => WINDOWS_1252[(c - 0x80) as usize],
                _ => *c as char,
            })
            .collect(),
    }
}

/// Windows-1252 0x80 to 0x9F; the rest is the same as Unicode.
const WINDOWS_1252: [char; 32] = [
    '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
];

/// The character between columns: the one the first line has most of, not
/// counting quoted text.
fn delimiter(text: &str) -> u8 {
    let mut counts = [0usize; 3];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted && counts.iter().any(|n| *n > 0) => break,
            ',' if !quoted => counts[0] += 1,
            ';' if !quoted => counts[1] += 1,
            '\t' if !quoted => counts[2] += 1,
            _ => {}
        }
    }
    let most = *counts.iter().max().unwrap_or(&0);
    b",;\t"[counts.iter().position(|n| *n == most).unwrap_or(0)]
}

fn read_text(bytes: &[u8]) -> CoreResult<Rows> {
    let text = decode(bytes);
    if text.contains('\0') {
        return Err(invalid(
            "this is not a spreadsheet Homebrew can read; save it as an Excel workbook (.xlsx) or CSV",
        ));
    }
    let mut r = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .delimiter(delimiter(&text))
        .from_reader(text.as_bytes());
    let mut rows: Rows = vec![];
    let mut cells = 0;
    for rec in r.records() {
        let rec = rec.map_err(|e| invalid(format!("the file could not be read: {e}")))?;
        // The reader skips empty lines; put them back so that row numbers are
        // the ones a spreadsheet shows.
        let from = rec.position().map_or(0, |p| p.byte() as usize);
        let blank = text
            .get(from..)
            .unwrap_or_default()
            .bytes()
            .take_while(|b| matches!(b, b'\r' | b'\n'))
            .filter(|b| *b == b'\n')
            .count();
        rows.resize(rows.len() + blank.min(MAX_ROWS), vec![]);
        cells += rec.len();
        if rows.len() > MAX_ROWS + HEADER_SEARCH || rec.len() > MAX_COLUMNS || cells > MAX_CELLS {
            return Err(too_large());
        }
        rows.push(rec.iter().map(|c| c.trim().to_string()).collect());
    }
    Ok(rows)
}

fn read_rows(path: &Path, sheet: usize) -> CoreResult<(Vec<String>, Rows)> {
    let bytes = read_bytes(path)?;
    if bytes.starts_with(b"PK") {
        let ods = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ods"));
        if !ods {
            return read_workbook(bytes, sheet);
        }
    }
    if bytes.starts_with(b"PK") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err(invalid(
            "save this file as an Excel workbook (.xlsx) or CSV first; this older or different kind can not be read",
        ));
    }
    Ok((vec![String::new()], read_text(&bytes)?))
}

/// The headings are the first row with two or more cells filled in, so a
/// title above the table is passed over.
fn find_header(rows: &Rows) -> usize {
    let filled = |r: &Vec<String>| r.iter().filter(|c| !c.is_empty()).count();
    let top = &rows[..rows.len().min(HEADER_SEARCH)];
    top.iter()
        .position(|r| filled(r) > 1)
        .or_else(|| rows.iter().position(|r| filled(r) > 0))
        .unwrap_or(0)
}

/// What is in a spreadsheet file, for choosing the columns.
pub fn read_sheet(
    path: &Path,
    sheet: usize,
    header_row: Option<usize>,
) -> CoreResult<SheetPreview> {
    let (sheets, rows) = read_rows(path, sheet)?;
    let header = match header_row {
        Some(n) => n.max(1) - 1,
        None => find_header(&rows),
    };
    let below = rows.get(header + 1..).unwrap_or_default();
    let used = |r: &&Vec<String>| r.iter().any(|c| !c.is_empty());
    let width = rows
        .iter()
        .skip(header)
        .map(|r| r.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1))
        .max()
        .unwrap_or(0);
    let mut headers = rows.get(header).cloned().unwrap_or_default();
    headers.resize(width, String::new());
    Ok(SheetPreview {
        sheets,
        sheet,
        header_row: header + 1,
        headers,
        sample: below
            .iter()
            .filter(used)
            .take(SAMPLE_ROWS)
            .map(|r| {
                let mut r = r.clone();
                r.resize(width, String::new());
                r
            })
            .collect(),
        rows: below.iter().filter(used).count(),
    })
}

// --------------------------------------------------------------- importing

/// Read a cell for a field, taking commas between the entries of a list as
/// well as the usual semicolons.
pub(super) fn read_cell(
    r: &Resolver<'_>,
    f: &FieldDef,
    cell: &str,
) -> Result<Option<Value>, String> {
    let list = f.multiple || matches!(f.kind, FieldKind::Keywords | FieldKind::Requirements);
    let first = r.parse_cell(f, cell);
    if first.is_err() && list && cell.contains([',', '\n']) {
        if let Ok(v) = r.parse_cell(f, &cell.replace([',', '\n'], ";")) {
            return Ok(v);
        }
    }
    first
}

/// Preview or perform an import of a spreadsheet with chosen columns.
pub fn import_sheet(
    project: &Project,
    path: &Path,
    opts: &SheetImport,
) -> CoreResult<CardImportReport> {
    let one = |target: &str| -> CoreResult<Option<usize>> {
        let mut found = opts.columns.iter().filter(|c| c.target == target);
        let first = found.next().map(|c| c.column);
        if found.next().is_some() {
            return Err(invalid(format!(
                "two columns are both used for \"{target}\""
            )));
        }
        Ok(first)
    };
    let name_col = one("name")?.ok_or_else(|| invalid("choose the column with the card names"))?;
    let (type_col, id_col) = (one("type")?, one("id")?);
    let mut fields: Vec<(usize, &str)> = vec![];
    for c in &opts.columns {
        if let Some(f) = c.target.strip_prefix("field:") {
            one(&c.target)?;
            fields.push((c.column, f));
        }
    }
    if type_col.is_none() && opts.card_type_id.is_none() {
        return Err(invalid("choose the card type, or the column that says it"));
    }
    let (_, rows) = read_rows(path, opts.sheet)?;
    preview_or_commit(project, opts.commit, |tx| {
        import_rows(tx, &rows, opts, name_col, type_col, id_col, &fields)
    })
}

fn import_rows(
    tx: &Transaction<'_>,
    rows: &Rows,
    opts: &SheetImport,
    name_col: usize,
    type_col: Option<usize>,
    id_col: Option<usize>,
    fields: &[(usize, &str)],
) -> CoreResult<CardImportReport> {
    let state = State::load(tx)?;
    let resolver = Resolver::new(tx, &state, NameTable::default())?;
    let mut report = CardImportReport {
        format: "sheet".into(),
        ..Default::default()
    };
    // The cards there were before this import, by type and name.
    let mut by_name: HashMap<(&str, String), Vec<&Card>> = HashMap::new();
    for c in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
        by_name
            .entry((c.card_type_id.as_str(), c.name.trim().to_lowercase()))
            .or_default()
            .push(c);
    }
    let mut changed_by: HashMap<&str, usize> = HashMap::new();
    let mut ignored: Vec<(usize, String, usize)> = vec![];

    for (i, row) in rows.iter().enumerate().skip(opts.header_row) {
        if row.iter().all(|c| c.is_empty()) {
            continue;
        }
        let cell = |c: usize| row.get(c).map_or("", String::as_str);
        let name = cell(name_col).to_string();
        report.total += 1;
        let problems = &mut report.problems;
        let mut problem = |message: String| {
            problems.push(RowProblem {
                row: i + 1,
                name: name.clone(),
                message,
            })
        };
        if name.is_empty() {
            problem("no name in this row".into());
            continue;
        }
        let own_type = type_col.map(cell).filter(|t| !t.is_empty());
        let type_id = match (own_type, &opts.card_type_id) {
            (Some(t), _) => match resolver.resolve(SetupKind::CardType, t) {
                Some(id) => id,
                None => {
                    problem(format!("no card type matches \"{t}\""));
                    continue;
                }
            },
            (None, Some(t)) if state.card_type(t).is_some() => t.clone(),
            _ => {
                problem("no card type in this row".into());
                continue;
            }
        };
        let ty = state.card_type(&type_id).expect("resolved type exists");

        let mut existing: Option<&Card> = None;
        if opts.existing != ExistingCard::Add {
            let id = id_col.map(cell).filter(|s| !s.is_empty());
            existing = id.and_then(|id| {
                state
                    .cards
                    .iter()
                    .find(|c| c.id == id && c.deleted_at.is_none())
            });
            if existing.is_none() {
                match by_name.get(&(type_id.as_str(), name.to_lowercase())) {
                    Some(list) if list.len() > 1 && opts.existing == ExistingCard::Update => {
                        problem(format!(
                            "{} cards have this name, so it is not clear which one to change",
                            list.len()
                        ));
                        continue;
                    }
                    Some(list) => existing = list.first().copied(),
                    None => {}
                }
            }
        }
        if existing.is_some() && opts.existing == ExistingCard::Keep {
            report.skipped.push(name.clone());
            continue;
        }
        if let Some(c) = existing {
            if c.card_type_id != type_id {
                problem("this card has another card type in the project".into());
                continue;
            }
            if let Some(other) = changed_by.insert(&c.id, i + 1) {
                problem(format!("row {other} is for the same card"));
                continue;
            }
        }

        let mut values = existing.map_or_else(Map::new, |c| c.values.clone());
        let mut errors = vec![];
        for (col, key) in fields {
            let text = cell(*col);
            let Some(f) = ty.fields.iter().find(|f| f.id == *key) else {
                if !text.is_empty() {
                    match ignored
                        .iter_mut()
                        .find(|(c, t, _)| c == col && *t == type_id)
                    {
                        Some(x) => x.2 += 1,
                        None => ignored.push((*col, type_id.clone(), 1)),
                    }
                }
                continue;
            };
            match read_cell(&resolver, f, text) {
                Ok(Some(v)) => {
                    values.insert(f.id.clone(), v);
                }
                Ok(None) => {
                    values.remove(&f.id);
                }
                Err(e) => errors.push(format!("{}: {e}", f.label)),
            }
        }
        if !errors.is_empty() {
            problem(errors.join("; "));
            continue;
        }
        let input = CardInput::values_only(
            existing.map(|c| c.id.clone()),
            type_id,
            name.clone(),
            values,
        );
        tx.execute_batch("SAVEPOINT import_row")?;
        match cards::save_with_state(tx, &state, input, false) {
            Ok(_) => {
                tx.execute_batch("RELEASE import_row")?;
                if existing.is_some() {
                    report.replaced += 1;
                } else {
                    report.added += 1;
                }
            }
            Err(e) => {
                tx.execute_batch("ROLLBACK TO import_row; RELEASE import_row")?;
                problem(
                    e.to_string()
                        .trim_start_matches("validation failed: ")
                        .to_string(),
                );
            }
        }
    }
    let headers = opts.header_row.checked_sub(1).and_then(|h| rows.get(h));
    for (col, ty, n) in ignored {
        let head = headers.and_then(|h| h.get(col)).map_or("", String::as_str);
        report.warnings.push(format!(
            "{} has no field for column \"{head}\", so it was left out of {n} {}",
            state
                .name_of(SetupKind::CardType, &ty)
                .unwrap_or("The card type"),
            if n == 1 { "row" } else { "rows" }
        ));
    }
    crate::db::Database::audit(
        tx,
        "cards.import",
        "sheet",
        &serde_json::json!({ "added": report.added, "changed": report.replaced, "problems": report.problems.len(), "commit": opts.commit }),
    )?;
    Ok(report)
}
