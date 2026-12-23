//! The spreadsheet view of the card library: cards of one type as rows of
//! text, and saving changed cells. Cells read and write exactly like the
//! columns of a CSV file, so a table can go to a spreadsheet and back.

use super::card_io::{csv_value, NameTable, Resolver};
use super::cards::{self, CardInput, CardQuery};
use super::model::*;
use super::refs::State;
use super::sheet::read_cell;
use crate::error::{CoreError, CoreResult};
use crate::project::Project;
use rusqlite::Transaction;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// Column of the card's name. Fields never have this id: `$` is not allowed.
pub const NAME: &str = "$name";
const MAX_EDITS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GridColumn {
    pub id: String,
    pub label: String,
    pub kind: Option<FieldKind>,
    pub required: bool,
    /// False for what a cell can not hold, such as abilities and artwork.
    pub editable: bool,
    /// What can be typed, for a cell with fixed choices.
    pub options: Vec<String>,
    /// More than one entry fits, with `;` between them.
    pub many: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GridRow {
    pub id: String,
    /// Text by column id; columns without text are left out.
    pub cells: BTreeMap<String, String>,
    /// The asset shown in each picture column.
    pub images: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grid {
    pub columns: Vec<GridColumn>,
    pub rows: Vec<GridRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellEdit {
    /// What the cell said when it was changed.
    pub was: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowEdit {
    pub id: String,
    pub cells: BTreeMap<String, CellEdit>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellProblem {
    pub id: String,
    /// `None`: the card as a whole.
    pub column: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GridReport {
    pub problems: Vec<CellProblem>,
    /// Ids of the cards without a problem: saved when asked to commit.
    pub fine: Vec<String>,
}

fn editable(kind: FieldKind) -> bool {
    !matches!(
        kind,
        FieldKind::Abilities | FieldKind::Image | FieldKind::XValue
    )
}

fn column(f: &FieldDef, s: &State) -> GridColumn {
    fn names<T>(l: &[(SetupItem, T)]) -> Vec<String> {
        l.iter().map(|(i, _)| i.name.clone()).collect()
    }
    let options = match f.kind {
        FieldKind::Element => names(&s.elements),
        FieldKind::Rarity => names(&s.rarities),
        FieldKind::CardSet => names(&s.card_sets),
        FieldKind::Keywords => names(&s.keywords),
        FieldKind::Requirements => names(&s.requirements),
        FieldKind::Choice => f.options.clone(),
        FieldKind::Boolean => vec!["yes".into(), "no".into()],
        _ => vec![],
    };
    GridColumn {
        id: f.id.clone(),
        label: f.label.clone(),
        kind: Some(f.kind),
        required: f.required,
        editable: editable(f.kind),
        options,
        many: f.multiple
            || matches!(
                f.kind,
                FieldKind::Keywords
                    | FieldKind::Requirements
                    | FieldKind::Tags
                    | FieldKind::Cost
                    | FieldKind::ElementCost
            ),
    }
}

/// What a cell says about a field of a card.
fn cell_text(f: &FieldDef, card: &Card, s: &State, assets: &HashMap<String, String>) -> String {
    let Some(v) = card.values.get(&f.id) else {
        return String::new();
    };
    match f.kind {
        FieldKind::Abilities => v
            .as_array()
            .map(|l| {
                l.iter()
                    .enumerate()
                    .map(
                        |(i, a)| match a.get("name").and_then(Value::as_str).map(str::trim) {
                            Some(n) if !n.is_empty() => n.to_string(),
                            _ => format!("Ability {}", i + 1),
                        },
                    )
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default(),
        FieldKind::XValue if v.is_null() => String::new(),
        FieldKind::XValue => "Set".into(),
        _ => csv_value(f, v, s, assets),
    }
}

/// The cards of one type matching `q`, in its order, as a table.
pub fn load(project: &Project, type_id: &str, q: &CardQuery) -> CoreResult<Grid> {
    let list = cards::list(
        project.db(),
        &CardQuery {
            card_type_id: None,
            card_type_ids: vec![type_id.to_string()],
            offset: 0,
            limit: None,
            ..q.clone()
        },
    )?;
    let conn = project.db().conn();
    let state = State::load_setup(&conn)?;
    let ty = state
        .card_type(type_id)
        .ok_or_else(|| CoreError::NotFound(format!("card type {type_id}")))?;
    let assets: HashMap<String, String> = conn
        .prepare("SELECT id, original_filename FROM assets")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut columns = vec![GridColumn {
        id: NAME.into(),
        label: "Name".into(),
        kind: None,
        required: true,
        editable: true,
        options: vec![],
        many: false,
    }];
    columns.extend(ty.fields.iter().map(|f| column(f, &state)));
    let rows = list
        .iter()
        .map(|c| {
            let mut cells = BTreeMap::from([(NAME.to_string(), c.name.clone())]);
            let mut images = BTreeMap::new();
            for f in &ty.fields {
                let t = cell_text(f, c, &state, &assets);
                if !t.is_empty() {
                    cells.insert(f.id.clone(), t);
                }
                if let (FieldKind::Image, Some(Value::String(a))) = (f.kind, c.values.get(&f.id)) {
                    images.insert(f.id.clone(), a.clone());
                }
            }
            GridRow {
                id: c.id.clone(),
                cells,
                images,
            }
        })
        .collect();
    Ok(Grid { columns, rows })
}

/// Check changed cells and, with `commit`, save the cards without a problem.
/// A card with one is left as it is; the others still save.
pub fn apply(project: &Project, edits: &[RowEdit], commit: bool) -> CoreResult<GridReport> {
    if edits.len() > MAX_EDITS {
        return Err(CoreError::Validation(format!(
            "at most {MAX_EDITS} cards can be changed at once"
        )));
    }
    let mut report = GridReport::default();
    let outcome = project.db().with_transaction(|tx| {
        apply_tx(tx, edits, &mut report)?;
        if commit {
            Ok(())
        } else {
            Err(CoreError::Cancelled("check only".into()))
        }
    });
    match outcome {
        Err(CoreError::Cancelled(_)) if !commit => Ok(report),
        Err(e) => Err(e),
        Ok(()) => Ok(report),
    }
}

fn apply_tx(tx: &Transaction<'_>, edits: &[RowEdit], report: &mut GridReport) -> CoreResult<()> {
    let state = State::load_setup(tx)?;
    let resolver = Resolver::new(tx, &state, NameTable::default())?;
    let no_assets = HashMap::new();
    for e in edits {
        let mut problems: Vec<(Option<String>, String)> = vec![];
        let Some(card) = cards::get_tx(tx, &e.id)?.filter(|c| c.deleted_at.is_none()) else {
            report.problems.push(CellProblem {
                id: e.id.clone(),
                column: None,
                message: "this card is not in the library any more".into(),
            });
            continue;
        };
        let Some(ty) = state.card_type(&card.card_type_id) else {
            report.problems.push(CellProblem {
                id: e.id.clone(),
                column: None,
                message: "its card type no longer exists".into(),
            });
            continue;
        };
        let mut name = card.name.clone();
        let mut values = card.values.clone();
        for (col, cell) in &e.cells {
            let mut bad = |m: String| problems.push((Some(col.clone()), m));
            let field = ty.fields.iter().find(|f| &f.id == col);
            let now = match field {
                Some(f) => cell_text(f, &card, &state, &no_assets),
                None if col == NAME => card.name.clone(),
                None => {
                    bad("this card's type does not have this field any more".into());
                    continue;
                }
            };
            if now != cell.was && now != cell.text {
                let now = if now.is_empty() { "nothing" } else { &now };
                bad(format!(
                    "this was changed somewhere else since and now says \"{now}\"; type it again to replace that"
                ));
                continue;
            }
            let Some(f) = field else {
                name = cell.text.trim().to_string();
                if name.is_empty() {
                    bad("a card needs a name".into());
                }
                continue;
            };
            if !editable(f.kind) {
                bad(format!(
                    "{} can only be changed in the card editor",
                    f.label
                ));
                continue;
            }
            match read_cell(&resolver, f, &cell.text) {
                Ok(Some(v)) => {
                    values.insert(f.id.clone(), v);
                }
                Ok(None) => {
                    values.remove(&f.id);
                }
                Err(m) => bad(m),
            }
        }
        if problems.is_empty() {
            // Check the values first: it lists every problem, not just one.
            if let Err(list) = cards::check_values(&state, ty, &values, false) {
                for m in list {
                    // The checks start with the field's label.
                    let column = ty
                        .fields
                        .iter()
                        .filter(|f| {
                            m.strip_prefix(f.label.as_str())
                                .is_some_and(|r| r.starts_with([' ', ':']))
                        })
                        .max_by_key(|f| f.label.len())
                        .map(|f| f.id.clone());
                    problems.push((column, m));
                }
            }
        }
        if problems.is_empty() {
            let input = CardInput {
                id: Some(card.id.clone()),
                card_type_id: card.card_type_id.clone(),
                name,
                values,
                parked: None,
                template_id: None,
                layout: None,
            };
            tx.execute_batch("SAVEPOINT one_card")?;
            match cards::save_with_state(tx, &state, input, false) {
                Ok(_) => report.fine.push(e.id.clone()),
                Err(CoreError::Validation(m)) => {
                    tx.execute_batch("ROLLBACK TO one_card")?;
                    problems.push((None, m));
                }
                Err(other) => return Err(other),
            }
            tx.execute_batch("RELEASE one_card")?;
        }
        report
            .problems
            .extend(problems.into_iter().map(|(column, message)| CellProblem {
                id: e.id.clone(),
                column,
                message,
            }));
    }
    Ok(())
}
