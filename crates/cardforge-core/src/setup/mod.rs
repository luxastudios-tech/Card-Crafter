//! Game setup: the per-project definition of a game system (card types,
//! elements, resources, keywords, summoning requirements, rarities and game
//! rules), plus card storage.
//!
//! Design:
//! * Every item kind has its own table with the same shape (see migration 2)
//!   and a typed JSON document from [`model`].
//! * All cross-references (a card type naming a requirement, a requirement
//!   naming a zone, a card naming an element, ...) are found by one function,
//!   [`refs::collect`]. Saving, deleting, usage lists and the setup check all
//!   use it, so the rules about what may point at what live in one place.
//! * Writes happen in a transaction and are checked against the resulting
//!   state before commit; a save that would leave a dangling reference is
//!   rolled back with a readable message.

pub mod ability;
pub mod artwork;
pub mod auto_text;
pub mod back;
pub mod board;
pub mod boss;
pub mod campaigns;
pub mod card_io;
pub mod cards;
pub mod checkpoints;
pub mod combat;
pub mod dates;
pub mod demo;
pub mod families;
pub mod frontend;
pub mod generator;
pub mod goals;
pub mod grid;
pub mod health;
pub mod history;
pub mod hub;
pub mod kits;
pub mod leader;
pub mod linked;
pub mod live;
pub mod living;
pub mod loading;
pub mod markets;
pub mod model;
pub mod motion;
pub mod opponent_copy;
pub mod opponents;
pub mod pack_filter;
pub mod progression;
pub mod ready;
pub mod refs;
pub mod ruleset;
pub mod runs;
pub mod scenario;
pub mod secret;
pub mod sheet;
pub mod sound;
pub mod states;
pub mod studio;
pub mod teams;
pub mod templates;
pub mod tournaments;
pub mod tutorial;
pub mod unlocks;
pub(crate) mod validate;
pub mod versions;
pub mod visuals;

use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use model::*;
use refs::{State, Target, Usage};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

pub use validate::{check_field_value, is_slug};

/// Everything the setup screens need, in one call.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupSnapshot {
    pub card_types: Vec<SetupItem>,
    pub elements: Vec<SetupItem>,
    pub resources: Vec<SetupItem>,
    pub keywords: Vec<SetupItem>,
    pub requirements: Vec<SetupItem>,
    pub rarities: Vec<SetupItem>,
    pub templates: Vec<SetupItem>,
    pub visual_effects: Vec<SetupItem>,
    /// Computer opponents (the AI Opponents section).
    pub ai_opponents: Vec<SetupItem>,
    /// Sets of cards the creator releases together.
    pub card_sets: Vec<SetupItem>,
    /// Boards set up by hand, to start matches from.
    pub scenarios: Vec<SetupItem>,
    /// Version, draft and usage status of each template.
    pub template_info: Vec<templates::TemplateInfo>,
    /// Published template versions needed to draw the project's cards.
    pub template_versions: Vec<TemplateVersion>,
    pub rules: GameRules,
    pub rules_configured: bool,
    pub card_count: i64,
    pub trash_count: i64,
    pub problems: Vec<Problem>,
    /// Imported icons (assets of kind "icons"), so card text can name one
    /// by its file name: `~fire.png~`.
    pub icons: Vec<IconName>,
    /// Artists of the project's pictures, by asset id (only pictures whose
    /// credit names one), so cards can print them.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub artists: std::collections::BTreeMap<String, String>,
    /// The demo content's resources, for the "demo settings" choice of the
    /// rules' resource modes.
    pub demo_resources: Vec<demo::DemoResource>,
}

/// An imported icon's asset id and file name.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IconName {
    pub id: String,
    pub file_name: String,
}

fn icon_names(conn: &rusqlite::Connection) -> CoreResult<Vec<IconName>> {
    let mut stmt = conn.prepare(
        "SELECT id, original_filename FROM assets WHERE kind = 'icons' ORDER BY imported_at, id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(IconName {
                id: r.get(0)?,
                file_name: r.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn artists(conn: &rusqlite::Connection) -> CoreResult<std::collections::BTreeMap<String, String>> {
    let mut stmt = conn.prepare(
        "SELECT id, json_extract(credit, '$.artist') FROM assets
         WHERE credit IS NOT NULL AND mime LIKE 'image/%' AND json_extract(credit, '$.artist') IS NOT NULL",
    )?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Something in the setup that needs attention (for example a reference to
/// an item that no longer exists).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub source: String,
    pub message: String,
}

/// What the UI sends to create or update an item.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemInput {
    /// `None` creates a new item.
    pub id: Option<String>,
    pub name: String,
    pub data: serde_json::Value,
}

pub fn snapshot(db: &Database) -> CoreResult<SetupSnapshot> {
    let conn = db.conn();
    let list = |k| list_items(&conn, k);
    let (rules, rules_configured) = (
        load_rules_row(&conn)?.unwrap_or_default(),
        ready::rules_to_play(&conn)?.is_some(),
    );
    let card_count: i64 = conn.query_row(
        "SELECT count(*) FROM cards WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let trash_count: i64 = conn.query_row(
        "SELECT count(*) FROM cards WHERE deleted_at IS NOT NULL",
        [],
        |r| r.get(0),
    )?;
    let state = State::load(&conn)?;
    Ok(SetupSnapshot {
        card_types: list(SetupKind::CardType)?,
        elements: list(SetupKind::Element)?,
        resources: list(SetupKind::Resource)?,
        keywords: list(SetupKind::Keyword)?,
        requirements: list(SetupKind::Requirement)?,
        rarities: list(SetupKind::Rarity)?,
        templates: list(SetupKind::Template)?,
        visual_effects: list(SetupKind::VisualEffect)?,
        ai_opponents: list(SetupKind::AiOpponent)?,
        card_sets: list(SetupKind::CardSet)?,
        scenarios: list(SetupKind::Scenario)?,
        template_info: templates::info(&conn, &state)?,
        template_versions: templates::versions_in_use(&conn, &state)?,
        rules,
        rules_configured,
        card_count,
        trash_count,
        problems: check(&state),
        demo_resources: demo::resources().to_vec(),
        icons: icon_names(&conn)?,
        artists: artists(&conn)?,
    })
}

pub fn list_items(conn: &rusqlite::Connection, kind: SetupKind) -> CoreResult<Vec<SetupItem>> {
    let sql = format!(
        "SELECT id, name, sort_order, is_demo, data, created_at, updated_at FROM {} ORDER BY sort_order, name COLLATE NOCASE",
        kind.table()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |r| row_to_item(kind, r))?;
    rows.collect::<Result<Vec<_>, _>>()?.into_iter().collect()
}

fn row_to_item(kind: SetupKind, r: &rusqlite::Row<'_>) -> rusqlite::Result<CoreResult<SetupItem>> {
    let data: String = r.get(4)?;
    let id: String = r.get(0)?;
    Ok(serde_json::from_str(&data)
        .map_err(|e| {
            CoreError::Validation(format!(
                "stored {} {id} is not valid JSON: {e}",
                kind.label()
            ))
        })
        .map(|data| SetupItem {
            id: id.clone(),
            kind,
            name: r.get(1).unwrap_or_default(),
            sort_order: r.get(2).unwrap_or_default(),
            is_demo: r.get::<_, i64>(3).unwrap_or_default() != 0,
            data,
            created_at: r.get(5).unwrap_or_default(),
            updated_at: r.get(6).unwrap_or_default(),
        }))
}

pub fn get_item(
    conn: &rusqlite::Connection,
    kind: SetupKind,
    id: &str,
) -> CoreResult<Option<SetupItem>> {
    let sql = format!(
        "SELECT id, name, sort_order, is_demo, data, created_at, updated_at FROM {} WHERE id = ?1",
        kind.table()
    );
    match conn
        .query_row(&sql, [id], |r| row_to_item(kind, r))
        .optional()?
    {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// Create or update an item. Editing a demo item makes it the user's own
/// (it is no longer removed by "remove demo content").
pub fn save_item(project: &Project, kind: SetupKind, input: ItemInput) -> CoreResult<SetupItem> {
    project
        .db()
        .with_transaction(|tx| save_item_tx(tx, kind, input, false))
}

pub(crate) fn save_item_tx(
    tx: &Transaction<'_>,
    kind: SetupKind,
    input: ItemInput,
    demo: bool,
) -> CoreResult<SetupItem> {
    let name = validate::item_name(&input.name, kind.label())?;
    let mut data = input.data.clone();
    if matches!(kind, SetupKind::CardType | SetupKind::Keyword) {
        if let Some(rules) = load_rules_row(tx)? {
            linked::refresh(&rules, &mut data);
        }
    }
    let data = validate::item_data(kind, &data)?;
    let now = now_iso();
    let table = kind.table();

    let id = match &input.id {
        Some(id) => {
            validate::uuid(id)?;
            id.clone()
        }
        None => uuid::Uuid::new_v4().to_string(),
    };
    let clash: Option<String> = tx
        .query_row(
            &format!("SELECT id FROM {table} WHERE name = ?1 COLLATE NOCASE AND id <> ?2"),
            params![name, id],
            |r| r.get(0),
        )
        .optional()?;
    if clash.is_some() {
        return Err(CoreError::AlreadyExists(format!(
            "a {} named \"{name}\" already exists",
            kind.label()
        )));
    }

    let previous = get_item(tx, kind, &id)?;
    let exists = previous.is_some();
    if exists {
        tx.execute(
            &format!("UPDATE {table} SET name = ?2, data = ?3, is_demo = ?4, updated_at = ?5 WHERE id = ?1"),
            params![id, name, data.to_string(), demo as i64, now],
        )?;
    } else {
        if input.id.is_some() && !demo {
            // Updating something that was deleted meanwhile; treat as an error
            // rather than silently recreating it.
            return Err(CoreError::NotFound(format!("{} {id}", kind.label())));
        }
        let next: i64 = tx.query_row(
            &format!("SELECT coalesce(max(sort_order), -1) + 1 FROM {table}"),
            [],
            |r| r.get(0),
        )?;
        tx.execute(
            &format!(
                "INSERT INTO {table}(id, name, sort_order, is_demo, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)"
            ),
            params![id, name, next, demo as i64, data.to_string(), now],
        )?;
    }

    match kind {
        // A new template is published as version 1 right away, so cards can use it.
        SetupKind::Template if !exists => {
            templates::publish_tx(tx, &id, "")?;
        }
        SetupKind::CardType => {
            let ty: CardTypeData = serde_json::from_value(data.clone()).unwrap_or_default();
            cards::sync_type_cards(tx, &id, &ty)?;
            let before = previous
                .and_then(|p| serde_json::from_value::<CardTypeData>(p.data).ok())
                .and_then(|d| d.template_id);
            if before != ty.template_id && (exists || ty.template_id.is_some()) {
                templates::repin_type_cards(tx, &id, ty.template_id.as_deref())?;
            }
        }
        _ => {}
    }

    // Every reference this item makes must resolve (cards are not needed for that).
    let state = State::load_setup(tx)?;
    let broken: Vec<String> = refs::collect(&state)
        .into_iter()
        .filter(|r| r.from.is(kind, &id) && !state.resolves(&r.target))
        .map(|r| format!("{}: {}", r.from.detail, state.describe_missing(&r.target)))
        .collect();
    if !broken.is_empty() {
        return Err(CoreError::Validation(broken.join("; ")));
    }
    Database::audit(
        tx,
        if exists {
            "setup.update"
        } else {
            "setup.create"
        },
        &format!("{}:{id}", kind.table()),
        &serde_json::json!({ "name": name }),
    )?;
    get_item(tx, kind, &id)?.ok_or_else(|| CoreError::NotFound(id))
}

/// Everything that refers to an item.
pub fn usages(db: &Database, kind: SetupKind, id: &str) -> CoreResult<Vec<Usage>> {
    let conn = db.conn();
    let state = State::load(&conn)?;
    Ok(refs::usages_of(&state, &Target::Item(kind, id.to_string())))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteReport {
    pub deleted: String,
    /// Soft references that were cleaned up automatically.
    pub cleaned: Vec<String>,
}

/// Delete an item. Refused while anything still depends on it ("blocking"
/// usages). Soft references (an element relation, a rarity copy limit) are
/// removed automatically. The deleted item is kept in the audit log.
pub fn delete_item(
    project: &Project,
    kind: SetupKind,
    id: &str,
    confirmed: bool,
) -> CoreResult<DeleteReport> {
    if !confirmed {
        return Err(CoreError::Cancelled(format!(
            "deleting a {} needs confirmation",
            kind.label()
        )));
    }
    project
        .db()
        .with_transaction(|tx| delete_item_tx(tx, kind, id))
}

pub(crate) fn delete_item_tx(
    tx: &Transaction<'_>,
    kind: SetupKind,
    id: &str,
) -> CoreResult<DeleteReport> {
    let item = get_item(tx, kind, id)?
        .ok_or_else(|| CoreError::NotFound(format!("{} {id}", kind.label())))?;
    let state = State::load(tx)?;
    let target = Target::Item(kind, id.to_string());
    let users = refs::usages_of(&state, &target);
    let blocking: Vec<&Usage> = users.iter().filter(|u| u.blocking).collect();
    if !blocking.is_empty() {
        let names: Vec<String> = blocking.iter().take(10).map(|u| u.describe()).collect();
        let more = if blocking.len() > 10 {
            format!(" and {} more", blocking.len() - 10)
        } else {
            String::new()
        };
        return Err(CoreError::Validation(format!(
            "\"{}\" is still used by {}{more}. Remove those uses first.",
            item.name,
            names.join(", ")
        )));
    }
    let mut cleaned = vec![];
    for u in users.iter().filter(|u| !u.blocking) {
        refs::remove_soft_reference(tx, u, &target)?;
        cleaned.push(u.describe());
    }
    tx.execute(&format!("DELETE FROM {} WHERE id = ?1", kind.table()), [id])?;
    Database::audit(
        tx,
        "setup.delete",
        &format!("{}:{id}", kind.table()),
        &serde_json::to_value(&item).unwrap_or_default(),
    )?;
    Ok(DeleteReport {
        deleted: item.name,
        cleaned,
    })
}

/// Set the display order of a kind's items. `ids` must list every item once.
pub fn reorder(project: &Project, kind: SetupKind, ids: &[String]) -> CoreResult<()> {
    project.db().with_transaction(|tx| {
        let current: Vec<String> = list_items(tx, kind)?.into_iter().map(|i| i.id).collect();
        let mut a = current.clone();
        let mut b = ids.to_vec();
        a.sort();
        b.sort();
        if a != b {
            return Err(CoreError::Validation(format!(
                "the new order must list every {} exactly once",
                kind.label()
            )));
        }
        for (i, id) in ids.iter().enumerate() {
            tx.execute(
                &format!("UPDATE {} SET sort_order = ?2 WHERE id = ?1", kind.table()),
                params![id, i as i64],
            )?;
        }
        Ok(())
    })
}

// --------------------------------------------------------------------- rules

pub(crate) fn load_rules_row(conn: &rusqlite::Connection) -> CoreResult<Option<GameRules>> {
    let data: Option<String> = conn
        .query_row("SELECT data FROM game_rules WHERE id = 1", [], |r| r.get(0))
        .optional()?;
    data.map(|d| {
        serde_json::from_str(&d)
            .map_err(|e| CoreError::Validation(format!("stored game rules are invalid: {e}")))
    })
    .transpose()
}

pub fn get_rules(db: &Database) -> CoreResult<GameRules> {
    Ok(load_rules_row(&db.conn())?.unwrap_or_default())
}

/// Replace the game rules. Refused if it would break a reference elsewhere,
/// for example removing a zone that a summoning requirement checks. Shared
/// abilities are kept as stored: `linked` changes them, with their copies.
pub fn save_rules(project: &Project, rules: &GameRules) -> CoreResult<GameRules> {
    project.db().with_transaction(|tx| {
        let mut rules = rules.clone();
        rules.shared_abilities = load_rules_row(tx)?.unwrap_or_default().shared_abilities;
        save_rules_tx(tx, &rules, false)
    })
}

pub(crate) fn save_rules_tx(
    tx: &Transaction<'_>,
    rules: &GameRules,
    demo: bool,
) -> CoreResult<GameRules> {
    // Everything an event lists follows the event's days.
    let mut stamped = rules.clone();
    live::stamp(&mut stamped);
    if !stamped.given_decks().is_empty() {
        stamped.name_given_decks(&crate::decks::list_on(tx)?);
    }
    let rules = &stamped;
    validate::rules(rules)?;
    let before = State::load(tx)?;
    let broken_before: Vec<String> = refs::collect(&before)
        .into_iter()
        .filter(|r| !before.resolves(&r.target))
        .map(|r| format!("{:?}", r))
        .collect();
    tx.execute(
        "INSERT INTO game_rules(id, is_demo, data, updated_at) VALUES (1, ?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET is_demo = excluded.is_demo, data = excluded.data, updated_at = excluded.updated_at",
        params![demo as i64, serde_json::to_string(rules).unwrap_or_default(), now_iso()],
    )?;
    let after = State::load(tx)?;
    // Only complain about references this save broke (or the rules' own).
    let broken: Vec<String> = refs::collect(&after)
        .into_iter()
        .filter(|r| !after.resolves(&r.target))
        .filter(|r| r.from.source_kind == "rules" || !broken_before.contains(&format!("{:?}", r)))
        .map(|r| {
            format!(
                "{} ({}): {}",
                r.from.source_name,
                r.from.detail,
                after.describe_missing(&r.target)
            )
        })
        .collect();
    if !broken.is_empty() {
        return Err(CoreError::Validation(broken.join("; ")));
    }
    Database::audit(tx, "rules.update", "game_rules", &serde_json::json!({}))?;
    Ok(rules.clone())
}

// --------------------------------------------------------------------- check

/// Find every dangling reference and every stored document that no longer
/// parses. An empty list means the setup is consistent.
pub fn check(state: &State) -> Vec<Problem> {
    let mut out: Vec<Problem> = state.load_problems.clone();
    for r in refs::collect(state) {
        if !state.resolves(&r.target) {
            out.push(Problem {
                source: format!("{} \"{}\"", r.from.source_label(), r.from.source_name),
                message: format!("{}: {}", r.from.detail, state.describe_missing(&r.target)),
            });
        }
    }
    for (i, d) in &state.scenarios {
        let gone = scenario::missing_cards(d, state);
        if gone > 0 {
            out.push(Problem {
                source: format!("Scenario \"{}\"", i.name),
                message: format!(
                    "{gone} placed card{} no longer in the game (deleted or in the trash)",
                    if gone == 1 { " is" } else { "s are" }
                ),
            });
        }
    }
    out
}

pub fn check_project(db: &Database) -> CoreResult<Vec<Problem>> {
    let conn = db.conn();
    Ok(check(&State::load(&conn)?))
}
