//! Optional demo content: simple, clearly marked example items in every
//! setup category plus a handful of cards, so a new game has something to
//! copy from. Everything here is ordinary project data flagged `is_demo`;
//! it can be edited (which makes it the user's own) or removed.

use super::model::SetupKind;
use super::ruleset::{self, ImportOptions, ImportReport};
use super::{delete_item_tx, list_items};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::project::Project;
use rusqlite::Transaction;
use serde::Serialize;
use std::path::Path;

pub const DEMO_JSON: &str = include_str!("../../demo/demo.json");

pub fn demo_file() -> CoreResult<ruleset::RulesetFile> {
    ruleset::parse(DEMO_JSON.as_bytes(), Path::new("demo.json"))
}

/// Add the demo content. Items already present (same id or name) are kept as
/// they are. Game rules are only added when the project has none.
pub fn add(project: &Project) -> CoreResult<ImportReport> {
    let file = demo_file()?;
    let opts = ImportOptions { replace_existing: false, include_rules: true, replace_rules: false };
    project.db().with_transaction(|tx| ruleset::import_tx(tx, &file, opts, true))
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalReport {
    pub removed: Vec<String>,
    /// Demo items kept because the user's own content still uses them.
    pub kept: Vec<String>,
    pub rules_removed: bool,
}

/// Remove every demo item that nothing of the user's depends on. Demo items
/// the user edited are no longer demo items and are never touched.
pub fn remove(project: &Project, confirmed: bool) -> CoreResult<RemovalReport> {
    if !confirmed {
        return Err(CoreError::Cancelled("removing demo content needs confirmation".into()));
    }
    project.db().with_transaction(remove_tx)
}

fn remove_pass(tx: &Transaction<'_>, report: &mut RemovalReport) -> CoreResult<bool> {
    let mut progress = false;
    for kind in [
        SetupKind::CardType,
        SetupKind::Requirement,
        SetupKind::Keyword,
        SetupKind::Element,
        SetupKind::Resource,
        SetupKind::Rarity,
        SetupKind::Template,
    ] {
        for item in list_items(tx, kind)?.into_iter().filter(|i| i.is_demo) {
            tx.execute_batch("SAVEPOINT demo_remove")?;
            match delete_item_tx(tx, kind, &item.id) {
                Ok(_) => {
                    tx.execute_batch("RELEASE demo_remove")?;
                    report.removed.push(format!("{} \"{}\"", kind.label(), item.name));
                    progress = true;
                }
                Err(CoreError::Validation(_)) => tx.execute_batch("ROLLBACK TO demo_remove; RELEASE demo_remove")?,
                Err(e) => return Err(e),
            }
        }
    }
    Ok(progress)
}

fn remove_tx(tx: &Transaction<'_>) -> CoreResult<RemovalReport> {
    let mut report = RemovalReport::default();
    let cards = tx.execute("DELETE FROM cards WHERE is_demo = 1", [])?;
    if cards > 0 {
        report.removed.push(format!("{cards} demo cards"));
    }
    while remove_pass(tx, &mut report)? {}

    // Demo rules go too, unless something left over still uses their zones or phases.
    let demo_rules: i64 = tx.query_row("SELECT count(*) FROM game_rules WHERE is_demo = 1", [], |r| r.get(0))?;
    if demo_rules > 0 {
        let state = super::refs::State::load(tx)?;
        let needs_rules = super::refs::collect(&state).into_iter().any(|r| {
            r.from.source_kind != "rules"
                && matches!(r.target, super::refs::Target::Zone(_) | super::refs::Target::Phase(_))
        });
        if !needs_rules {
            tx.execute("DELETE FROM game_rules WHERE id = 1", [])?;
            report.rules_removed = true;
            while remove_pass(tx, &mut report)? {}
        }
    }
    for kind in SetupKind::ALL {
        for item in list_items(tx, kind)?.into_iter().filter(|i| i.is_demo) {
            report.kept.push(format!("{} \"{}\"", kind.label(), item.name));
        }
    }
    Database::audit(tx, "demo.remove", "demo", &serde_json::json!({ "removed": report.removed.len(), "kept": report.kept.len() }))?;
    Ok(report)
}
