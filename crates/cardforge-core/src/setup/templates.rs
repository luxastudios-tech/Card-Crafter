//! Card templates: versions, and applying template updates to cards.
//!
//! A template's `data` column is its working copy, edited in the designer.
//! Publishing copies it into `template_versions` as the next version. Cards
//! are pinned to a version (see `cards.template_version`), so publishing never
//! changes how existing cards look until the user applies the new version,
//! after previewing which cards change.

use super::model::*;
use super::refs::State;
use super::{cards, get_item};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

const MAX_NOTE: usize = 200;

pub fn latest_version(conn: &Connection, template_id: &str) -> CoreResult<Option<u32>> {
    let v: Option<i64> = conn.query_row(
        "SELECT max(version) FROM template_versions WHERE template_id = ?1",
        [template_id],
        |r| r.get(0),
    )?;
    Ok(v.map(|v| v as u32))
}

pub(crate) fn version_data(
    conn: &Connection,
    template_id: &str,
    version: u32,
) -> CoreResult<Option<serde_json::Value>> {
    let d: Option<String> = conn
        .query_row(
            "SELECT data FROM template_versions WHERE template_id = ?1 AND version = ?2",
            params![template_id, version as i64],
            |r| r.get(0),
        )
        .optional()?;
    Ok(d.and_then(|d| serde_json::from_str(&d).ok()))
}

/// Publish the working copy as a new version, unless it equals the latest
/// version already. Returns the latest version afterwards.
pub(crate) fn publish_tx(tx: &Transaction<'_>, template_id: &str, note: &str) -> CoreResult<u32> {
    let item = get_item(tx, SetupKind::Template, template_id)?
        .ok_or_else(|| CoreError::NotFound(format!("template {template_id}")))?;
    let note = note.trim();
    if note.chars().count() > MAX_NOTE {
        return Err(CoreError::Validation(format!(
            "a version note can be at most {MAX_NOTE} characters"
        )));
    }
    let latest = latest_version(tx, template_id)?;
    if let Some(v) = latest {
        if version_data(tx, template_id, v)?.as_ref() == Some(&item.data) {
            return Ok(v);
        }
    }
    let next = latest.unwrap_or(0) + 1;
    tx.execute(
        "INSERT INTO template_versions(template_id, version, data, note, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![template_id, next as i64, item.data.to_string(), note, now_iso()],
    )?;
    Database::audit(
        tx,
        "template.publish",
        &format!("templates:{template_id}"),
        &serde_json::json!({ "version": next }),
    )?;
    Ok(next)
}

pub fn publish(project: &Project, template_id: &str, note: &str) -> CoreResult<u32> {
    project
        .db()
        .with_transaction(|tx| publish_tx(tx, template_id, note))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionSummary {
    pub version: u32,
    pub note: String,
    pub created_at: String,
    /// Cards (outside the trash) drawn with this version.
    pub card_count: usize,
}

/// Published versions of a template, newest first.
pub fn versions(db: &Database, template_id: &str) -> CoreResult<Vec<VersionSummary>> {
    let conn = db.conn();
    let state = State::load(&conn)?;
    let pins = pinned_versions(&state, &conn, template_id)?;
    let mut stmt = conn.prepare(
        "SELECT version, note, created_at FROM template_versions WHERE template_id = ?1 ORDER BY version DESC",
    )?;
    let rows = stmt
        .query_map([template_id], |r| {
            Ok((
                r.get::<_, i64>(0)? as u32,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .map(|(version, note, created_at)| VersionSummary {
            version,
            note,
            created_at,
            card_count: pins.values().filter(|v| **v == version).count(),
        })
        .collect())
}

pub fn get_version(db: &Database, template_id: &str, version: u32) -> CoreResult<TemplateVersion> {
    let conn = db.conn();
    conn.query_row(
        "SELECT data, note, created_at FROM template_versions WHERE template_id = ?1 AND version = ?2",
        params![template_id, version as i64],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )
    .optional()?
    .map(|(data, note, created_at)| TemplateVersion {
        template_id: template_id.to_string(),
        version,
        data: serde_json::from_str(&data).unwrap_or_default(),
        note,
        created_at,
    })
    .ok_or_else(|| CoreError::NotFound(format!("version {version} of template {template_id}")))
}

/// One drawn side of a card outside the trash: the front (id = card id) or
/// the back side (id = `<card id>#back`, name ending "(back)").
struct Side {
    id: String,
    name: String,
    template: Option<String>,
    version: Option<u32>,
    layout_keys: Vec<String>,
}

fn sides(state: &State) -> Vec<Side> {
    let mut out = vec![];
    for c in state.cards.iter().filter(|c| c.deleted_at.is_none()) {
        out.push(Side {
            id: c.id.clone(),
            name: c.name.clone(),
            template: cards::effective_template(state, &c.card_type_id, c.template_id.as_deref()),
            version: c.template_version,
            layout_keys: c.layout.keys().cloned().collect(),
        });
        if let Some(b) = super::back::of_values(&c.values) {
            out.push(Side {
                id: super::back::back_id(&c.id),
                name: format!("{} (back)", c.name),
                template: super::back::effective_template(&b, &c.card_type_id, |id| {
                    state.card_type(id).cloned()
                }),
                version: b.template_version,
                layout_keys: b.layout.keys().cloned().collect(),
            });
        }
        // Versions without a template of their own follow the front.
        for v in super::versions::of_values(&c.values) {
            if v.template_id.is_some() {
                out.push(Side {
                    id: super::versions::side_id(&c.id, &v.id),
                    name: format!("{} ({})", c.name, v.name),
                    template: v.template_id,
                    version: v.template_version,
                    layout_keys: v.layout.keys().cloned().collect(),
                });
            }
        }
    }
    out
}

/// Side id -> the version of `template_id` it is drawn with, for every card
/// side outside the trash whose template is `template_id`.
fn pinned_versions(
    state: &State,
    conn: &Connection,
    template_id: &str,
) -> CoreResult<HashMap<String, u32>> {
    let latest = latest_version(conn, template_id)?.unwrap_or(0);
    Ok(sides(state)
        .into_iter()
        .filter(|s| s.template.as_deref() == Some(template_id))
        .map(|s| (s.id, s.version.unwrap_or(latest)))
        .collect())
}

/// Status of each template, for the template list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: String,
    pub latest_version: u32,
    /// The working copy differs from the latest published version.
    pub has_draft_changes: bool,
    /// Cards outside the trash drawn with this template.
    pub card_count: usize,
    /// Of those, cards on an older version than the latest.
    pub outdated_count: usize,
}

pub(crate) fn info(conn: &Connection, state: &State) -> CoreResult<Vec<TemplateInfo>> {
    let mut out = vec![];
    for (item, _) in &state.templates {
        let latest = latest_version(conn, &item.id)?.unwrap_or(0);
        let draft_changed = match version_data(conn, &item.id, latest)? {
            Some(d) => d != item.data,
            None => true,
        };
        let pins = pinned_versions(state, conn, &item.id)?;
        out.push(TemplateInfo {
            id: item.id.clone(),
            latest_version: latest,
            has_draft_changes: draft_changed,
            card_count: pins.len(),
            outdated_count: pins.values().filter(|v| **v < latest).count(),
        });
    }
    Ok(out)
}

/// The published versions the UI needs to draw cards: the latest version of
/// every template, and every version a card is pinned to.
pub(crate) fn versions_in_use(
    conn: &Connection,
    state: &State,
) -> CoreResult<Vec<TemplateVersion>> {
    let mut wanted: HashSet<(String, u32)> = HashSet::new();
    for (item, _) in &state.templates {
        if let Some(v) = latest_version(conn, &item.id)? {
            wanted.insert((item.id.clone(), v));
        }
    }
    for s in sides(state) {
        if let (Some(t), Some(v)) = (s.template, s.version) {
            wanted.insert((t, v));
        }
    }
    let mut out = vec![];
    let mut stmt = conn.prepare("SELECT data, note, created_at FROM template_versions WHERE template_id = ?1 AND version = ?2")?;
    let mut wanted: Vec<_> = wanted.into_iter().collect();
    wanted.sort();
    for (t, v) in wanted {
        if let Some((data, note, created_at)) = stmt
            .query_row(params![t, v as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .optional()?
        {
            out.push(TemplateVersion {
                template_id: t,
                version: v,
                data: serde_json::from_str(&data).unwrap_or_default(),
                note,
                created_at,
            });
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardUpdate {
    pub card_id: String,
    pub name: String,
    pub from_version: u32,
    /// Names of components this card adjusted that the target version does
    /// not have. The adjustments are kept, but have no effect.
    pub unused_adjustments: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePreview {
    pub template_id: String,
    pub version: u32,
    /// Cards on another version that would move to `version`.
    pub cards: Vec<CardUpdate>,
    /// Cards already on `version`.
    pub up_to_date: usize,
}

/// What applying `version` of a template to its cards would change.
pub fn update_preview(db: &Database, template_id: &str, version: u32) -> CoreResult<UpdatePreview> {
    let conn = db.conn();
    let state = State::load(&conn)?;
    preview_inner(&conn, &state, template_id, version)
}

fn preview_inner(
    conn: &Connection,
    state: &State,
    template_id: &str,
    version: u32,
) -> CoreResult<UpdatePreview> {
    let data = version_data(conn, template_id, version)?
        .ok_or_else(|| CoreError::NotFound(format!("version {version} of this template")))?;
    let doc: TemplateData = serde_json::from_value(data).unwrap_or_default();
    let ids: HashSet<&str> = doc.components.iter().map(|c| c.id.as_str()).collect();
    let pins = pinned_versions(state, conn, template_id)?;
    let mut out = UpdatePreview {
        template_id: template_id.into(),
        version,
        cards: vec![],
        up_to_date: 0,
    };
    for c in sides(state)
        .into_iter()
        .filter(|s| pins.contains_key(&s.id))
    {
        let from = pins[&c.id];
        if from == version {
            out.up_to_date += 1;
            continue;
        }
        out.cards.push(CardUpdate {
            card_id: c.id.clone(),
            name: c.name.clone(),
            from_version: from,
            unused_adjustments: c
                .layout_keys
                .into_iter()
                .filter(|k| !ids.contains(k.as_str()))
                .collect(),
        });
    }
    out.cards.sort_by_key(|c| c.name.to_lowercase());
    Ok(out)
}

/// Move cards of a template to `version`. `card_ids: None` moves every card
/// in the preview. Per-card adjustments are never changed.
pub fn apply_version(
    project: &Project,
    template_id: &str,
    version: u32,
    card_ids: Option<&[String]>,
) -> CoreResult<usize> {
    project.db().with_transaction(|tx| {
        let state = State::load(tx)?;
        let preview = preview_inner(tx, &state, template_id, version)?;
        let allowed: HashSet<&str> = preview.cards.iter().map(|c| c.card_id.as_str()).collect();
        let ids: Vec<String> = match card_ids {
            Some(ids) => {
                if let Some(bad) = ids.iter().find(|i| !allowed.contains(i.as_str())) {
                    return Err(CoreError::Validation(format!(
                        "card {bad} does not use this template or is already on version {version}"
                    )));
                }
                ids.to_vec()
            }
            None => preview.cards.iter().map(|c| c.card_id.clone()).collect(),
        };
        let now = now_iso();
        // Versions are gathered first: two of one card can use this template.
        let mut versions: HashMap<&str, HashSet<&str>> = HashMap::new();
        for (card, v) in ids.iter().filter_map(|i| super::versions::of_side(i)) {
            versions.entry(card).or_default().insert(v);
        }
        for (card, which) in versions {
            let data: String =
                tx.query_row("SELECT data FROM cards WHERE id = ?1", [card], |r| r.get(0))?;
            let mut values: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&data).unwrap_or_default();
            let mut list = super::versions::of_values(&values);
            for v in list.iter_mut().filter(|v| which.contains(v.id.as_str())) {
                v.template_version = Some(version);
            }
            values.insert(
                super::versions::CARD_VERSIONS_KEY.into(),
                serde_json::to_value(list).unwrap_or_default(),
            );
            tx.execute(
                "UPDATE cards SET data = ?2, updated_at = ?3 WHERE id = ?1",
                params![card, serde_json::Value::Object(values).to_string(), now],
            )?;
        }
        for id in ids.iter().filter(|i| super::versions::of_side(i).is_none()) {
            match super::back::front_of(id) {
                // A back side's pin lives in the card's `$back` value.
                Some(front) => {
                    let Some(c) = state.cards.iter().find(|c| c.id == front) else {
                        continue;
                    };
                    // Read again: the card may just have changed above.
                    let data: String =
                        tx.query_row("SELECT data FROM cards WHERE id = ?1", [&c.id], |r| {
                            r.get(0)
                        })?;
                    let mut values: serde_json::Map<String, serde_json::Value> =
                        serde_json::from_str(&data).unwrap_or_default();
                    if let Some(b) = values
                        .get_mut(super::back::CARD_BACK_KEY)
                        .and_then(|v| v.as_object_mut())
                    {
                        b.insert("templateVersion".into(), serde_json::json!(version));
                    }
                    tx.execute(
                        "UPDATE cards SET data = ?2, updated_at = ?3 WHERE id = ?1",
                        params![front, serde_json::Value::Object(values).to_string(), now],
                    )?;
                }
                None => {
                    tx.execute(
                        "UPDATE cards SET template_version = ?2, updated_at = ?3 WHERE id = ?1",
                        params![id, version as i64, now],
                    )?;
                }
            }
        }
        Database::audit(
            tx,
            "template.apply",
            &format!("templates:{template_id}"),
            &serde_json::json!({ "version": version, "cards": ids.len() }),
        )?;
        Ok(ids.len())
    })
}

/// Replace the working copy with a published version (to undo draft changes
/// or go back to an earlier design). Publishing it again makes a new version.
pub fn restore_version(
    project: &Project,
    template_id: &str,
    version: u32,
) -> CoreResult<SetupItem> {
    project.db().with_transaction(|tx| {
        let data = version_data(tx, template_id, version)?
            .ok_or_else(|| CoreError::NotFound(format!("version {version} of this template")))?;
        let n = tx.execute(
            "UPDATE templates SET data = ?2, is_demo = 0, updated_at = ?3 WHERE id = ?1",
            params![template_id, data.to_string(), now_iso()],
        )?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("template {template_id}")));
        }
        Database::audit(
            tx,
            "template.restore",
            &format!("templates:{template_id}"),
            &serde_json::json!({ "version": version }),
        )?;
        get_item(tx, SetupKind::Template, template_id)?
            .ok_or_else(|| CoreError::NotFound(template_id.into()))
    })
}

/// After a card type's default template changed, cards that follow the
/// default move to the latest version of the new template.
pub(crate) fn repin_type_cards(
    tx: &Transaction<'_>,
    card_type_id: &str,
    template_id: Option<&str>,
) -> CoreResult<()> {
    let version = match template_id {
        Some(t) => latest_version(tx, t)?.map(|v| v as i64),
        None => None,
    };
    tx.execute(
        "UPDATE cards SET template_version = ?2 WHERE card_type_id = ?1 AND template_id IS NULL",
        params![card_type_id, version],
    )?;
    Ok(())
}
