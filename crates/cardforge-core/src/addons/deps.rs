//! Dependencies between addons (addons milestone 5).
//!
//! Dependencies are checked, never downloaded. A required dependency must be
//! installed in the project already, or be in the addon library, in which
//! case it is installed first, in the same preview and transaction. The
//! order is worked out here: dependencies before the addons that need them.
//! A version clash (two addons need versions that no single version fits)
//! and a cycle are refused, naming both sides.

use super::library::Library;
use super::AddonManifest;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// An addon installed in the project, as far as dependencies care.
#[derive(Debug, Clone)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    /// (dependency id, range, optional)
    pub needs: Vec<(String, String, bool)>,
}

pub fn installed(conn: &Connection) -> rusqlite::Result<Vec<Installed>> {
    let mut st = conn.prepare("SELECT id, name, version, manifest FROM addons")?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut out = vec![];
    for row in rows {
        let (id, name, version, manifest) = row?;
        let m: Value = serde_json::from_str(&manifest).unwrap_or_default();
        let needs = m["dependencies"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|d| {
                        (
                            d["id"].as_str().unwrap_or_default().to_string(),
                            d["version"].as_str().unwrap_or_default().to_string(),
                            d["optional"] == Value::Bool(true),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(Installed {
            id,
            name,
            version,
            needs,
        });
    }
    Ok(out)
}

/// A dependency to install from the library before the addon that needs it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChainStep {
    pub path: PathBuf,
    pub id: String,
    pub name: String,
    pub version: String,
    /// The addon (by name) that needs it, and the range it asked for.
    pub needed_by: String,
}

#[derive(Debug, Clone, Default)]
pub struct Resolution {
    /// In install order.
    pub chain: Vec<ChainStep>,
    pub blockers: Vec<String>,
}

/// Addons picked from the library so far: id -> (version, name, who asked
/// with which range).
type Chosen = BTreeMap<String, (String, String, Vec<(String, String)>)>;

fn fits(range: &str, version: &str) -> bool {
    semver::VersionReq::parse(range)
        .ok()
        .zip(semver::Version::parse(version).ok())
        .is_some_and(|(r, v)| r.matches(&v))
}

/// Which installed addons need `id`, and with which range ("Storm pack needs ^1.0").
fn installed_needing(installed: &[Installed], id: &str) -> Vec<(String, String)> {
    installed
        .iter()
        .flat_map(|a| {
            a.needs
                .iter()
                .filter(|(d, _, optional)| d == id && !optional)
                .map(|(_, r, _)| (a.name.clone(), r.clone()))
        })
        .collect()
}

/// Work out what `root` needs: what is missing, what the library provides
/// and in which order, and what cannot be resolved.
pub fn resolve(root: &AddonManifest, installed: &[Installed], lib: &Library) -> Resolution {
    let mut r = Resolution::default();
    // id -> (version, name, who asked with which range)
    let mut chosen: Chosen = BTreeMap::new();
    let mut stack: Vec<(String, String)> = vec![(root.id.clone(), root.name.clone())];
    visit(root, installed, lib, &mut stack, &mut chosen, &mut r);
    r.blockers.dedup();
    r
}

fn visit(
    m: &AddonManifest,
    installed: &[Installed],
    lib: &Library,
    stack: &mut Vec<(String, String)>,
    chosen: &mut Chosen,
    r: &mut Resolution,
) {
    for d in &m.dependencies {
        let Ok(range) = semver::VersionReq::parse(&d.version) else {
            r.blockers.push(format!(
                "{} gives \"{}\" as the version range of {}, which is not a valid range",
                m.name, d.version, d.id
            ));
            continue;
        };
        if let Some(have) = installed.iter().find(|a| a.id == d.id) {
            if !range.matches(
                &semver::Version::parse(&have.version).unwrap_or(semver::Version::new(0, 0, 0)),
            ) {
                let others: Vec<String> = installed_needing(installed, &d.id)
                    .into_iter()
                    .map(|(who, range)| format!("{who} needs {range}"))
                    .collect();
                let why = if others.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", others.join(", "))
                };
                r.blockers.push(format!(
                    "{} needs {} {}, but this project has version {}{why}",
                    m.name, have.name, d.version, have.version
                ));
            }
            continue;
        }
        if let Some(pos) = stack.iter().position(|(id, _)| id == &d.id) {
            let mut names: Vec<String> = stack[pos..].iter().map(|(_, n)| n.clone()).collect();
            names.push(stack[pos].1.clone());
            r.blockers
                .push(format!("dependency cycle: {}", names.join(" needs ")));
            continue;
        }
        if let Some((version, name, asked)) = chosen.get_mut(&d.id) {
            if !range
                .matches(&semver::Version::parse(version).unwrap_or(semver::Version::new(0, 0, 0)))
            {
                let other = asked
                    .first()
                    .map(|(who, rg)| format!("{who} needs {rg}"))
                    .unwrap_or_default();
                r.blockers.push(format!(
                    "version clash: {} needs {name} {}, but {other}",
                    m.name, d.version
                ));
            } else {
                asked.push((m.name.clone(), d.version.clone()));
            }
            continue;
        }
        if d.optional {
            continue;
        }
        let Some(entry) = lib.best(&d.id, Some(&range)) else {
            let others: Vec<String> = lib
                .versions_of(&d.id)
                .iter()
                .filter_map(|e| e.manifest.as_ref().map(|m| m.version.clone()))
                .collect();
            let hint = if others.is_empty() {
                String::new()
            } else {
                format!(
                    "; the addon library has version {}, which does not fit",
                    others.join(", ")
                )
            };
            r.blockers.push(format!(
                "{} needs the addon {} {} installed first{hint}",
                m.name, d.id, d.version
            ));
            continue;
        };
        let dm = entry
            .manifest
            .clone()
            .expect("valid library entries have a manifest");
        chosen.insert(
            d.id.clone(),
            (
                dm.version.clone(),
                dm.name.clone(),
                vec![(m.name.clone(), d.version.clone())],
            ),
        );
        stack.push((dm.id.clone(), dm.name.clone()));
        visit(&dm, installed, lib, stack, chosen, r);
        stack.pop();
        r.chain.push(ChainStep {
            path: entry.path.clone(),
            id: dm.id.clone(),
            name: dm.name.clone(),
            version: dm.version.clone(),
            needed_by: format!("{} ({})", m.name, d.version),
        });
    }
}

/// Installed addons whose required range does not accept `version` of `id`
/// (for updates: "Storm pack needs Five Realms ^1.0").
pub fn dependents_refusing(installed: &[Installed], id: &str, version: &str) -> Vec<String> {
    installed_needing(installed, id)
        .into_iter()
        .filter(|(_, range)| !fits(range, version))
        .map(|(who, range)| format!("{who} needs {range}"))
        .collect()
}
