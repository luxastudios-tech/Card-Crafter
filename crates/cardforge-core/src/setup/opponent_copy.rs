//! Copying computer opponents from another project.
//!
//! An opponent names things of its game (resources, zones, card types,
//! cards, decks). In the other game those are looked up by id, then by name;
//! a setting whose thing does not exist there is left out and reported, so
//! the copy is always one this game can use.

use super::ability::Ability;
use super::boss::BossData;
use super::model::{SetupItem, SetupKind};
use super::opponents::{AiOpponentData, CardFilter, DeckChoice, GoalKind, TalkTrigger};
use super::{list_items, load_rules_row, save_item, ItemInput};
use crate::assets::{self, AssetKind, ImportOptions, ImportOutcome};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use crate::project::{Project, DATABASE_FILE};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

/// An opponent another project has.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherOpponent {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopiedOpponent {
    pub id: String,
    pub name: String,
    /// Settings that name something this game does not have, in words.
    pub left_out: Vec<String>,
}

/// What an opponent can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Thing {
    Resource,
    Element,
    CardType,
    Keyword,
    Card,
    Deck,
    Zone,
    Phase,
    State,
}

impl Thing {
    fn of_key(key: &str) -> Option<Thing> {
        Some(match key {
            "resourceId" => Thing::Resource,
            "elementId" => Thing::Element,
            "cardTypeId" => Thing::CardType,
            "keywordId" => Thing::Keyword,
            "zoneId" | "zone" | "to" => Thing::Zone,
            "phase" => Thing::Phase,
            "state" => Thing::State,
            _ => return None,
        })
    }
}

/// The things of a project: (id, name), in order.
type Things = HashMap<Thing, Vec<(String, String)>>;

/// Open another project's database to read it. It may be from an older
/// version, so nothing is changed and missing tables are simply empty.
fn open(root: &Path) -> CoreResult<Database> {
    Database::open_read_only(&root.join(DATABASE_FILE))
        .map_err(|_| CoreError::NotFound("there is no project in that folder".into()))
}

fn has_table(conn: &Connection, table: &str) -> CoreResult<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn items(conn: &Connection, kind: SetupKind) -> CoreResult<Vec<SetupItem>> {
    if !has_table(conn, kind.table())? {
        return Ok(vec![]);
    }
    list_items(conn, kind)
}

fn things(conn: &Connection) -> CoreResult<Things> {
    let mut out = Things::new();
    for (thing, kind) in [
        (Thing::Resource, SetupKind::Resource),
        (Thing::Element, SetupKind::Element),
        (Thing::CardType, SetupKind::CardType),
        (Thing::Keyword, SetupKind::Keyword),
    ] {
        let list = items(conn, kind)?;
        out.insert(thing, list.into_iter().map(|i| (i.id, i.name)).collect());
    }
    for (thing, sql, table) in [
        (
            Thing::Card,
            "SELECT id, name FROM cards WHERE deleted_at IS NULL ORDER BY created_at, id",
            "cards",
        ),
        (
            Thing::Deck,
            "SELECT id, name FROM decks ORDER BY created_at, id",
            "decks",
        ),
    ] {
        if !has_table(conn, table)? {
            continue;
        }
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        out.insert(thing, rows.collect::<Result<_, _>>()?);
    }
    if let Some(r) = load_rules_row(conn)? {
        out.insert(
            Thing::Zone,
            r.zones.into_iter().map(|z| (z.id, z.name)).collect(),
        );
        out.insert(
            Thing::Phase,
            r.phases.into_iter().map(|p| (p.id, p.name)).collect(),
        );
        out.insert(
            Thing::State,
            r.states.into_iter().map(|s| (s.id, s.name)).collect(),
        );
    }
    Ok(out)
}

/// The computer opponents of the project in `root`.
pub fn list(root: &Path) -> CoreResult<Vec<OtherOpponent>> {
    let db = open(root)?;
    let conn = db.conn();
    Ok(items(&conn, SetupKind::AiOpponent)?
        .into_iter()
        .map(|i| OtherOpponent {
            description: i.data["description"].as_str().unwrap_or("").to_string(),
            id: i.id,
            name: i.name,
        })
        .collect())
}

/// Copy opponents of the project in `root` into `project`.
pub fn copy(project: &Project, root: &Path, ids: &[String]) -> CoreResult<Vec<CopiedOpponent>> {
    project.ensure_writable()?;
    let db = open(root)?;
    let (from, list, pictures) = {
        let conn = db.conn();
        let list: Vec<SetupItem> = items(&conn, SetupKind::AiOpponent)?
            .into_iter()
            .filter(|i| ids.contains(&i.id))
            .collect();
        let mut pictures = HashMap::new();
        for i in &list {
            if let Some(a) = i.data["iconAssetId"].as_str() {
                let path: Option<String> = conn
                    .query_row("SELECT relative_path FROM assets WHERE id = ?1", [a], |r| {
                        r.get(0)
                    })
                    .optional()?;
                if let Some(p) = path {
                    pictures.insert(a.to_string(), p);
                }
            }
        }
        (things(&conn)?, list, pictures)
    };
    if list.is_empty() {
        return Err(CoreError::NotFound(
            "those opponents are no longer in that project".into(),
        ));
    }
    let to = things(&project.db().conn())?;
    // Read them all before anything is saved.
    let mut ready = vec![];
    for item in list {
        let data: AiOpponentData = serde_json::from_value(item.data).map_err(|e| {
            CoreError::Validation(format!("\"{}\" could not be read: {e}", item.name))
        })?;
        ready.push((item.name, data));
    }
    let mut out = vec![];
    for (name, data) in ready {
        let mut m = Match {
            from: &from,
            to: &to,
            missing: BTreeSet::new(),
        };
        let mut data = m.opponent(data);
        if let Some(a) = data.icon_asset_id.take() {
            data.icon_asset_id = pictures
                .get(&a)
                .and_then(|p| assets::safe_resolve(root, p).ok())
                .and_then(|p| {
                    assets::import(project, &p, AssetKind::Icons, ImportOptions::default()).ok()
                })
                .map(|o| match o {
                    ImportOutcome::Imported { asset } => asset.id,
                    ImportOutcome::Duplicate { existing } => existing.id,
                });
            if data.icon_asset_id.is_none() {
                m.missing.insert("its picture".into());
            }
        }
        let left_out = m.missing.into_iter().collect();
        let saved = save_item(
            project,
            SetupKind::AiOpponent,
            ItemInput {
                id: None,
                name: free_name(project, &name)?,
                data: serde_json::to_value(&data)
                    .map_err(|e| CoreError::Other(format!("the copy could not be saved: {e}")))?,
            },
        )?;
        out.push(CopiedOpponent {
            id: saved.id,
            name: saved.name,
            left_out,
        });
    }
    Ok(out)
}

/// The name itself, or with a number when this game has one called that.
fn free_name(project: &Project, name: &str) -> CoreResult<String> {
    let taken: Vec<String> = list_items(&project.db().conn(), SetupKind::AiOpponent)?
        .into_iter()
        .map(|i| i.name.to_lowercase())
        .collect();
    let mut n = 1;
    let mut out = name.to_string();
    while taken.contains(&out.to_lowercase()) {
        n += 1;
        let short: String = name.chars().take(55).collect();
        out = format!("{} {n}", short.trim_end());
    }
    Ok(out)
}

/// Finds one game's things in another.
struct Match<'a> {
    from: &'a Things,
    to: &'a Things,
    /// What was left out, in words.
    missing: BTreeSet<String>,
}

impl Match<'_> {
    fn find(&mut self, thing: Thing, id: &str, what: &str) -> Option<String> {
        // A double-sided card's back is named by its card.
        if let Some(front) = id.strip_suffix("#back") {
            return self.find(thing, front, what).map(|x| format!("{x}#back"));
        }
        let none = vec![];
        let to = self.to.get(&thing).unwrap_or(&none);
        let name = self
            .from
            .get(&thing)
            .and_then(|l| l.iter().find(|(i, _)| i == id))
            .map(|(_, n)| n.trim().to_lowercase());
        let by_name = |n: &String| to.iter().find(|(_, x)| x.trim().to_lowercase() == *n);
        // Zones and phases have short ids that can mean something else in
        // another game, so a name counts more; elsewhere the id is unique.
        let by_id = to.iter().find(|(i, _)| i == id);
        let found = match thing {
            Thing::Zone | Thing::Phase | Thing::State => name.as_ref().and_then(by_name).or(by_id),
            _ => by_id.or_else(|| name.as_ref().and_then(by_name)),
        };
        if let Some((i, _)) = found {
            return Some(i.clone());
        }
        // Not a thing of the other game either, such as "any element".
        if name.is_none() && thing == Thing::Element {
            return Some(id.to_string());
        }
        let label = self
            .from
            .get(&thing)
            .and_then(|l| l.iter().find(|(i, _)| i == id))
            .map(|(_, n)| format!("{what}: this game has no \"{n}\""))
            .unwrap_or_else(|| format!("{what}: it named something that no longer exists"));
        self.missing.insert(label);
        None
    }

    fn list(&mut self, thing: Thing, ids: Vec<String>, what: &str) -> Vec<String> {
        ids.into_iter()
            .filter_map(|i| self.find(thing, &i, what))
            .collect()
    }

    fn amounts(
        &mut self,
        thing: Thing,
        m: BTreeMap<String, i64>,
        what: &str,
    ) -> BTreeMap<String, i64> {
        m.into_iter()
            .filter_map(|(i, n)| Some((self.find(thing, &i, what)?, n)))
            .collect()
    }

    /// `None`: nothing is left of a filter that had something in it (an
    /// empty one would mean "any card").
    fn filter(&mut self, f: CardFilter, what: &str) -> Option<CardFilter> {
        let any = f.is_empty();
        let out = CardFilter {
            card_ids: self.list(Thing::Card, f.card_ids, what),
            card_type_ids: self.list(Thing::CardType, f.card_type_ids, what),
            element_ids: self.list(Thing::Element, f.element_ids, what),
            keyword_ids: self.list(Thing::Keyword, f.keyword_ids, what),
        };
        (any || !out.is_empty()).then_some(out)
    }

    /// A condition from the builder, by the names of its fields. False when
    /// something in it does not exist here.
    fn condition(&mut self, v: &mut Value, what: &str) -> bool {
        match v {
            Value::Array(a) => a.iter_mut().all(|x| self.condition(x, what)),
            Value::Object(o) => o.iter_mut().all(|(k, x)| match (Thing::of_key(k), &*x) {
                (Some(t), Value::String(s)) if !s.is_empty() => match self.find(t, s, what) {
                    Some(id) => {
                        *x = Value::String(id);
                        true
                    }
                    None => false,
                },
                _ => self.condition(x, what),
            }),
            _ => true,
        }
    }

    /// Abilities, by the names of what they use. What an effect uses can be
    /// in a setting of any name, so an id is known by what it belongs to.
    /// An ability that needs something this game lacks is left out whole.
    fn abilities(&mut self, list: Vec<Ability>, what: &str) -> Vec<Ability> {
        list.into_iter()
            .filter_map(|a| {
                let mut v = serde_json::to_value(&a).ok()?;
                if !self.ability(&mut v, what) {
                    return None;
                }
                let mut a: Ability = serde_json::from_value(v).ok()?;
                // The shared original stays in its own game.
                a.link = None;
                Some(a)
            })
            .collect()
    }

    fn ability(&mut self, v: &mut Value, what: &str) -> bool {
        match v {
            Value::Array(a) => a.iter_mut().all(|x| self.ability(x, what)),
            Value::Object(o) => o.iter_mut().all(|(k, x)| match (Thing::of_key(k), &*x) {
                (Some(_), Value::String(s)) if s.is_empty() => true,
                (Some(t @ (Thing::Zone | Thing::Phase | Thing::State)), Value::String(s)) => {
                    let id = self.find(t, s, what);
                    id.map(|id| *x = Value::String(id)).is_some()
                }
                _ => self.ability(x, what),
            }),
            Value::String(s) => {
                let front = s.strip_suffix("#back").unwrap_or(s);
                let kind = [
                    Thing::Resource,
                    Thing::Element,
                    Thing::CardType,
                    Thing::Keyword,
                    Thing::Card,
                ]
                .into_iter()
                .find(|t| {
                    let list = self.from.get(t);
                    list.is_some_and(|l| l.iter().any(|(i, _)| i == front))
                });
                match kind.map(|t| self.find(t, s, what)) {
                    None => true,
                    Some(None) => false,
                    Some(Some(id)) => {
                        *s = id;
                        true
                    }
                }
            }
            _ => true,
        }
    }

    /// Without the resource it counts on there is no boss.
    fn boss(&mut self, mut b: BossData) -> Option<BossData> {
        b.resource = self.find(Thing::Resource, &b.resource, "Boss battle")?;
        b.abilities = self.abilities(b.abilities, "Boss abilities");
        for p in &mut b.phases {
            let what = format!("Boss phase \"{}\"", p.name);
            p.summon = std::mem::take(&mut p.summon)
                .into_iter()
                .filter_map(|mut c| {
                    c.card_id = self.find(Thing::Card, &c.card_id, &what)?;
                    c.zone = c.zone.and_then(|z| self.find(Thing::Zone, &z, &what));
                    Some(c)
                })
                .collect();
            p.abilities = self.abilities(std::mem::take(&mut p.abilities), &what);
        }
        Some(b)
    }

    fn goal(&mut self, kind: GoalKind) -> Option<GoalKind> {
        let what = "Goals";
        Some(match kind {
            GoalKind::Reach { resource_id, value } => GoalKind::Reach {
                resource_id: self.find(Thing::Resource, &resource_id, what)?,
                value,
            },
            GoalKind::KeepAbove { resource_id, value } => GoalKind::KeepAbove {
                resource_id: self.find(Thing::Resource, &resource_id, what)?,
                value,
            },
            GoalKind::KeepBelow { resource_id, value } => GoalKind::KeepBelow {
                resource_id: self.find(Thing::Resource, &resource_id, what)?,
                value,
            },
            GoalKind::Lead {
                resource_id,
                margin,
            } => GoalKind::Lead {
                resource_id: self.find(Thing::Resource, &resource_id, what)?,
                margin,
            },
            GoalKind::Control {
                zone_id,
                count,
                cards,
            } => GoalKind::Control {
                zone_id: self.find(Thing::Zone, &zone_id, what)?,
                count,
                cards: self.filter(cards, what)?,
            },
            GoalKind::ZoneAtMost { zone_id, count } => GoalKind::ZoneAtMost {
                zone_id: self.find(Thing::Zone, &zone_id, what)?,
                count,
            },
            GoalKind::Condition { condition } => {
                let mut v = serde_json::to_value(&condition).ok()?;
                if !self.condition(&mut v, what) {
                    return None;
                }
                GoalKind::Condition {
                    condition: serde_json::from_value(v).ok()?,
                }
            }
        })
    }

    fn trigger(&mut self, t: TalkTrigger) -> Option<TalkTrigger> {
        let what = "Talk lines";
        Some(match t {
            TalkTrigger::CardPlayed { whose, cards } => TalkTrigger::CardPlayed {
                whose,
                cards: self.filter(cards, what)?,
            },
            TalkTrigger::CardDestroyed { whose, cards } => TalkTrigger::CardDestroyed {
                whose,
                cards: self.filter(cards, what)?,
            },
            TalkTrigger::CardMoved {
                zone_id,
                whose,
                cards,
            } => TalkTrigger::CardMoved {
                zone_id: self.find(Thing::Zone, &zone_id, what)?,
                whose,
                cards: self.filter(cards, what)?,
            },
            TalkTrigger::StatCrosses {
                resource_id,
                whose,
                value,
                below,
            } => TalkTrigger::StatCrosses {
                resource_id: self.find(Thing::Resource, &resource_id, what)?,
                whose,
                value,
                below,
            },
            other => other,
        })
    }

    fn opponent(&mut self, mut d: AiOpponentData) -> AiOpponentData {
        d.rule_goals = std::mem::take(&mut d.rule_goals)
            .into_iter()
            .filter_map(|mut t| {
                // The key is the goal's kind and what it is about.
                if let Some((kind, id)) = t.key.clone().split_once(':') {
                    let thing = match kind {
                        "keepCards" => Some(Thing::Zone),
                        "condition" => None,
                        _ => Some(Thing::Resource),
                    };
                    if let Some(thing) = thing {
                        let id = self.find(thing, id, "Goals from the rules")?;
                        t.key = format!("{kind}:{id}");
                    }
                }
                Some(t)
            })
            .collect();
        d.goals = std::mem::take(&mut d.goals)
            .into_iter()
            .filter_map(|mut g| {
                g.kind = self.goal(g.kind)?;
                Some(g)
            })
            .collect();
        d.staged = std::mem::take(&mut d.staged)
            .into_iter()
            .filter_map(|mut s| {
                s.resource_id = self.find(Thing::Resource, &s.resource_id, "Staged goals")?;
                Some(s)
            })
            .collect();
        let h = &mut d.handicap;
        let what = "Handicaps";
        h.start = self.amounts(Thing::Resource, std::mem::take(&mut h.start), what);
        h.per_turn = self.amounts(Thing::Resource, std::mem::take(&mut h.per_turn), what);
        h.start_pools = self.amounts(Thing::Element, std::mem::take(&mut h.start_pools), what);
        h.per_turn_pools =
            self.amounts(Thing::Element, std::mem::take(&mut h.per_turn_pools), what);
        if let DeckChoice::Always { deck_id } = &d.deck {
            d.deck = match self.find(Thing::Deck, deck_id, "Deck") {
                Some(deck_id) => DeckChoice::Always { deck_id },
                None => DeckChoice::PlayerChooses,
            };
        }
        d.suggested_deck_id = d
            .suggested_deck_id
            .take()
            .and_then(|i| self.find(Thing::Deck, &i, "Suggested deck"));
        let what = "Card preferences";
        d.cards.favorite = self
            .filter(std::mem::take(&mut d.cards.favorite), what)
            .unwrap_or_default();
        d.cards.avoid = self
            .filter(std::mem::take(&mut d.cards.avoid), what)
            .unwrap_or_default();
        d.opening.keep_cards = self.list(
            Thing::Card,
            std::mem::take(&mut d.opening.keep_cards),
            "Opening hand",
        );
        d.talk = std::mem::take(&mut d.talk)
            .into_iter()
            .filter_map(|mut t| {
                t.when = self.trigger(t.when)?;
                Some(t)
            })
            .collect();
        d.boss = d.boss.take().and_then(|b| self.boss(b));
        d
    }
}
