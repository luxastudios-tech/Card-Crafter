//! What changed between two versions of a game: the cards added, changed
//! and removed, and the creator's notes. Homebrew Player compares the
//! installed game with the update that replaces it and keeps the result for
//! its "What's new" page; the Publish screen compares the project with what
//! was last published.
//!
//! Cards are compared through [`Sheet`]s. Ids differ between two installs of
//! the same game, so a sheet names cards by a stable key and shows values
//! the way players read them.

use crate::error::CoreResult;
use crate::fsutil::{now_iso, read_json, write_json_atomic};
use crate::player::Library;
use crate::project::Project;
use crate::setup::card_io;
use crate::setup::model::{Card, FieldKind};
use crate::setup::refs::State;
use crate::setup::visuals::CARD_VISUALS_KEY;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Versions kept, on the player's side and in a published game's notes.
pub const MAX_VERSIONS: usize = 20;
pub const MAX_NOTES: usize = 4000;

/// The creator's words about one version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VersionNotes {
    pub version: String,
    pub at: String,
    pub text: String,
}

/// What a published game says about its versions, in its manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WhatsNew {
    /// Players are not shown which cards changed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_cards: bool,
    /// Newest last. Older versions stay, for players who skipped some.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<VersionNotes>,
}

impl WhatsNew {
    pub fn is_empty(&self) -> bool {
        *self == WhatsNew::default()
    }
}

/// One thing a card says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fact {
    pub id: String,
    pub label: String,
    /// As players read it; empty when words cannot show it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// What it is compared by when words are not enough: abilities (setup
    /// ids written as `@kind:key`), or a picture's hash.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub data: Value,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub abilities: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardFacts {
    pub key: String,
    pub name: String,
    pub facts: Vec<Fact>,
}

/// Every card of a version of a game, by name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sheet {
    pub cards: Vec<CardFacts>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FactChange {
    pub label: String,
    pub before: String,
    pub after: String,
    /// Abilities before and after, for the screen to put into words.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub abilities_before: Value,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub abilities_after: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardChange {
    /// The card's key; its id once shown.
    pub card: String,
    pub changes: Vec<FactChange>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardChanges {
    /// Card keys; ids once shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<CardChange>,
    /// Names, as the cards are gone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
}

impl CardChanges {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }
}

/// An update a player installed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VersionChanges {
    pub version: String,
    /// The version it replaced.
    pub from: String,
    pub at: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<VersionNotes>,
    pub cards: CardChanges,
}

/// What a player sees: newest first, cards by id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChangesView {
    pub versions: Vec<VersionChanges>,
    /// The newest has not been looked at yet.
    pub unseen: bool,
}

/// `changes/<game id>.json`: newest last, cards by key.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ChangesStore {
    versions: Vec<VersionChanges>,
    unseen: bool,
}

/// Rewrite every string (and object key) `f` knows.
fn rename(v: &Value, f: &impl Fn(&str) -> Option<String>) -> Value {
    match v {
        Value::String(s) => f(s).map(Value::String).unwrap_or_else(|| v.clone()),
        Value::Array(a) => Value::Array(a.iter().map(|x| rename(x, f)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (f(k).unwrap_or_else(|| k.clone()), rename(x, f)))
                .collect(),
        ),
        _ => v.clone(),
    }
}

fn mark(kind: &str, key: &str) -> String {
    format!("@{kind}:{key}")
}

/// The cards of an open project. `keys`: id -> (kind, key) of an installed
/// game; a project being made has none and goes by its own ids.
pub fn sheet(
    project: &Project,
    keys: Option<&HashMap<String, (String, String)>>,
) -> CoreResult<Sheet> {
    let conn = project.db().conn();
    let state = State::load(&conn)?;
    let mut hashes: HashMap<String, String> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT id, sha256 FROM assets")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        for r in rows {
            let (id, hash) = r?;
            hashes.insert(id, hash);
        }
    }
    // An asset is itself wherever it is; anything else goes by its key.
    let stable = |s: &str| -> Option<String> {
        if let Some(h) = hashes.get(s) {
            return Some(mark("asset", h));
        }
        keys?.get(s).map(|(kind, key)| mark(kind, key))
    };
    let mut cards: Vec<CardFacts> = state
        .cards
        .iter()
        .filter(|c| c.deleted_at.is_none())
        .map(|c| CardFacts {
            key: match keys {
                Some(k) => k
                    .get(&c.id)
                    .map(|(_, key)| key.clone())
                    .unwrap_or_else(|| c.id.clone()),
                None => c.id.clone(),
            },
            name: c.name.clone(),
            facts: facts(c, &state, &stable),
        })
        .collect();
    cards.sort_by(|a, b| (a.name.to_lowercase(), &a.key).cmp(&(b.name.to_lowercase(), &b.key)));
    Ok(Sheet { cards })
}

fn facts(c: &Card, state: &State, stable: &impl Fn(&str) -> Option<String>) -> Vec<Fact> {
    let mut out = vec![Fact {
        id: "$name".into(),
        label: "Name".into(),
        text: c.name.clone(),
        ..Default::default()
    }];
    let Some(t) = state.card_type(&c.card_type_id) else {
        return out;
    };
    let type_name = state
        .card_types
        .iter()
        .find(|(i, _)| i.id == c.card_type_id)
        .map(|(i, _)| i.name.clone())
        .unwrap_or_default();
    out.push(Fact {
        id: "$type".into(),
        label: "Card type".into(),
        text: type_name,
        ..Default::default()
    });
    let empty = |v: &Value| match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    };
    for f in &t.fields {
        let Some(v) = c.values.get(&f.id).filter(|v| !empty(v)) else {
            continue;
        };
        let mut fact = Fact {
            id: f.id.clone(),
            label: f.label.clone(),
            ..Default::default()
        };
        match f.kind {
            FieldKind::Abilities => {
                fact.abilities = true;
                fact.data = rename(v, stable);
            }
            FieldKind::Image | FieldKind::XValue => fact.data = rename(v, stable),
            _ => fact.text = card_io::csv_value(f, v, state, &HashMap::new()),
        }
        out.push(fact);
    }
    // A back side, leader stats and the like, which have no field of their own.
    for (k, v) in &c.values {
        if k.starts_with('$') && k != CARD_VISUALS_KEY && !empty(v) {
            out.push(Fact {
                id: k.clone(),
                label: match k.as_str() {
                    crate::setup::back::CARD_BACK_KEY => "Back side",
                    crate::setup::leader::CARD_LEADER_KEY => "Leader stats",
                    crate::setup::living::CARD_LIVING_KEY => "Living artwork",
                    crate::setup::cards::CARD_KEPT_OUT_KEY => "Kept out of decks",
                    _ => "Other details",
                }
                .into(),
                data: rename(v, stable),
                ..Default::default()
            });
        }
    }
    out
}

/// What is different in `new`.
pub fn compare(old: &Sheet, new: &Sheet) -> CardChanges {
    let before: HashMap<&str, &CardFacts> = old.cards.iter().map(|c| (c.key.as_str(), c)).collect();
    let mut out = CardChanges::default();
    for c in &new.cards {
        let Some(o) = before.get(c.key.as_str()) else {
            out.added.push(c.key.clone());
            continue;
        };
        let changes = compare_card(o, c);
        if !changes.is_empty() {
            out.changed.push(CardChange {
                card: c.key.clone(),
                changes,
            });
        }
    }
    let now: std::collections::HashSet<&str> = new.cards.iter().map(|c| c.key.as_str()).collect();
    out.removed = old
        .cards
        .iter()
        .filter(|c| !now.contains(c.key.as_str()))
        .map(|c| c.name.clone())
        .collect();
    out
}

fn compare_card(old: &CardFacts, new: &CardFacts) -> Vec<FactChange> {
    let none = Fact::default();
    let mut pairs: Vec<(&Fact, &Fact)> = new
        .facts
        .iter()
        .map(|n| (old.facts.iter().find(|o| o.id == n.id).unwrap_or(&none), n))
        .collect();
    pairs.extend(
        old.facts
            .iter()
            .filter(|o| !new.facts.iter().any(|n| n.id == o.id))
            .map(|o| (o, &none)),
    );
    pairs
        .into_iter()
        // A field's new name alone is not a change to the card.
        .filter(|(o, n)| o.text != n.text || o.data != n.data)
        .map(|(o, n)| {
            let abilities = o.abilities || n.abilities;
            let data = |f: &Fact| {
                if abilities {
                    f.data.clone()
                } else {
                    Value::Null
                }
            };
            FactChange {
                label: if n.label.is_empty() {
                    &o.label
                } else {
                    &n.label
                }
                .clone(),
                before: o.text.clone(),
                after: n.text.clone(),
                abilities_before: data(o),
                abilities_after: data(n),
            }
        })
        .collect()
}

/// The notes a player who had `from` has not read.
fn notes_since(all: &[VersionNotes], from: &str) -> Vec<VersionNotes> {
    let from = semver::Version::parse(from).ok();
    all.iter()
        .filter(|n| !n.text.trim().is_empty())
        .filter(|n| match (&from, semver::Version::parse(&n.version)) {
            (Some(f), Ok(v)) => v > *f,
            _ => false,
        })
        .rev()
        .cloned()
        .collect()
}

/// What an update brings to an installed game. `None`: nothing to show.
pub fn update_changes(
    from: &str,
    to: &str,
    whats_new: Option<&WhatsNew>,
    sheets: Option<(&Sheet, &Sheet)>,
) -> Option<VersionChanges> {
    let hide = whats_new.is_some_and(|w| w.hide_cards);
    let v = VersionChanges {
        version: to.into(),
        from: from.into(),
        at: now_iso(),
        notes: whats_new
            .map(|w| notes_since(&w.notes, from))
            .unwrap_or_default(),
        cards: match sheets {
            Some((old, new)) if !hide => compare(old, new),
            _ => CardChanges::default(),
        },
    };
    (!v.notes.is_empty() || !v.cards.is_empty()).then_some(v)
}

impl Library {
    fn load_changes(&self, game: &str) -> CoreResult<ChangesStore> {
        let p = self.changes_file(game)?;
        if !p.exists() {
            return Ok(ChangesStore::default());
        }
        read_json(&p)
    }

    /// Keep what an update brought. What it brings is news, not the
    /// player's own data: a damaged file starts again.
    pub(crate) fn record_changes(&self, game: &str, v: VersionChanges) -> CoreResult<()> {
        let mut s = self.load_changes(game).unwrap_or_default();
        s.versions.push(v);
        let extra = s.versions.len().saturating_sub(MAX_VERSIONS);
        s.versions.drain(..extra);
        s.unseen = true;
        self.save_changes(game, &s)
    }

    fn save_changes(&self, game: &str, s: &ChangesStore) -> CoreResult<()> {
        let p = self.changes_file(game)?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| crate::CoreError::io(dir, e))?;
        }
        write_json_atomic(&p, s)
    }

    /// The "What's new" page of an open game.
    pub fn changes(&self, game: &str, project: &Project) -> CoreResult<ChangesView> {
        let store = self.load_changes(game).unwrap_or_default();
        let ids: BTreeMap<(String, String), String> =
            crate::addons::install::item_ids(project, game)?
                .into_iter()
                .collect();
        let card = |key: &str| ids.get(&("card".to_string(), key.to_string())).cloned();
        let back = |s: &str| -> Option<String> {
            let (kind, key) = s.strip_prefix('@')?.split_once(':')?;
            Some(
                ids.get(&(kind.to_string(), key.to_string()))
                    .cloned()
                    .unwrap_or_else(|| key.to_string()),
            )
        };
        let versions = store
            .versions
            .into_iter()
            .rev()
            .map(|mut v| {
                // Cards a later version took out are not shown.
                v.cards.added = v.cards.added.iter().filter_map(|k| card(k)).collect();
                v.cards.changed = v
                    .cards
                    .changed
                    .into_iter()
                    .filter_map(|mut c| {
                        c.card = card(&c.card)?;
                        for x in &mut c.changes {
                            x.abilities_before = rename(&x.abilities_before, &back);
                            x.abilities_after = rename(&x.abilities_after, &back);
                        }
                        Some(c)
                    })
                    .collect();
                v
            })
            .collect();
        Ok(ChangesView {
            versions,
            unseen: store.unseen,
        })
    }

    pub fn changes_seen(&self, game: &str) -> CoreResult<()> {
        let mut s = self.load_changes(game).unwrap_or_default();
        if s.unseen {
            s.unseen = false;
            self.save_changes(game, &s)?;
        }
        Ok(())
    }
}

/// The cards of an installed game, by key.
pub(crate) fn installed_sheet(project_dir: &Path, game: &str) -> CoreResult<Sheet> {
    let project = Project::open(
        project_dir,
        crate::project::OpenOptions {
            backup_on_open: false,
            keep_backups: 0,
        },
    )?;
    let keys = crate::addons::install::item_ids(&project, game)?
        .into_iter()
        .map(|((kind, key), id)| (id, (kind, key)))
        .collect();
    sheet(&project, Some(&keys))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card(key: &str, name: &str, attack: &str, data: Value) -> CardFacts {
        let fact = |id: &str, text: &str, data: Value| Fact {
            id: id.into(),
            label: id.into(),
            text: text.into(),
            abilities: !data.is_null(),
            data,
        };
        let mut facts = vec![fact("Name", name, Value::Null)];
        if !attack.is_empty() {
            facts.push(fact("Attack", attack, Value::Null));
        }
        if !data.is_null() {
            facts.push(fact("Abilities", "", data));
        }
        CardFacts {
            key: key.into(),
            name: name.into(),
            facts,
        }
    }

    #[test]
    fn compares_cards_by_key() {
        let old = Sheet {
            cards: vec![
                card("a", "Ash", "1", json!([{ "x": 1 }])),
                card("b", "Bog", "2", Value::Null),
                card("c", "Cog", "3", Value::Null),
            ],
        };
        let new = Sheet {
            cards: vec![
                card("a", "Ash", "2", json!([{ "x": 2 }])),
                card("b", "Bog", "2", Value::Null),
                card("d", "Dew", "1", Value::Null),
                card("e", "Elk", "", Value::Null),
            ],
        };
        let c = compare(&old, &new);
        assert_eq!(c.added, ["d", "e"]);
        assert_eq!(c.removed, ["Cog"]);
        assert_eq!(c.changed.len(), 1);
        let x = &c.changed[0].changes;
        assert_eq!(
            (
                x[0].before.as_str(),
                x[0].after.as_str(),
                &x[0].abilities_before
            ),
            ("1", "2", &Value::Null)
        );
        assert_eq!(x[1].abilities_before, json!([{ "x": 1 }]));
        assert!(compare(&new, &new).is_empty());
        // A value that is gone still says what it was.
        let gone = compare(
            &old,
            &Sheet {
                cards: vec![card("a", "Ash", "", json!([{ "x": 1 }]))],
            },
        );
        assert_eq!(gone.changed[0].changes[0].label, "Attack");
        assert_eq!(gone.changed[0].changes[0].after, "");
    }

    #[test]
    fn notes_cover_every_version_a_player_skipped() {
        let n = |v: &str, t: &str| VersionNotes {
            version: v.into(),
            at: String::new(),
            text: t.into(),
        };
        let w = WhatsNew {
            hide_cards: true,
            notes: vec![
                n("1.0.0", "first"),
                n("1.1.0", "second"),
                n("1.2.0", " "),
                n("1.10.0", "third"),
            ],
        };
        let old = Sheet::default();
        let new = Sheet {
            cards: vec![card("a", "Ash", "1", Value::Null)],
        };
        let v = update_changes("1.0.0", "1.10.0", Some(&w), Some((&old, &new))).unwrap();
        assert_eq!(
            v.notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
            ["third", "second"]
        );
        assert!(v.cards.is_empty(), "the creator hid the cards");
        assert!(update_changes("1.10.0", "1.11.0", Some(&w), Some((&old, &new))).is_none());
        assert!(update_changes("1.10.0", "1.11.0", None, Some((&old, &new))).is_some());
    }
}
