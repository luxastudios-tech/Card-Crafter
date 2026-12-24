//! Optional demo content: simple, clearly marked example items in every
//! setup category plus a handful of cards, so a new game has something to
//! copy from. Everything here is ordinary project data flagged `is_demo`;
//! it can be edited (which makes it the user's own) or removed.

use super::model::SetupKind;
use super::ruleset::{self, ImportReport};
use super::{delete_item_tx, list_items};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::project::Project;
use rusqlite::Transaction;
use serde::Serialize;
use std::path::Path;

pub const DEMO_JSON: &str = include_str!("../../demo/demo.json");

pub const DEMO_DECKS_JSON: &str = include_str!("../../demo/decks.json");

/// A ready-made card list for the demo cards (one per element), so the test
/// bench can start a match straight away. Saved decks arrive with the deck
/// builder (Phase 6); until then these are only offered by the bench.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DemoDeck {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cards: Vec<DeckEntry>,
    /// The deck's leader card, for games with a leader rule.
    #[serde(default)]
    pub leader_id: Option<String>,
    /// Primary or secondary deck.
    #[serde(default)]
    pub kind: crate::decks::DeckKind,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeckEntry {
    pub card_id: String,
    pub count: u32,
}

impl DemoDeck {
    /// One card id per copy.
    pub fn card_ids(&self) -> Vec<String> {
        self.cards
            .iter()
            .flat_map(|e| std::iter::repeat_n(e.card_id.clone(), e.count as usize))
            .collect()
    }
}

pub fn decks() -> Vec<DemoDeck> {
    serde_json::from_str(DEMO_DECKS_JSON).expect("demo/decks.json is valid")
}

/// A resource as the demo content defines it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DemoResource {
    pub id: String,
    pub name: String,
    pub data: super::model::ResourceData,
}

/// The demo content's resources, for the "demo settings" resource mode.
/// Parsed once.
pub fn resources() -> &'static [DemoResource] {
    static LIST: std::sync::OnceLock<Vec<DemoResource>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let Ok(file) = demo_file() else {
            return vec![];
        };
        file.items
            .into_iter()
            .filter(|i| i.kind == SetupKind::Resource)
            .filter_map(|i| {
                Some(DemoResource {
                    data: serde_json::from_value(i.data).ok()?,
                    id: i.id,
                    name: i.name,
                })
            })
            .collect()
    })
}

/// Demo card names by demo card id.
pub fn card_names() -> std::collections::HashMap<String, String> {
    let d: serde_json::Value = serde_json::from_str(DEMO_JSON).expect("demo/demo.json is valid");
    d["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some((
                c["id"].as_str()?.to_string(),
                c["name"].as_str()?.to_string(),
            ))
        })
        .collect()
}

pub fn demo_file() -> CoreResult<ruleset::RulesetFile> {
    ruleset::parse(DEMO_JSON.as_bytes(), Path::new("demo.json"))
}

/// Add the demo content. It is installed as the built-in addon
/// `cardforge.demo` (see `addons::demo`). Items already present with the same
/// name are kept as they are, game rules are only added when the project has
/// none, and adding the demo twice adds nothing the second time.
pub fn add(project: &Project) -> CoreResult<ImportReport> {
    let r = super::ready::with_demo_rules(project, || crate::addons::demo::add(project))?;
    Ok(ImportReport {
        added: r.added,
        replaced: r.replaced,
        kept_existing: r.used_existing,
        rules: match r.rules.as_str() {
            "Game rules installed." => "Game rules imported.".into(),
            other => other.to_string(),
        },
        cards_added: r.cards_added,
        cards_skipped: r.cards_skipped,
        warnings: r.warnings,
    })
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
        return Err(CoreError::Cancelled(
            "removing demo content needs confirmation".into(),
        ));
    }
    project.db().with_transaction(remove_tx)
}

fn remove_pass(tx: &Transaction<'_>, report: &mut RemovalReport) -> CoreResult<bool> {
    let mut progress = false;
    for kind in [
        SetupKind::Scenario,
        SetupKind::AiOpponent,
        SetupKind::CardType,
        SetupKind::VisualEffect,
        SetupKind::Requirement,
        SetupKind::Keyword,
        SetupKind::Element,
        SetupKind::Resource,
        SetupKind::Rarity,
        SetupKind::CardSet,
        SetupKind::Template,
    ] {
        for item in list_items(tx, kind)?.into_iter().filter(|i| i.is_demo) {
            tx.execute_batch("SAVEPOINT demo_remove")?;
            match delete_item_tx(tx, kind, &item.id) {
                Ok(_) => {
                    tx.execute_batch("RELEASE demo_remove")?;
                    report
                        .removed
                        .push(format!("{} \"{}\"", kind.label(), item.name));
                    progress = true;
                }
                Err(CoreError::Validation(_)) => {
                    tx.execute_batch("ROLLBACK TO demo_remove; RELEASE demo_remove")?
                }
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
    let demo_rules: i64 = tx.query_row(
        "SELECT count(*) FROM game_rules WHERE is_demo = 1",
        [],
        |r| r.get(0),
    )?;
    if demo_rules > 0 {
        let state = super::refs::State::load(tx)?;
        let needs_rules = super::refs::collect(&state)
            .into_iter()
            .any(|r| r.from.source_kind != "rules" && r.target.in_rules());
        if !needs_rules {
            let left = super::load_rules_row(tx)?.and_then(super::ready::after_demo);
            tx.execute("DELETE FROM game_rules WHERE id = 1", [])?;
            if let Some(rules) = left {
                super::save_rules_tx(tx, &rules, false)?;
            }
            report.rules_removed = true;
            while remove_pass(tx, &mut report)? {}
        }
    }
    for kind in SetupKind::ALL {
        for item in list_items(tx, kind)?.into_iter().filter(|i| i.is_demo) {
            report
                .kept
                .push(format!("{} \"{}\"", kind.label(), item.name));
        }
    }
    crate::addons::demo::forget_removed(tx)?;
    Database::audit(
        tx,
        "demo.remove",
        "demo",
        &serde_json::json!({ "removed": report.removed.len(), "kept": report.kept.len() }),
    )?;
    Ok(report)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromoteReport {
    /// Setup items (card types, elements, templates, ...) that became the project's own.
    pub items: usize,
    pub cards: usize,
    pub decks: usize,
    pub rules: bool,
}

/// Keep the demo content: every demo item, card, deck and the demo rules
/// become ordinary project content, edited or not. They lose the demo mark,
/// so **Remove demo content** no longer removes them and demo updates no
/// longer change them (the project stops tracking the built-in demo addon).
/// Adding the demo content again later adds nothing that has the same name.
pub fn promote(project: &Project, confirmed: bool) -> CoreResult<PromoteReport> {
    if !confirmed {
        return Err(CoreError::Cancelled(
            "keeping the demo content needs confirmation".into(),
        ));
    }
    project.db().with_transaction(|tx| {
        let mut report = PromoteReport::default();
        for kind in super::model::SetupKind::ALL {
            report.items += tx.execute(
                &format!("UPDATE {} SET is_demo = 0 WHERE is_demo = 1", kind.table()),
                [],
            )?;
        }
        report.cards = tx.execute("UPDATE cards SET is_demo = 0 WHERE is_demo = 1", [])?;
        report.decks = tx.execute("UPDATE decks SET is_demo = 0 WHERE is_demo = 1", [])?;
        report.rules = tx.execute("UPDATE game_rules SET is_demo = 0 WHERE is_demo = 1", [])? > 0;
        tx.execute(
            "DELETE FROM addons WHERE id = ?1",
            [crate::addons::demo::DEMO_ADDON_ID],
        )?;
        Database::audit(
            tx,
            "demo.promote",
            "demo",
            &serde_json::to_value(&report).unwrap_or_default(),
        )?;
        Ok(report)
    })
}
