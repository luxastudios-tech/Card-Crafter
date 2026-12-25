//! Template families: a template (a variation) that follows another one (its
//! base).
//!
//! A variation is a complete template of its own, so everything that draws,
//! exports or publishes templates works as before. What makes it a variation
//! is a link, kept in the project's `studio_documents` under
//! [`FAMILIES_KEY`]: which base it follows, and the base's version it last
//! took. What differs from that version is the variation's own.
//!
//! When the base gets a new version, [`preview`] shows what each variation
//! would become: every setting of every layer that the variation left alone
//! comes from the new base, everything of its own stays, and where both
//! changed the same thing the variation wins and the clash is listed.
//! [`update`] stores that as a new version of the variation. Cards move to
//! it through the usual template update.

use super::model::*;
use super::templates::{get_version, latest_version, publish_tx, version_data};
use super::{get_item, save_item_tx, validate, ItemInput};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

/// The project document that holds the links.
pub const FAMILIES_KEY: &str = "template_families";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    base_id: String,
    /// The base's version whose changes the variation has.
    base_version: u32,
}

type Links = BTreeMap<String, Link>;

/// The links between templates that still exist.
fn links(conn: &Connection) -> CoreResult<Links> {
    let mut out: Links = super::studio::read_document(conn, FAMILIES_KEY)?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    if !out.is_empty() {
        let mut stmt = conn.prepare("SELECT id FROM templates")?;
        let there = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<HashSet<_>, _>>()?;
        out.retain(|id, l| there.contains(id) && there.contains(&l.base_id));
    }
    Ok(out)
}

fn write_links(conn: &Connection, links: &Links) -> CoreResult<()> {
    super::studio::write_document(conn, FAMILIES_KEY, &serde_json::json!(links))
}

/// A variation and the template it follows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FamilyLink {
    pub template_id: String,
    pub base_id: String,
    pub base_version: u32,
    /// The base's newest version; higher when there are changes to take.
    pub latest_base_version: u32,
}

/// Every variation of the project.
pub fn list(db: &Database) -> CoreResult<Vec<FamilyLink>> {
    let conn = db.conn();
    links(&conn)?
        .into_iter()
        .map(|(template_id, l)| {
            Ok(FamilyLink {
                latest_base_version: latest_version(&conn, &l.base_id)?.unwrap_or(0),
                template_id,
                base_id: l.base_id,
                base_version: l.base_version,
            })
        })
        .collect()
}

fn bad(m: impl Into<String>) -> CoreError {
    CoreError::Validation(m.into())
}

/// A base must be a template that is no variation itself: a family has one level.
fn check_base(conn: &Connection, links: &Links, base_id: &str) -> CoreResult<u32> {
    let base = get_item(conn, SetupKind::Template, base_id)?
        .ok_or_else(|| CoreError::NotFound(format!("template {base_id}")))?;
    if links.contains_key(base_id) {
        return Err(bad(format!(
            "\"{}\" is a variation itself. Pick the template it follows instead.",
            base.name
        )));
    }
    latest_version(conn, base_id)?
        .ok_or_else(|| bad(format!("\"{}\" has not been published yet", base.name)))
}

/// Make a new template that follows `base_id`, or, with `like`, one that
/// follows the same base as that variation, as far along as it is.
pub fn create(
    project: &Project,
    base_id: &str,
    like: Option<&str>,
    name: &str,
    data: Value,
) -> CoreResult<SetupItem> {
    project.db().with_transaction(|tx| {
        let mut all = links(tx)?;
        let latest = check_base(tx, &all, base_id)?;
        let link = like
            .and_then(|l| all.get(l))
            .filter(|l| l.base_id == base_id)
            .cloned()
            .unwrap_or(Link {
                base_id: base_id.to_string(),
                base_version: latest,
            });
        let item = save_item_tx(
            tx,
            SetupKind::Template,
            ItemInput {
                id: None,
                name: name.to_string(),
                data,
            },
            false,
        )?;
        all.insert(item.id.clone(), link);
        write_links(tx, &all)?;
        Ok(item)
    })
}

/// Let an existing template follow `base_id` from its newest version on, or
/// (`None`) stop following. Neither changes how the template looks: what is
/// different from the base becomes the variation's own.
pub fn follow(project: &Project, template_id: &str, base_id: Option<&str>) -> CoreResult<()> {
    project.db().with_transaction(|tx| {
        let mut all = links(tx)?;
        let item = get_item(tx, SetupKind::Template, template_id)?
            .ok_or_else(|| CoreError::NotFound(format!("template {template_id}")))?;
        match base_id {
            None => {
                all.remove(template_id);
            }
            Some(b) if b == template_id => {
                return Err(bad("a template can not follow itself"));
            }
            Some(b) => {
                if all.values().any(|l| l.base_id == template_id) {
                    return Err(bad(format!(
                        "other templates follow \"{}\", so it can not follow another one",
                        item.name
                    )));
                }
                let base_version = check_base(tx, &all, b)?;
                all.insert(
                    template_id.to_string(),
                    Link {
                        base_id: b.to_string(),
                        base_version,
                    },
                );
            }
        }
        write_links(tx, &all)
    })
}

/// Something both the base and the variation changed; the variation's stays.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clash {
    /// The layer's key; `None` for the card itself (its size, its background).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component_id: Option<String>,
    pub name: String,
    pub kind: ClashKind,
    /// The settings both changed ("x", "font.size").
    pub settings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClashKind {
    /// Both changed the same settings.
    Changed,
    /// The base took the layer away; the variation had changed it and keeps it.
    RemovedInBase,
    /// The variation took the layer away; the base changed it.
    RemovedHere,
    /// Both have a new layer under the same key.
    AddedTwice,
}

/// What an update makes of one variation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariationUpdate {
    pub template_id: String,
    pub name: String,
    pub from_version: u32,
    pub to_version: u32,
    /// The variation as it is published now, and as it would be.
    pub before: Value,
    pub after: Value,
    /// The update changes nothing that shows: it has everything already.
    pub unchanged: bool,
    pub clashes: Vec<Clash>,
    /// It has changes that are not published yet. They get the update too,
    /// and stay unpublished.
    pub has_draft: bool,
}

struct Pending {
    base_name: String,
    old: TemplateData,
    new: TemplateData,
    to: u32,
    item: SetupItem,
    published: TemplateData,
    draft: TemplateData,
    from: u32,
}

fn json<T: Serialize>(v: T) -> CoreResult<Value> {
    serde_json::to_value(v).map_err(|e| CoreError::Other(e.to_string()))
}

fn read(data: Value) -> CoreResult<TemplateData> {
    serde_json::from_value(data)
        .map_err(|e| CoreError::Validation(format!("a template could not be read: {e}")))
}

/// The variations of `base_id` that are behind its newest version.
fn pending(conn: &Connection, base_id: &str) -> CoreResult<Vec<Pending>> {
    let base = get_item(conn, SetupKind::Template, base_id)?
        .ok_or_else(|| CoreError::NotFound(format!("template {base_id}")))?;
    let to = latest_version(conn, base_id)?.unwrap_or(0);
    let mut out = vec![];
    for (id, l) in links(conn)? {
        if l.base_id != base_id || l.base_version >= to {
            continue;
        }
        let Some(item) = get_item(conn, SetupKind::Template, &id)? else {
            continue;
        };
        let version = |t: &str, v: u32| -> CoreResult<TemplateData> {
            read(
                version_data(conn, t, v)?
                    .ok_or_else(|| CoreError::NotFound(format!("version {v} of template {t}")))?,
            )
        };
        let latest = latest_version(conn, &id)?.unwrap_or(0);
        out.push(Pending {
            base_name: base.name.clone(),
            old: version(base_id, l.base_version)?,
            new: version(base_id, to)?,
            to,
            published: version(&id, latest)?,
            draft: read(item.data.clone())?,
            from: l.base_version,
            item,
        });
    }
    out.sort_by_key(|p| p.item.sort_order);
    Ok(out)
}

pub fn preview(db: &Database, base_id: &str) -> CoreResult<Vec<VariationUpdate>> {
    let conn = db.conn();
    pending(&conn, base_id)?
        .into_iter()
        .map(|p| {
            let (after, clashes) = merge(&p.old, &p.new, &p.published)?;
            Ok(VariationUpdate {
                template_id: p.item.id,
                name: p.item.name,
                from_version: p.from,
                to_version: p.to,
                unchanged: after == p.published,
                has_draft: p.draft != p.published,
                before: json(p.published)?,
                after: json(after)?,
                clashes,
            })
        })
        .collect()
}

/// Bring variations of `base_id` up to its newest version: all that are
/// behind, or the ones in `ids`. Each gets a new published version; cards
/// stay on theirs until that is applied to them. Returns the ids updated.
pub fn update(project: &Project, base_id: &str, ids: Option<&[String]>) -> CoreResult<Vec<String>> {
    project.db().with_transaction(|tx| {
        let mut waiting = pending(tx, base_id)?;
        if let Some(ids) = ids {
            if let Some(id) = ids
                .iter()
                .find(|i| !waiting.iter().any(|p| &&p.item.id == i))
            {
                return Err(bad(format!(
                    "template {id} does not follow this one or has its changes already"
                )));
            }
            waiting.retain(|p| ids.contains(&p.item.id));
        }
        let mut all = links(tx)?;
        let mut done = vec![];
        for p in waiting {
            let store = |d: &TemplateData| -> CoreResult<()> {
                let data = validate::item_data(SetupKind::Template, &json(d)?).map_err(|e| {
                    bad(format!(
                        "\"{}\" could not take the changes: {e}",
                        p.item.name
                    ))
                })?;
                tx.execute(
                    "UPDATE templates SET data = ?2, is_demo = 0, updated_at = ?3 WHERE id = ?1",
                    params![p.item.id, data.to_string(), now_iso()],
                )?;
                Ok(())
            };
            let (after, _) = merge(&p.old, &p.new, &p.published)?;
            if after != p.published {
                store(&after)?;
                let note: String = format!("From {} version {}", p.base_name, p.to)
                    .chars()
                    .take(200)
                    .collect();
                publish_tx(tx, &p.item.id, &note)?;
            }
            // What was not published yet stays that way, with the same changes.
            if p.draft != p.published {
                store(&merge(&p.old, &p.new, &p.draft)?.0)?;
            }
            if let Some(l) = all.get_mut(&p.item.id) {
                l.base_version = p.to;
            }
            Database::audit(
                tx,
                "template.family",
                &format!("templates:{}", p.item.id),
                &serde_json::json!({ "base": base_id, "version": p.to }),
            )?;
            done.push(p.item.id.clone());
        }
        if !done.is_empty() {
            write_links(tx, &all)?;
        }
        Ok(done)
    })
}

/// The base's version a variation last took, to tell what is its own.
pub fn base_of(db: &Database, template_id: &str) -> CoreResult<Option<TemplateVersion>> {
    let link = links(&db.conn())?.remove(template_id);
    link.map(|l| get_version(db, &l.base_id, l.base_version))
        .transpose()
}

// ------------------------------------------------------------------ merging

type Props = Map<String, Value>;

fn props(v: Value) -> Props {
    match v {
        Value::Object(o) => o,
        _ => Props::new(),
    }
}

/// Settings merged one by one; `font` is looked into, other values are whole.
fn merge_props(
    old: &Props,
    new: &Props,
    own: &Props,
    path: &str,
    clashes: &mut Vec<String>,
) -> Props {
    let keys: Vec<&String> = own
        .keys()
        .chain(new.keys().filter(|k| !own.contains_key(*k)))
        .collect();
    let mut out = Props::new();
    for k in keys {
        let (o, n, v) = (old.get(k), new.get(k), own.get(k));
        let merged =
            if let (true, Some(Value::Object(o)), Some(Value::Object(n)), Some(Value::Object(v))) =
                (k == "font", o, n, v)
            {
                Some(Value::Object(merge_props(o, n, v, "font.", clashes)))
            } else if v == o {
                n.cloned()
            } else {
                if n != o && n != v {
                    clashes.push(format!("{path}{k}"));
                }
                v.cloned()
            };
        if let Some(m) = merged {
            out.insert(k.clone(), m);
        }
    }
    out
}

/// `main` with the ids of `extra` it lacks, each after the one it follows there.
fn weave(main: Vec<String>, extra: &[String]) -> Vec<String> {
    let mut out = main;
    for (i, id) in extra.iter().enumerate() {
        if out.contains(id) {
            continue;
        }
        let at = extra[..i]
            .iter()
            .rev()
            .find_map(|p| out.iter().position(|x| x == p))
            .map_or(0, |n| n + 1);
        out.insert(at, id.clone());
    }
    out
}

/// `own`, which was made from `old`, with what `new` changed.
fn merge(
    old: &TemplateData,
    new: &TemplateData,
    own: &TemplateData,
) -> CoreResult<(TemplateData, Vec<Clash>)> {
    let mut clashes = vec![];
    let doc = |d: &TemplateData| -> CoreResult<Props> {
        let mut p = props(json(d)?);
        p.remove("components");
        // What a template is for is said by each for itself.
        p.remove("description");
        Ok(p)
    };
    let mut settings = vec![];
    let mut out = merge_props(&doc(old)?, &doc(new)?, &doc(own)?, "", &mut settings);
    if !settings.is_empty() {
        clashes.push(Clash {
            component_id: None,
            name: String::new(),
            kind: ClashKind::Changed,
            settings,
        });
    }

    let find = |d: &'_ TemplateData, id: &str| d.components.iter().find(|c| c.id == id).cloned();
    let ids = |d: &TemplateData| {
        d.components
            .iter()
            .map(|c| c.id.clone())
            .collect::<Vec<_>>()
    };
    let (old_ids, new_ids, own_ids) = (ids(old), ids(new), ids(own));
    let mut kept: BTreeMap<String, Value> = BTreeMap::new();
    for id in weave(own_ids.clone(), &new_ids) {
        let (o, n, v) = (find(old, &id), find(new, &id), find(own, &id));
        let name = v.as_ref().or(n.as_ref()).map_or(String::new(), |c| {
            if c.name.is_empty() {
                c.id.clone()
            } else {
                c.name.clone()
            }
        });
        let mut clash = |kind, settings| {
            clashes.push(Clash {
                component_id: Some(id.clone()),
                name: name.clone(),
                kind,
                settings,
            })
        };
        let result = match (o, n, v) {
            (Some(o), Some(n), Some(v)) => {
                let mut settings = vec![];
                let m = merge_props(
                    &props(json(o)?),
                    &props(json(n)?),
                    &props(json(v)?),
                    "",
                    &mut settings,
                );
                if !settings.is_empty() {
                    clash(ClashKind::Changed, settings);
                }
                Some(Value::Object(m))
            }
            // The base took it away: it goes, unless the variation made it its own.
            (Some(o), None, Some(v)) if o == v => None,
            (Some(_), None, Some(v)) => {
                clash(ClashKind::RemovedInBase, vec![]);
                Some(json(v)?)
            }
            // The variation took it away.
            (Some(o), Some(n), None) => {
                if o != n {
                    clash(ClashKind::RemovedHere, vec![]);
                }
                None
            }
            (None, Some(n), Some(v)) => {
                if n != v {
                    clash(ClashKind::AddedTwice, vec![]);
                }
                Some(json(v)?)
            }
            (None, Some(n), None) => Some(json(n)?),
            (None, None, Some(v)) => Some(json(v)?),
            _ => None,
        };
        if let Some(r) = result {
            kept.insert(id, r);
        }
    }

    // The layers' order: the base's, unless the variation changed it.
    let common = |list: &[String]| -> Vec<String> {
        list.iter()
            .filter(|i| old_ids.contains(i) && own_ids.contains(i))
            .cloned()
            .collect()
    };
    let here = |list: &[String]| -> Vec<String> {
        list.iter()
            .filter(|i| kept.contains_key(*i))
            .cloned()
            .collect()
    };
    let order = if common(&old_ids) == common(&own_ids) {
        weave(here(&new_ids), &here(&own_ids))
    } else {
        weave(here(&own_ids), &here(&new_ids))
    };
    out.insert(
        "components".into(),
        order.iter().filter_map(|i| kept.remove(i)).collect(),
    );
    out.insert("description".into(), own.description.clone().into());

    // Settings that were right on either side can be out of step together.
    let mut out = read(Value::Object(out))?;
    out.corner_radius = out
        .corner_radius
        .min((out.width.min(out.height) / 2) as f64);
    for c in &mut out.components {
        c.font.min_size = c.font.min_size.min(c.font.size.max(1.0));
    }
    Ok((out, clashes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn t(components: Value) -> TemplateData {
        serde_json::from_value(json!({ "width": 750, "height": 1050, "components": components }))
            .unwrap()
    }

    fn ids(d: &TemplateData) -> Vec<&str> {
        d.components.iter().map(|c| c.id.as_str()).collect()
    }

    #[test]
    fn a_variation_keeps_its_own_and_takes_the_rest() {
        let old = t(json!([
            {"id": "frame", "kind": "shape", "x": 0.0},
            {"id": "name", "kind": "text", "x": 10.0, "font": {"size": 40.0, "minSize": 10.0}}
        ]));
        let mut new = old.clone();
        new.corner_radius = 10.0;
        new.components[0].x = 5.0;
        new.components[1].font.weight = 800;
        new.components[1].font.min_size = 30.0;
        new.components[1].x = 20.0;
        let mut own = old.clone();
        own.description = "For spells".into();
        own.components[1].font.size = 24.0;
        own.components[1].x = 90.0;
        let (m, clashes) = merge(&old, &new, &own).unwrap();
        assert_eq!(m.description, "For spells");
        assert_eq!(m.corner_radius, 10.0);
        assert_eq!(m.components[0].x, 5.0);
        let name = &m.components[1];
        assert_eq!(
            (name.font.size, name.font.weight, name.x),
            (24.0, 800, 90.0)
        );
        assert_eq!(name.font.min_size, 24.0, "never above the text's size");
        assert_eq!(clashes.len(), 1);
        assert_eq!(clashes[0].settings, ["x"]);
        // The same change on both sides is no clash.
        own.components[1].x = 20.0;
        assert!(merge(&old, &new, &own).unwrap().1.is_empty());
    }

    #[test]
    fn layers_come_go_and_keep_their_place() {
        let layer = |id: &str| json!({"id": id, "kind": "shape"});
        let old = t(json!([layer("a"), layer("b"), layer("c"), layer("d")]));
        // The base drops b and d and adds n above a.
        let new = t(json!([layer("a"), layer("n"), layer("c")]));
        // The variation changed d, dropped c and added o above b.
        let mut own = t(json!([layer("a"), layer("b"), layer("o"), layer("d")]));
        own.components[3].x = 9.0;
        let (m, clashes) = merge(&old, &new, &own).unwrap();
        assert_eq!(ids(&m), ["a", "o", "d", "n"]);
        assert_eq!(clashes.len(), 1);
        assert_eq!(clashes[0].kind, ClashKind::RemovedInBase);
        // An order of its own stays; the base's order comes along otherwise.
        let swapped = t(json!([layer("b"), layer("a"), layer("c"), layer("d")]));
        assert_eq!(
            ids(&merge(&old, &new, &swapped).unwrap().0),
            ["a", "n", "c"]
        );
        let turned = t(json!([layer("d"), layer("c"), layer("b"), layer("a")]));
        assert_eq!(
            ids(&merge(&old, &turned, &old).unwrap().0),
            ["d", "c", "b", "a"]
        );
        assert_eq!(
            ids(&merge(&old, &old, &turned).unwrap().0),
            ["d", "c", "b", "a"]
        );
    }
}
