//! Shared abilities: one ability, kept in the game rules, used by many cards,
//! card types and keywords.
//!
//! A user of a shared ability holds a full copy of it with `link` set to the
//! shared ability's id, so everything that reads abilities (the engine,
//! usage lists, addons, exports, published games) works without knowing about
//! sharing. This module keeps the copies equal to the original:
//!
//! * saving a shared ability rewrites every linked copy in the same
//!   transaction ([`rewrite_all`]);
//! * saving a card, card type or keyword brings its linked copies up to date
//!   ([`refresh`]), so a screen opened before the change cannot undo it;
//! * removing a shared ability leaves its copies in place, without the link.
//!
//! A link to a shared ability this project does not have (a card from another
//! project) is an ordinary ability.

use super::model::*;
use super::{list_items, load_rules_row, save_rules_tx};
use crate::error::{CoreError, CoreResult};
use crate::fsutil::now_iso;
use crate::project::Project;
use rusqlite::{params, Transaction};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

pub const MAX_SHARED: usize = 200;

/// One thing that uses a shared ability.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedUse {
    /// "card", "cardType" or "keyword".
    pub kind: String,
    pub id: String,
    pub name: String,
}

/// What saving or removing a shared ability changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedChange {
    pub id: String,
    /// The things whose copy was rewritten.
    pub changed: Vec<SharedUse>,
}

/// Shared ability id -> the copy its users hold (`None`: remove the link).
type Copies = HashMap<String, Option<Value>>;

fn copies(list: &[Ability]) -> Copies {
    list.iter()
        .map(|a| {
            let copy = Ability {
                link: Some(a.id.clone()),
                ..a.clone()
            };
            (a.id.clone(), serde_json::to_value(copy).ok())
        })
        .collect()
}

/// Bring every linked ability inside a JSON value up to date. Each copy keeps
/// its own id. Returns whether anything changed.
fn relink(v: &mut Value, copies: &Copies) -> bool {
    match v {
        Value::Array(list) => {
            let mut changed = false;
            for x in list {
                changed |= relink(x, copies);
            }
            changed
        }
        Value::Object(o) => {
            let link = o
                .get("link")
                .and_then(Value::as_str)
                .filter(|_| o.contains_key("trigger") && o.contains_key("steps"))
                .and_then(|l| copies.get(l));
            match link {
                Some(Some(copy)) => {
                    let mut next = copy.clone();
                    next["id"] = o.get("id").cloned().unwrap_or_default();
                    let same = |v: &Value| serde_json::from_value::<Ability>(v.clone()).ok();
                    if same(&next) == same(&Value::Object(o.clone())) {
                        return false;
                    }
                    *v = next;
                    true
                }
                Some(None) => {
                    o.remove("link");
                    true
                }
                None => {
                    let mut changed = false;
                    for x in o.values_mut() {
                        changed |= relink(x, copies);
                    }
                    changed
                }
            }
        }
        _ => false,
    }
}

fn has_link(v: &Value, id: &str) -> bool {
    match v {
        Value::Array(list) => list.iter().any(|x| has_link(x, id)),
        Value::Object(o) => {
            (o.get("link").and_then(Value::as_str) == Some(id) && o.contains_key("steps"))
                || o.values().any(|x| has_link(x, id))
        }
        _ => false,
    }
}

/// Bring the linked abilities in a value that is being saved up to date.
pub(crate) fn refresh(rules: &GameRules, v: &mut Value) {
    if !rules.shared_abilities.is_empty() {
        relink(v, &copies(&rules.shared_abilities));
    }
}

/// Rewrite every linked copy in the project after the shared abilities
/// changed from `before` to `after`. Cards in the trash are included.
pub(crate) fn rewrite_all(
    tx: &Transaction<'_>,
    before: &[Ability],
    after: &[Ability],
) -> CoreResult<Vec<SharedUse>> {
    if before == after {
        return Ok(vec![]);
    }
    let mut map = copies(after);
    map.retain(|id, _| {
        let of = |list: &[Ability]| list.iter().find(|a| &a.id == id).cloned();
        of(before).is_none_or(|old| Some(old) != of(after))
    });
    for a in before {
        if !after.iter().any(|x| x.id == a.id) {
            map.insert(a.id.clone(), None);
        }
    }
    let now = now_iso();
    let mut changed = vec![];
    for (kind, code) in [
        (SetupKind::CardType, "cardType"),
        (SetupKind::Keyword, "keyword"),
    ] {
        for mut item in list_items(tx, kind)? {
            if relink(&mut item.data, &map) {
                super::validate::item_data(kind, &item.data).map_err(|e| {
                    CoreError::Validation(format!("{} \"{}\": {e}", kind.label(), item.name))
                })?;
                tx.execute(
                    &format!(
                        "UPDATE {} SET data = ?2, updated_at = ?3 WHERE id = ?1",
                        kind.table()
                    ),
                    params![item.id, item.data.to_string(), now],
                )?;
                changed.push(SharedUse {
                    kind: code.into(),
                    id: item.id,
                    name: item.name,
                });
            }
        }
    }
    let cards = super::cards::load_all(tx)?;
    for c in cards {
        let mut data = Value::Object(c.values);
        if relink(&mut data, &map) {
            tx.execute(
                "UPDATE cards SET data = ?2, updated_at = ?3 WHERE id = ?1",
                params![c.id, data.to_string(), now],
            )?;
            changed.push(SharedUse {
                kind: "card".into(),
                id: c.id,
                name: c.name,
            });
        }
    }
    Ok(changed)
}

/// Keep the project's own shared abilities when an import replaces its rules.
pub(crate) fn keep(tx: &Transaction<'_>, rules: &mut GameRules) -> CoreResult<()> {
    let Some(old) = load_rules_row(tx)? else {
        return Ok(());
    };
    for a in old.shared_abilities {
        if rules.shared_abilities.len() < MAX_SHARED
            && !rules.shared_abilities.iter().any(|x| x.id == a.id)
        {
            rules.shared_abilities.push(a);
        }
    }
    Ok(())
}

/// Create a shared ability, or change one everywhere it is used.
pub fn save(project: &Project, ability: &Ability) -> CoreResult<SharedChange> {
    if ability.name.trim().is_empty() {
        return Err(CoreError::Validation(
            "a shared ability needs a name".into(),
        ));
    }
    project.db().with_transaction(|tx| {
        let mut rules = load_rules_row(tx)?.unwrap_or_default();
        let before = rules.shared_abilities.clone();
        let ability = Ability {
            link: None,
            name: ability.name.trim().to_string(),
            ..ability.clone()
        };
        let clash = |a: &Ability| {
            a.id != ability.id && a.name.to_lowercase() == ability.name.to_lowercase()
        };
        if before.iter().any(clash) {
            return Err(CoreError::AlreadyExists(format!(
                "a shared ability named \"{}\" already exists",
                ability.name
            )));
        }
        match rules
            .shared_abilities
            .iter_mut()
            .find(|a| a.id == ability.id)
        {
            Some(a) => *a = ability.clone(),
            None => rules.shared_abilities.push(ability.clone()),
        }
        let id = ability.id.clone();
        save_rules_tx(tx, &rules, false)?;
        Ok(SharedChange {
            id,
            changed: rewrite_all(tx, &before, &rules.shared_abilities)?,
        })
    })
}

/// Stop sharing an ability. Everything that used it keeps its own copy.
pub fn delete(project: &Project, id: &str) -> CoreResult<SharedChange> {
    project.db().with_transaction(|tx| {
        let mut rules = load_rules_row(tx)?.unwrap_or_default();
        let before = rules.shared_abilities.clone();
        rules.shared_abilities.retain(|a| a.id != id);
        if rules.shared_abilities.len() == before.len() {
            return Err(CoreError::NotFound(format!("shared ability {id}")));
        }
        save_rules_tx(tx, &rules, false)?;
        Ok(SharedChange {
            id: id.into(),
            changed: rewrite_all(tx, &before, &rules.shared_abilities)?,
        })
    })
}

/// What uses each shared ability, by its id. Cards in the trash are left out.
pub fn uses(project: &Project) -> CoreResult<HashMap<String, Vec<SharedUse>>> {
    let conn = project.db().conn();
    let rules = load_rules_row(&conn)?.unwrap_or_default();
    if rules.shared_abilities.is_empty() {
        return Ok(HashMap::new());
    }
    let mut holders: Vec<(SharedUse, Value)> = vec![];
    for (kind, code) in [
        (SetupKind::CardType, "cardType"),
        (SetupKind::Keyword, "keyword"),
    ] {
        for i in list_items(&conn, kind)? {
            let used = SharedUse {
                kind: code.into(),
                id: i.id,
                name: i.name,
            };
            holders.push((used, i.data));
        }
    }
    for c in super::cards::load_all(&conn)? {
        if c.deleted_at.is_none() {
            let used = SharedUse {
                kind: "card".into(),
                id: c.id,
                name: c.name,
            };
            holders.push((used, Value::Object(c.values)));
        }
    }
    Ok(rules
        .shared_abilities
        .iter()
        .map(|a| {
            let list = holders
                .iter()
                .filter(|(_, v)| has_link(v, &a.id))
                .map(|(u, _)| u.clone())
                .collect();
            (a.id.clone(), list)
        })
        .collect())
}
