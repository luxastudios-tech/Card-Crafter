//! Installing an addon into a project (addons milestone 2).
//!
//! An install copies the addon's content into the project, so the project
//! stays complete and portable; nothing links to a file elsewhere. Every
//! install can be previewed first: the preview runs the same code inside a
//! transaction that is rolled back, without copying files, so its report is
//! exactly what the real install does.
//!
//! The real install writes a `pre-addon-…` backup, copies new asset files and
//! effect folders under new names (never overwriting), then writes everything
//! else in one database transaction. If anything fails, the transaction rolls
//! back and the copied files are deleted again.

use super::content::{self, keyed, plural, CardsFile, ContentItem, Mapper, SetupFile};
use super::deps::{self, ChainStep};
use super::library::Library;
use super::manifest::AddonType;
use super::package::{self, EntryKind, Package, MANIFEST_FILE};
use super::{inspect_package, AddonStatus};
use crate::db::Database;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{atomic_write, now_iso};
use crate::project::Project;
use crate::scripting::Sandbox;
use crate::setup::cards::{self, CardInput};
use crate::setup::model::{GameRules, SetupKind};
use crate::setup::ready::rules_to_play;
use crate::setup::refs::{self, kind_code, State};
use crate::setup::{list_items, templates, validate};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

const MAX_NAME: usize = 60;

/// What to do with an addon item whose name is already used in the project.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NameChoice {
    /// Use the project's item instead; references are pointed at it.
    UseExisting,
    /// Install the addon's item under a new name, such as "Fire (Five Realms)".
    Rename,
    /// Overwrite the project's item with the addon's (needs confirmation).
    Replace,
}

/// What to do when a game addon brings rules and the project already has some.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RulesChoice {
    #[default]
    Keep,
    Replace,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallOptions {
    /// Install the addon's sample cards (off by default).
    pub include_cards: bool,
    pub rules: RulesChoice,
    /// Choices for name clashes, by item key; missing keys use the default (rename).
    pub names: BTreeMap<String, NameChoice>,
    /// Needed when any choice replaces something in the project.
    pub confirmed: bool,
}

/// Something the user must decide (or that blocks the install).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub item_key: String,
    /// The kind label, e.g. "element".
    pub kind: String,
    pub name: String,
    pub message: String,
    pub choices: Vec<NameChoice>,
    pub default: NameChoice,
    /// The project's item is untouched demo content: replacing it is the
    /// default and needs no confirmation (the addon's copy takes its place,
    /// keeping its id, so cards and demo decks that use it keep working).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub demo: bool,
}

/// Everything known before installing: the package check, choices to make,
/// and blockers that stop the install whatever is chosen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    pub report: super::AddonReport,
    pub conflicts: Vec<Conflict>,
    /// The game addon has rules and so does the project.
    pub rules_conflict: bool,
    /// The project's rules are untouched demo rules: replacing them with the
    /// addon's is the default and needs no confirmation.
    pub rules_demo: bool,
    pub blockers: Vec<String>,
    /// Dependencies that come from the addon library, installed first, in order.
    pub chain: Vec<ChainStep>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    pub addon_id: String,
    pub name: String,
    pub version: String,
    pub preview: bool,
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub used_existing: Vec<String>,
    pub renamed: Vec<String>,
    pub assets_added: usize,
    pub assets_reused: usize,
    pub effects_added: Vec<String>,
    pub effects_kept: Vec<String>,
    pub cards_added: usize,
    /// Untouched demo cards that took the addon's version (keeping their ids).
    pub cards_replaced: usize,
    pub cards_skipped: Vec<String>,
    pub rules: String,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<PathBuf>,
    /// What installing each dependency from the library did, in order.
    pub dependencies_installed: Vec<InstallReport>,
}

/// One addon installed in a project, as listed on the Addons screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(rename = "type")]
    pub kind: AddonType,
    pub author: String,
    pub description: String,
    pub installed_at: String,
    /// Items the addon installed that still exist.
    pub items: usize,
    /// Of those, items the user has changed since.
    pub edited: usize,
}

pub(crate) fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

/// Existing items of every kind: lowercase name -> (id, name, owning addon).
pub(crate) type Existing = HashMap<SetupKind, HashMap<String, (String, String, Option<String>)>>;

pub(crate) fn existing_items(conn: &rusqlite::Connection) -> CoreResult<Existing> {
    let mut owners: HashMap<(String, String), String> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT kind, item_id, addon_id FROM addon_items")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (k, id, a) = row?;
            owners.insert((k, id), a);
        }
    }
    let mut out = Existing::new();
    for kind in SetupKind::ALL {
        let map = list_items(conn, kind)?
            .into_iter()
            .map(|i| {
                let owner = owners
                    .get(&(kind_code(kind).to_string(), i.id.clone()))
                    .cloned();
                (i.name.to_lowercase(), (i.id, i.name, owner))
            })
            .collect();
        out.insert(kind, map);
    }
    Ok(out)
}

fn addon_name(conn: &rusqlite::Connection, id: &str) -> CoreResult<Option<String>> {
    Ok(conn
        .query_row("SELECT name FROM addons WHERE id = ?1", [id], |r| r.get(0))
        .optional()?)
}

/// Whether a project item is demo content the person has never edited
/// (editing clears the demo flag).
pub(crate) fn untouched_demo(
    conn: &rusqlite::Connection,
    kind: SetupKind,
    id: &str,
) -> CoreResult<bool> {
    let flag: Option<i64> = conn
        .query_row(
            &format!("SELECT is_demo FROM {} WHERE id = ?1", kind.table()),
            [id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(flag == Some(1))
}

/// The demo addon no longer owns an item another addon took over; once it
/// owns nothing, it is forgotten.
fn release_from_demo(tx: &Transaction<'_>, kind: &str, id: &str) -> CoreResult<()> {
    tx.execute(
        "DELETE FROM addon_items WHERE addon_id = ?1 AND kind = ?2 AND item_id = ?3",
        params![super::demo::DEMO_ADDON_ID, kind, id],
    )?;
    let left: i64 = tx.query_row(
        "SELECT count(*) FROM addon_items WHERE addon_id = ?1",
        [super::demo::DEMO_ADDON_ID],
        |r| r.get(0),
    )?;
    if left == 0 {
        tx.execute(
            "DELETE FROM addons WHERE id = ?1",
            [super::demo::DEMO_ADDON_ID],
        )?;
    }
    Ok(())
}

/// Check the package and compare it with the project: what must be chosen,
/// and what stops the install.
pub fn plan(project: &Project, pkg: &Package, sandbox: &Sandbox) -> CoreResult<InstallPlan> {
    plan_with(project, pkg, sandbox, false)
}

/// `updating`: the package is a new version of an installed addon, so being
/// installed already is expected and name clashes with its own items are not conflicts.
pub(crate) fn plan_with(
    project: &Project,
    pkg: &Package,
    sandbox: &Sandbox,
    updating: bool,
) -> CoreResult<InstallPlan> {
    let conn = project.db().conn();
    plan_conn(&conn, pkg, sandbox, updating)
}

/// The plan against a connection (or a transaction, when dependencies from
/// the library were installed into it first). Dependencies must be installed.
fn plan_conn(
    conn: &Connection,
    pkg: &Package,
    sandbox: &Sandbox,
    updating: bool,
) -> CoreResult<InstallPlan> {
    let report = inspect_package(pkg, sandbox);
    let mut blockers = vec![];
    let mut conflicts = vec![];
    let mut rules_conflict = false;
    let mut rules_demo = false;
    match report.status {
        AddonStatus::Invalid => blockers.push("the addon did not pass its checks".into()),
        AddonStatus::Incompatible => blockers.extend(
            report
                .incompatible
                .iter()
                .map(|i| format!("incompatible: {i}")),
        ),
        AddonStatus::Valid => {}
    }
    let m = &pkg.manifest;
    if let Some(v) = conn
        .query_row("SELECT version FROM addons WHERE id = ?1", [&m.id], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
    {
        if !updating {
            blockers.push(format!(
                "{} {v} is already installed in this project; choose Update on the Addons screen to install a new version",
                m.name
            ));
        }
    }
    for c in &m.conflicts {
        if let Some(name) = addon_name(conn, &c.id)? {
            let why = if c.reason.trim().is_empty() {
                String::new()
            } else {
                format!(": {}", c.reason.trim())
            };
            blockers.push(format!(
                "this addon cannot share a project with {name}{why}"
            ));
        }
    }
    let installed: Vec<(String, String, String)> = {
        let mut stmt = conn.prepare("SELECT id, version, manifest FROM addons")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for (id, _, manifest) in &installed {
        let other: Value = serde_json::from_str(manifest).unwrap_or_default();
        let lists_us = other["conflicts"]
            .as_array()
            .is_some_and(|a| a.iter().any(|c| c["id"] == json!(m.id)));
        if lists_us {
            blockers.push(format!(
                "{} (already installed) cannot share a project with this addon",
                other["name"].as_str().unwrap_or(id)
            ));
        }
    }
    let present = deps::installed(conn)?;
    blockers.extend(deps::resolve(m, &present, &Library::none()).blockers);
    if updating {
        let refusing = deps::dependents_refusing(&present, &m.id, &m.version);
        if !refusing.is_empty() {
            blockers.push(format!(
                "version {} does not fit what other installed addons need: {}",
                m.version,
                refusing.join(", ")
            ));
        }
    }

    if report.status != AddonStatus::Invalid {
        let rules = rules_to_play(conn)?;
        if let Some(r) = &rules {
            for z in &report.requires_zones {
                if !r.zones.iter().any(|x| &x.id == z) {
                    blockers.push(format!(
                        "the project's game rules have no zone \"{z}\", which this pack uses"
                    ));
                }
            }
            for p in &report.requires_phases {
                if !r.phases.iter().any(|x| &x.id == p) {
                    blockers.push(format!(
                        "the project's game rules have no phase \"{p}\", which this pack uses"
                    ));
                }
            }
        } else if !report.requires_zones.is_empty() || !report.requires_phases.is_empty() {
            blockers.push("this pack needs a project with game rules (zones and phases); install a game addon or set up the rules first".into());
        }
        rules_conflict = report.has_rules && rules.is_some();
        if rules_conflict {
            let flag: Option<i64> = conn
                .query_row("SELECT is_demo FROM game_rules WHERE id = 1", [], |r| {
                    r.get(0)
                })
                .optional()?;
            rules_demo = flag == Some(1);
        }
        if let (false, Ok((setup, _))) = (updating, content::parse(pkg)) {
            let existing = existing_items(conn)?;
            for it in &setup.items {
                if let Some((id, name, owner)) =
                    existing[&it.kind].get(&it.name.trim().to_lowercase())
                {
                    if untouched_demo(conn, it.kind, id)? {
                        conflicts.push(Conflict {
                            item_key: it.key.clone(),
                            kind: it.kind.label().into(),
                            name: it.name.clone(),
                            message: format!(
                                "This project's demo content has a {} named \"{name}\" that you haven't changed. The addon's version replaces it, so cards and demo decks that use it keep working.",
                                it.kind.label()
                            ),
                            choices: vec![
                                NameChoice::Replace,
                                NameChoice::Rename,
                                NameChoice::UseExisting,
                            ],
                            default: NameChoice::Replace,
                            demo: true,
                        });
                        continue;
                    }
                    let (message, choices) = match owner {
                        None => (
                            format!(
                                "This project already has a {} named \"{name}\".",
                                it.kind.label()
                            ),
                            vec![
                                NameChoice::Rename,
                                NameChoice::UseExisting,
                                NameChoice::Replace,
                            ],
                        ),
                        Some(a) => (
                            format!(
                                "The addon {} already installed a {} named \"{name}\".",
                                addon_name(conn, a)?.unwrap_or_else(|| a.clone()),
                                it.kind.label()
                            ),
                            vec![NameChoice::Rename, NameChoice::UseExisting],
                        ),
                    };
                    conflicts.push(Conflict {
                        item_key: it.key.clone(),
                        kind: it.kind.label().into(),
                        name: it.name.clone(),
                        message,
                        choices,
                        default: NameChoice::Rename,
                        demo: false,
                    });
                }
            }
        }
    }
    Ok(InstallPlan {
        report,
        conflicts,
        rules_conflict,
        rules_demo,
        blockers,
        chain: vec![],
    })
}

/// The plan, using the addon library for missing dependencies: those found
/// there are installed first (dependencies before what needs them), so the
/// addon itself is planned against a project that has them, inside a
/// transaction that is rolled back.
pub fn plan_using(
    project: &Project,
    pkg: &Package,
    sandbox: &Sandbox,
    lib: &Library,
) -> CoreResult<InstallPlan> {
    let (res, plain) = {
        let conn = project.db().conn();
        let present = deps::installed(&conn)?;
        (
            deps::resolve(&pkg.manifest, &present, lib),
            deps::resolve(&pkg.manifest, &present, &Library::none()).blockers,
        )
    };
    if res.chain.is_empty() || !res.blockers.is_empty() {
        let mut plan = plan_with(project, pkg, sandbox, false)?;
        // The library-aware messages replace the plain ones about dependencies.
        plan.blockers.retain(|b| !plain.contains(b));
        plan.blockers.extend(res.blockers);
        return Ok(plan);
    }
    let pkgs = read_chain(&res.chain)?;
    let root = project.root().to_path_buf();
    let mut out = None;
    let r = project.db().with_transaction(|tx| {
        let mut blockers = vec![];
        for (step, p) in res.chain.iter().zip(&pkgs) {
            let sp = plan_conn(tx, p, sandbox, false)?;
            if !sp.blockers.is_empty() {
                blockers.push(format!(
                    "{} {} (from the addon library): {}",
                    step.name,
                    step.version,
                    sp.blockers.join("; ")
                ));
                break;
            }
            let (setup, cards) = content::parse(p).map_err(|e| refuse(e.join("; ")))?;
            let opts = InstallOptions::default();
            let mut ctx = Ctx {
                root: &root,
                pkg: p,
                opts: &opts,
                demo: false,
                preview: true,
                shared_ids: false,
                created: vec![],
            };
            if let Err(e) = install_tx(tx, &mut ctx, &setup, &cards) {
                blockers.push(format!(
                    "{} {} (from the addon library): {}",
                    step.name,
                    step.version,
                    super::message(e)
                ));
                break;
            }
        }
        let mut plan = plan_conn(tx, pkg, sandbox, false)?;
        if !blockers.is_empty() {
            plan.blockers.retain(|b| !plain.contains(b));
            blockers.extend(std::mem::take(&mut plan.blockers));
            plan.blockers = blockers;
        }
        plan.chain = res.chain.clone();
        out = Some(plan);
        Err::<(), _>(CoreError::Cancelled("plan".into()))
    });
    match (r, out) {
        (Err(CoreError::Cancelled(_)), Some(plan)) => Ok(plan),
        (Err(e), _) => Err(e),
        (Ok(()), _) => unreachable!("the plan always rolls back"),
    }
}

fn read_chain(chain: &[ChainStep]) -> CoreResult<Vec<Package>> {
    chain
        .iter()
        .map(|s| package::read(&s.path, super::Limits::default()))
        .collect()
}

/// Like [`preview`], installing dependencies from the library first.
pub fn preview_using(
    project: &Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &InstallOptions,
    lib: &Library,
) -> CoreResult<InstallReport> {
    let plan = plan_using(project, pkg, sandbox, lib)?;
    if plan.chain.is_empty() {
        return preview(project, pkg, sandbox, opts);
    }
    check_plan(&plan, opts)?;
    let mut created = vec![];
    let root = project.root().to_path_buf();
    let mut out = None;
    let r = project.db().with_transaction(|tx| {
        out = Some(chain_tx(
            tx,
            &root,
            pkg,
            &plan.chain,
            opts,
            true,
            &mut created,
        )?);
        Err::<(), _>(CoreError::Cancelled("preview".into()))
    });
    match (r, out) {
        (Err(CoreError::Cancelled(_)), Some(report)) => Ok(report),
        (Err(e), _) => Err(e),
        (Ok(()), _) => unreachable!("the preview always rolls back"),
    }
}

/// Like [`install`], installing dependencies from the library first: one
/// backup, one transaction for the whole chain.
pub fn install_using(
    project: &mut Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &InstallOptions,
    lib: &Library,
) -> CoreResult<InstallReport> {
    if project.is_read_only() {
        return Err(refuse("project is open read-only"));
    }
    let plan = plan_using(project, pkg, sandbox, lib)?;
    if plan.chain.is_empty() {
        return install(project, pkg, sandbox, opts);
    }
    check_plan(&plan, opts)?;
    let backup_dir = crate::backup::create_safety_backup(project, "addon")?;
    let root = project.root().to_path_buf();
    let mut created = vec![];
    let result = project
        .db()
        .with_transaction(|tx| chain_tx(tx, &root, pkg, &plan.chain, opts, false, &mut created));
    let mut report = match result {
        Ok(r) => r,
        Err(e) => {
            for p in created.iter().rev() {
                if p.is_dir() {
                    let _ = std::fs::remove_dir_all(p);
                } else {
                    let _ = std::fs::remove_file(p);
                }
            }
            return Err(e);
        }
    };
    report.backup = Some(backup_dir);
    project.sync_addons()?;
    Ok(report)
}

fn chain_tx(
    tx: &Transaction<'_>,
    root: &Path,
    pkg: &Package,
    chain: &[ChainStep],
    opts: &InstallOptions,
    preview: bool,
    created: &mut Vec<PathBuf>,
) -> CoreResult<InstallReport> {
    let pkgs = read_chain(chain)?;
    let mut done = vec![];
    let dep_opts = InstallOptions::default();
    for (step, p) in chain.iter().zip(&pkgs) {
        let (setup, cards) = content::parse(p).map_err(|e| refuse(e.join("; ")))?;
        let mut ctx = Ctx {
            root,
            pkg: p,
            opts: &dep_opts,
            demo: false,
            preview,
            shared_ids: false,
            created: vec![],
        };
        let r = install_tx(tx, &mut ctx, &setup, &cards);
        created.append(&mut ctx.created);
        done.push(r.map_err(|e| {
            refuse(format!(
                "nothing was installed: {} {}: {}",
                step.name,
                step.version,
                super::message(e)
            ))
        })?);
    }
    let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
    let mut ctx = Ctx {
        root,
        pkg,
        opts,
        demo: false,
        preview,
        shared_ids: false,
        created: vec![],
    };
    let r = install_tx(tx, &mut ctx, &setup, &cards);
    created.append(&mut ctx.created);
    let mut report = r?;
    report.dependencies_installed = done;
    Ok(report)
}

fn check_plan(plan: &InstallPlan, opts: &InstallOptions) -> CoreResult<()> {
    if !plan.blockers.is_empty() {
        return Err(refuse(format!(
            "the addon cannot be installed: {}",
            plan.blockers.join("; ")
        )));
    }
    if !plan.report.errors.is_empty() {
        return Err(refuse(format!(
            "the addon did not pass its checks: {}",
            plan.report.errors.join("; ")
        )));
    }
    for c in &plan.conflicts {
        let choice = opts.names.get(&c.item_key).copied().unwrap_or(c.default);
        if !c.choices.contains(&choice) {
            return Err(refuse(format!(
                "\"{}\": that choice is not available for this name clash",
                c.name
            )));
        }
    }
    let replaces = plan
        .conflicts
        .iter()
        .any(|c| !c.demo && opts.names.get(&c.item_key) == Some(&NameChoice::Replace))
        || (plan.rules_conflict && !plan.rules_demo && opts.rules == RulesChoice::Replace);
    if replaces && !opts.confirmed {
        return Err(CoreError::Cancelled(
            "replacing items or rules in the project needs confirmation".into(),
        ));
    }
    Ok(())
}

/// Run the install in a transaction that is rolled back, and copy no files.
pub fn preview(
    project: &Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &InstallOptions,
) -> CoreResult<InstallReport> {
    let plan = plan(project, pkg, sandbox)?;
    check_plan(&plan, opts)?;
    let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
    let mut captured = None;
    let res = project.db().with_transaction(|tx| {
        let mut ctx = Ctx {
            root: project.root(),
            pkg,
            opts,
            demo: false,
            preview: true,
            shared_ids: false,
            created: vec![],
        };
        captured = Some(install_tx(tx, &mut ctx, &setup, &cards)?);
        Err(CoreError::Cancelled("preview".into()))
    });
    match (res, captured) {
        (Err(CoreError::Cancelled(_)), Some(r)) => Ok(r),
        (Err(e), _) => Err(e),
        (Ok(()), _) => unreachable!("the preview always rolls back"),
    }
}

/// Install for real: backup, copy files, one transaction, then record the
/// addon in `project.json`.
pub fn install(
    project: &mut Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &InstallOptions,
) -> CoreResult<InstallReport> {
    install_as(project, pkg, sandbox, opts, false, true, false)
}

/// `demo`: items are flagged as demo content (the built-in demo addon).
/// `backup`: write a `pre-addon-…` backup first (skipped for brand-new projects).
/// `shared_ids`: new items get ids worked out from the addon and their keys,
/// so every computer that installs it names them alike (published games).
pub(crate) fn install_as(
    project: &mut Project,
    pkg: &Package,
    sandbox: &Sandbox,
    opts: &InstallOptions,
    demo: bool,
    backup: bool,
    shared_ids: bool,
) -> CoreResult<InstallReport> {
    if project.is_read_only() {
        return Err(refuse("project is open read-only"));
    }
    let plan = plan(project, pkg, sandbox)?;
    check_plan(&plan, opts)?;
    let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
    let backup_dir = if backup {
        Some(crate::backup::create_safety_backup(project, "addon")?)
    } else {
        None
    };
    let root = project.root().to_path_buf();
    let mut ctx = Ctx {
        root: &root,
        pkg,
        opts,
        demo,
        preview: false,
        shared_ids,
        created: vec![],
    };
    let result = project
        .db()
        .with_transaction(|tx| install_tx(tx, &mut ctx, &setup, &cards));
    let mut report = match result {
        Ok(r) => r,
        Err(e) => {
            // The database rolled back; remove the files this install copied.
            for p in ctx.created.iter().rev() {
                if p.is_dir() {
                    let _ = std::fs::remove_dir_all(p);
                } else {
                    let _ = std::fs::remove_file(p);
                }
            }
            return Err(e);
        }
    };
    report.backup = backup_dir;
    project.sync_addons()?;
    Ok(report)
}

pub(crate) fn package_hash(pkg: &Package) -> String {
    package::hash_bytes(pkg.text(MANIFEST_FILE).unwrap_or_default().as_bytes())
}

struct Ctx<'a> {
    root: &'a Path,
    pkg: &'a Package,
    opts: &'a InstallOptions,
    demo: bool,
    preview: bool,
    /// See [`install_as`].
    shared_ids: bool,
    /// Files and folders copied by this install, removed again if it fails.
    created: Vec<PathBuf>,
}

impl Ctx<'_> {
    fn new_id(&self, key: &str) -> String {
        if self.shared_ids {
            shared_id(&self.pkg.manifest.id, key)
        } else {
            uuid::Uuid::new_v4().to_string()
        }
    }
}

/// The id of an addon's item that is the same on every computer. Keys (and
/// asset paths) are unique within an addon.
pub(crate) fn shared_id(addon: &str, key: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(format!("homebrew shared id\n{addon}\n{key}"));
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    uuid::Builder::from_custom_bytes(bytes)
        .into_uuid()
        .to_string()
}

pub(crate) fn base_of(name: &str, data: &Value) -> (String, String) {
    let base = json!({ "name": name, "data": data }).to_string();
    let hash = package::hash_bytes(base.as_bytes());
    (base, hash)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn record(
    tx: &Transaction<'_>,
    addon: &str,
    key: &str,
    kind: &str,
    item_id: &str,
    version: &str,
    base: &str,
    hash: &str,
) -> CoreResult<()> {
    tx.execute(
        "INSERT INTO addon_items(addon_id, item_key, kind, item_id, base_version, base_hash, base_data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![addon, key, kind, item_id, version, hash, base],
    )?;
    Ok(())
}

fn valid_free_id(tx: &Transaction<'_>, id: &str) -> CoreResult<bool> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Ok(false);
    }
    for kind in SetupKind::ALL {
        let n: i64 = tx.query_row(
            &format!("SELECT count(*) FROM {} WHERE id = ?1", kind.table()),
            [id],
            |r| r.get(0),
        )?;
        if n > 0 {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A name for a renamed item: "Fire (Five Realms)", shortened to fit and numbered if needed.
pub(crate) fn renamed(name: &str, addon: &str, taken: &HashSet<String>) -> String {
    let fit = |s: String| -> String { s.chars().take(MAX_NAME).collect() };
    let mut candidate = fit(format!("{name} ({addon})"));
    let mut n = 2;
    while taken.contains(&candidate.to_lowercase()) {
        let suffix = format!(" {n}");
        let head: String = format!("{name} ({addon})")
            .chars()
            .take(MAX_NAME - suffix.chars().count())
            .collect();
        candidate = format!("{head}{suffix}");
        n += 1;
    }
    candidate
}

/// Optional dependencies of `m` that the project does not have.
pub(crate) fn absent_optional(
    conn: &Connection,
    m: &super::AddonManifest,
) -> CoreResult<HashSet<String>> {
    let mut out = HashSet::new();
    for d in m.dependencies.iter().filter(|d| d.optional) {
        if addon_name(conn, &d.id)?.is_none() {
            out.insert(d.id.clone());
        }
    }
    Ok(out)
}

/// Leave out references to absent optional dependencies, with a warning.
pub(crate) fn without_absent(
    conn: &Connection,
    m: &super::AddonManifest,
    setup: &SetupFile,
    cards: &CardsFile,
) -> CoreResult<(SetupFile, CardsFile, Option<String>)> {
    let absent = absent_optional(conn, m)?;
    let (mut setup, mut cards) = (setup.clone(), cards.clone());
    let left_out = content::drop_refs_to(&mut setup, &mut cards, &absent);
    let warning = (!left_out.is_empty()).then(|| {
        let mut ids: Vec<&String> = absent.iter().collect();
        ids.sort();
        format!(
            "left out because {} is not installed: {}",
            ids.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            left_out.into_iter().collect::<Vec<_>>().join(", ")
        )
    });
    Ok((setup, cards, warning))
}

fn install_tx(
    tx: &Transaction<'_>,
    ctx: &mut Ctx<'_>,
    setup: &SetupFile,
    cards_file: &CardsFile,
) -> CoreResult<InstallReport> {
    let m = &ctx.pkg.manifest;
    let mut report = InstallReport {
        addon_id: m.id.clone(),
        name: m.name.clone(),
        version: m.version.clone(),
        preview: ctx.preview,
        ..Default::default()
    };
    let (setup, cards_file, left_out) = without_absent(tx, m, setup, cards_file)?;
    let (setup, cards_file) = (&setup, &cards_file);
    report.warnings.extend(left_out);
    let now = now_iso();
    // First, so the items recorded below can point at it.
    insert_addon_row(tx, ctx.pkg)?;
    let mut ids: HashMap<String, String> = HashMap::new();

    // Items of dependencies, by `addon:key`.
    for d in &m.dependencies {
        let mut stmt =
            tx.prepare("SELECT item_key, item_id FROM addon_items WHERE addon_id = ?1")?;
        let rows = stmt.query_map([&d.id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (k, id) = row?;
            ids.insert(format!("{}:{k}", d.id), id);
        }
    }

    // 1. Assets: reuse identical files, copy the rest under names that never overwrite.
    let mut new_assets: Vec<(String, String)> = vec![];
    for e in ctx.pkg.assets() {
        let EntryKind::Asset(kind, t) = &e.kind else {
            continue;
        };
        let sha = e.hash.trim_start_matches("sha256:");
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM assets WHERE sha256 = ?1 LIMIT 1",
                [sha],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            ids.insert(e.path.clone(), id);
            report.assets_reused += 1;
            continue;
        }
        let file_name = e.path.rsplit('/').next().unwrap_or_default();
        let stem = Path::new(file_name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut rel = format!("assets/{}/{stem}.{}", kind.as_str(), t.extension());
        let mut n = 2;
        loop {
            let in_db: i64 = tx.query_row(
                "SELECT count(*) FROM assets WHERE relative_path = ?1",
                [&rel],
                |r| r.get(0),
            )?;
            if in_db == 0 && !ctx.root.join(&rel).exists() {
                break;
            }
            rel = format!("assets/{}/{stem}-{n}.{}", kind.as_str(), t.extension());
            n += 1;
        }
        if !ctx.preview {
            let bytes = package::read_entry(ctx.pkg, e)?;
            let dest = ctx.root.join(&rel);
            if let Some(dir) = dest.parent() {
                std::fs::create_dir_all(dir).at(dir)?;
            }
            atomic_write(&dest, &bytes)?;
            ctx.created.push(dest);
        }
        let id = ctx.new_id(&e.path);
        tx.execute(
            "INSERT INTO assets(id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![id, kind.as_str(), rel, file_name, sha, e.size as i64, t.mime(), now],
        )?;
        ids.insert(e.path.clone(), id.clone());
        new_assets.push((e.path.clone(), id));
        report.assets_added += 1;
    }

    super::content::apply_credits(tx, &setup.credits, &ids)?;

    // 2. Decide each item: insert, replace, use the existing one, or rename.
    let existing = existing_items(tx)?;
    let mut taken: HashMap<SetupKind, HashSet<String>> = existing
        .iter()
        .map(|(k, m)| (*k, m.keys().cloned().collect()))
        .collect();
    #[derive(PartialEq)]
    enum Plan {
        Insert(String),
        Replace,
        UseExisting,
    }
    let mut plans: Vec<(ContentItem, Plan)> = vec![];
    for it in &setup.items {
        let mut item = it.clone();
        let clash = existing[&it.kind].get(&it.name.trim().to_lowercase());
        let plan = match clash {
            None => {
                let id = match &it.id {
                    Some(id) if valid_free_id(tx, id)? && !ids.values().any(|v| v == id) => {
                        id.clone()
                    }
                    _ => ctx.new_id(&it.key),
                };
                ids.insert(it.key.clone(), id.clone());
                Plan::Insert(id)
            }
            Some((id, name, _)) => match ctx.opts.names.get(&it.key).copied().unwrap_or(
                if !ctx.demo && untouched_demo(tx, it.kind, id)? {
                    NameChoice::Replace
                } else {
                    NameChoice::Rename
                },
            ) {
                NameChoice::UseExisting => {
                    ids.insert(it.key.clone(), id.clone());
                    report
                        .used_existing
                        .push(format!("{} \"{name}\"", it.kind.label()));
                    // The demo claims its own untouched items back (adding the demo twice).
                    if ctx.demo {
                        let row: Option<(i64, String)> = tx
                            .query_row(
                                &format!(
                                    "SELECT is_demo, data FROM {} WHERE id = ?1",
                                    it.kind.table()
                                ),
                                [id],
                                |r| Ok((r.get(0)?, r.get(1)?)),
                            )
                            .optional()?;
                        if let Some((1, data)) = row {
                            let data: Value = serde_json::from_str(&data).unwrap_or_default();
                            record_current(
                                tx,
                                &m.id,
                                &it.key,
                                kind_code(it.kind),
                                id,
                                &m.version,
                                name,
                                &data,
                            )?;
                        }
                    }
                    Plan::UseExisting
                }
                NameChoice::Replace => {
                    ids.insert(it.key.clone(), id.clone());
                    Plan::Replace
                }
                NameChoice::Rename => {
                    let t = taken.entry(it.kind).or_default();
                    let new_name = renamed(it.name.trim(), &m.name, t);
                    t.insert(new_name.to_lowercase());
                    report.renamed.push(format!(
                        "{} \"{}\" was installed as \"{new_name}\"",
                        it.kind.label(),
                        it.name
                    ));
                    item.name = new_name;
                    let id = ctx.new_id(&it.key);
                    ids.insert(it.key.clone(), id.clone());
                    Plan::Insert(id)
                }
            },
        };
        plans.push((item, plan));
    }

    // 2b. Card ids, decided before anything is mapped, so abilities and cards
    // can name cards in any order. Cards that the setup names (such as the
    // token a "create a token" ability makes) come even without sample cards.
    // A card whose name the project already has is the project's card.
    let needed_cards = content::needed_cards(setup, cards_file);
    let mut new_cards: HashSet<String> = HashSet::new();
    let mut adopted_cards: HashSet<String> = HashSet::new();
    for c in &cards_file.cards {
        if !ctx.opts.include_cards && !needed_cards.contains(&c.key) {
            continue;
        }
        let same_name: Option<(String, i64)> = tx
            .query_row(
                "SELECT id, is_demo FROM cards WHERE name = ?1 COLLATE NOCASE AND deleted_at IS NULL ORDER BY is_demo DESC LIMIT 1",
                [c.name.trim()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((id, is_demo)) = same_name {
            // An untouched demo card takes the addon's version and keeps its
            // id, so demo decks that list it keep working.
            if is_demo == 1 && !ctx.demo {
                adopted_cards.insert(c.key.clone());
            }
            ids.insert(c.key.clone(), id);
            continue;
        }
        // Only the official demo keeps its card ids (demo decks refer to them).
        let kept = match (&c.id, ctx.pkg.official && ctx.demo) {
            (Some(id), true) => {
                let n: i64 =
                    tx.query_row("SELECT count(*) FROM cards WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })?;
                (n == 0).then(|| id.clone())
            }
            _ => None,
        };
        let id = kept.unwrap_or_else(|| ctx.new_id(&c.key));
        ids.insert(c.key.clone(), id);
        new_cards.insert(c.key.clone());
    }
    let reverse: HashMap<String, String> =
        ids.iter().map(|(k, v)| (v.clone(), k.clone())).collect();

    // 3. Rules.
    let mut rules_written = false;
    if let Some(rules) = &setup.rules {
        let mut v = serde_json::to_value(rules).unwrap_or_default();
        Mapper::new(&ids).value(&mut v);
        let rules: GameRules =
            serde_json::from_value(v).map_err(|e| refuse(format!("game rules: {e}")))?;
        validate::rules(&rules)?;
        let has_rules = rules_to_play(tx)?.is_some();
        if has_rules && ctx.opts.rules == RulesChoice::Keep {
            report.rules = "This project's game rules were kept.".into();
        } else {
            let was_demo: Option<i64> = tx
                .query_row("SELECT is_demo FROM game_rules WHERE id = 1", [], |r| {
                    r.get(0)
                })
                .optional()?;
            if was_demo == Some(1) && !ctx.demo {
                release_from_demo(tx, "rules", "1")?;
            }
            let mut stored = rules.clone();
            crate::setup::linked::keep(tx, &mut stored)?;
            crate::setup::ready::keep_screens(tx, &mut stored)?;
            tx.execute(
                "INSERT INTO game_rules(id, is_demo, data, updated_at) VALUES (1, ?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET is_demo = excluded.is_demo, data = excluded.data, updated_at = excluded.updated_at",
                params![ctx.demo as i64, serde_json::to_string(&stored).unwrap_or_default(), now],
            )?;
            report.rules = if has_rules {
                "Game rules replaced.".into()
            } else {
                "Game rules installed.".into()
            };
            let (base, hash) = base_of(
                "Game rules",
                &serde_json::to_value(&rules).unwrap_or_default(),
            );
            record(tx, &m.id, "rules", "rules", "1", &m.version, &base, &hash)?;
            rules_written = true;
        }
    } else {
        report.rules = "The addon has no game rules.".into();
    }

    // 4. Items.
    let mut touched: Vec<(SetupKind, String)> = vec![];
    for (it, plan) in &plans {
        if *plan == Plan::UseExisting {
            continue;
        }
        let what = format!("{} \"{}\" ({})", it.kind.label(), it.name, it.key);
        let mut data = it.data.clone();
        let mut mapper = Mapper::new(&ids);
        mapper.value(&mut data);
        if let Some(a) = mapper.missing_assets.iter().next() {
            return Err(refuse(format!(
                "{what}: refers to \"{a}\", which is not in the addon"
            )));
        }
        if let Some(d) = mapper.deps.iter().next() {
            return Err(refuse(format!(
                "{what}: refers to \"{d}\", which is not installed in this project"
            )));
        }
        let name = validate::item_name(&it.name, it.kind.label())
            .map_err(|e| refuse(format!("{what}: {}", super::message(e))))?;
        let data = validate::item_data(it.kind, &data)
            .map_err(|e| refuse(keyed(format!("{what}: {}", super::message(e)), &reverse)))?;
        let table = it.kind.table();
        let id = ids[&it.key].clone();
        match plan {
            Plan::Insert(_) => {
                let next: i64 = tx.query_row(
                    &format!("SELECT coalesce(max(sort_order), -1) + 1 FROM {table}"),
                    [],
                    |r| r.get(0),
                )?;
                tx.execute(
                    &format!("INSERT INTO {table}(id, name, sort_order, is_demo, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)"),
                    params![id, name, next, ctx.demo as i64, data.to_string(), now],
                )
                .map_err(|e| {
                    if e.to_string().contains("UNIQUE") {
                        refuse(format!("two {} are named \"{name}\"", plural(it.kind)))
                    } else {
                        e.into()
                    }
                })?;
                report.added.push(format!("{} \"{name}\"", it.kind.label()));
            }
            Plan::Replace => {
                tx.execute(
                    &format!("UPDATE {table} SET name = ?2, data = ?3, is_demo = 0, updated_at = ?4 WHERE id = ?1"),
                    params![id, name, data.to_string(), now],
                )?;
                release_from_demo(tx, kind_code(it.kind), &id)?;
                report
                    .replaced
                    .push(format!("{} \"{name}\"", it.kind.label()));
            }
            Plan::UseExisting => unreachable!(),
        }
        let (base, hash) = base_of(&name, &data);
        record(
            tx,
            &m.id,
            &it.key,
            kind_code(it.kind),
            &id,
            &m.version,
            &base,
            &hash,
        )?;
        touched.push((it.kind, id));
    }
    for (kind, id) in &touched {
        if *kind == SetupKind::Template {
            templates::publish_tx(
                tx,
                id,
                if ctx.demo {
                    ""
                } else {
                    "Installed from an addon"
                },
            )?;
        }
    }

    // 5. Everything written must resolve.
    let state = State::load(tx)?;
    let broken: Vec<String> = refs::collect(&state)
        .into_iter()
        .filter(|r| {
            touched.iter().any(|(k, id)| r.from.is(*k, id))
                || (rules_written && (r.from.source_kind == "rules" || r.target.in_rules()))
        })
        .filter(|r| !state.resolves(&r.target))
        .map(|r| {
            let msg = match &r.target {
                t if t.in_rules() && rules_written => {
                    format!(
                        "{}: {} (the addon's rules would remove it)",
                        r.from.describe(),
                        state.describe_missing(&r.target)
                    )
                }
                t => format!("{}: {}", r.from.describe(), state.describe_missing(t)),
            };
            keyed(msg, &reverse)
        })
        .collect();
    if !broken.is_empty() {
        return Err(refuse(format!(
            "nothing was installed: {}",
            broken.join("; ")
        )));
    }

    // 6. Effects: copy folders into the project's own effects folder.
    let project_effects = project_effect_ids(ctx.root);
    for (folder, files) in ctx.pkg.effect_folders() {
        let mpath = format!("effects/{folder}/{}", crate::extensions::MANIFEST_FILE);
        let raw = ctx.pkg.text(&mpath).unwrap_or_default();
        let id = serde_json::from_str::<Value>(raw)
            .ok()
            .and_then(|v| v["id"].as_str().map(String::from))
            .unwrap_or_default();
        if project_effects.contains(&id) {
            report.effects_kept.push(format!(
                "\"{id}\": the project already has this effect, so its copy is kept"
            ));
            continue;
        }
        if !ctx.preview {
            let dest = crate::fsutil::unique_path(&ctx.root.join("effects").join(folder));
            std::fs::create_dir_all(&dest).at(&dest)?;
            ctx.created.push(dest.clone());
            for f in files {
                let EntryKind::EffectFile { file, .. } = &f.kind else {
                    continue;
                };
                let bytes = package::read_entry(ctx.pkg, f)?;
                atomic_write(&dest.join(file), &bytes)?;
            }
        }
        let (base, hash) = (raw.to_string(), package::hash_bytes(raw.as_bytes()));
        record(
            tx,
            &m.id,
            &format!("effect.{folder}"),
            "effect",
            &id,
            &m.version,
            &base,
            &hash,
        )?;
        report.effects_added.push(id);
    }

    // 7. Sample cards (and the cards the setup needs).
    for c in cards_file
        .cards
        .iter()
        .filter(|c| ctx.opts.include_cards || needed_cards.contains(&c.key))
    {
        let Some(card_type_id) = ids.get(&c.card_type).cloned() else {
            report.cards_skipped.push(format!(
                "\"{}\" (its card type is not in the addon)",
                c.name
            ));
            continue;
        };
        if adopted_cards.contains(&c.key) {
            let id = ids[&c.key].clone();
            let mut values = Value::Object(c.values.clone());
            Mapper::new(&ids).value(&mut values);
            let template_id = c.template.as_ref().map(|t| ids.get(t).cloned());
            tx.execute_batch("SAVEPOINT addon_card")?;
            let saved = cards::save_tx(
                tx,
                CardInput {
                    id: Some(id.clone()),
                    card_type_id,
                    name: c.name.clone(),
                    values: values.as_object().cloned().unwrap_or_default(),
                    parked: None,
                    template_id,
                    layout: None,
                },
                false,
            );
            match saved {
                Ok(card) => {
                    tx.execute_batch("RELEASE addon_card")?;
                    tx.execute("UPDATE cards SET is_demo = 0 WHERE id = ?1", [&card.id])?;
                    release_from_demo(tx, "card", &card.id)?;
                    let data = serde_json::to_value(&card.values).unwrap_or_default();
                    let (base, hash) = base_of(&card.name, &data);
                    record(
                        tx, &m.id, &c.key, "card", &card.id, &m.version, &base, &hash,
                    )?;
                    report.cards_replaced += 1;
                }
                Err(e) => {
                    tx.execute_batch("ROLLBACK TO addon_card; RELEASE addon_card")?;
                    report.cards_skipped.push(keyed(
                        format!("\"{}\" ({})", c.name, super::message(e)),
                        &reverse,
                    ));
                }
            }
            continue;
        }
        if !new_cards.contains(&c.key) {
            if ctx.demo {
                let row: Option<(String, String, String)> = tx
                    .query_row(
                        "SELECT id, name, data FROM cards WHERE name = ?1 COLLATE NOCASE AND is_demo = 1 AND deleted_at IS NULL",
                        [c.name.trim()],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                if let Some((id, name, data)) = row {
                    let data: Value = serde_json::from_str(&data).unwrap_or_default();
                    record_current(tx, &m.id, &c.key, "card", &id, &m.version, &name, &data)?;
                }
            }
            report.cards_skipped.push(format!(
                "\"{}\" (a card with this name is already in the project)",
                c.name
            ));
            continue;
        }
        let mut values = Value::Object(c.values.clone());
        Mapper::new(&ids).value(&mut values);
        let template_id = c.template.as_ref().map(|t| ids.get(t).cloned());
        let input = CardInput {
            id: ids.get(&c.key).cloned(),
            card_type_id,
            name: c.name.clone(),
            values: values.as_object().cloned().unwrap_or_default(),
            parked: None,
            template_id,
            layout: None,
        };
        tx.execute_batch("SAVEPOINT addon_card")?;
        let saved = if ctx.demo {
            cards::save_tx(tx, input, true)
        } else {
            cards::insert_with_id_tx(tx, input)
        };
        match saved {
            Ok(card) => {
                tx.execute_batch("RELEASE addon_card")?;
                let data = serde_json::to_value(&card.values).unwrap_or_default();
                let (base, hash) = base_of(&card.name, &data);
                record(
                    tx, &m.id, &c.key, "card", &card.id, &m.version, &base, &hash,
                )?;
                report.cards_added += 1;
            }
            Err(e) => {
                tx.execute_batch("ROLLBACK TO addon_card; RELEASE addon_card")?;
                report.cards_skipped.push(keyed(
                    format!("\"{}\" ({})", c.name, super::message(e)),
                    &reverse,
                ));
            }
        }
    }

    // 8. Assets the addon added belong to it.
    for (path, id) in &new_assets {
        let base = json!({ "path": path }).to_string();
        let hash = ctx
            .pkg
            .entries
            .iter()
            .find(|e| &e.path == path)
            .map(|e| e.hash.clone())
            .unwrap_or_default();
        record(
            tx,
            &m.id,
            &format!("asset:{path}"),
            "asset",
            id,
            &m.version,
            &base,
            &hash,
        )?;
    }

    report.warnings.extend(ctx.pkg_warnings());
    Database::audit(
        tx,
        "addon.install",
        &m.id,
        &json!({ "version": m.version, "added": report.added.len(), "replaced": report.replaced.len(), "cards": report.cards_added }),
    )?;
    Ok(report)
}

impl Ctx<'_> {
    fn pkg_warnings(&self) -> Vec<String> {
        let mut out = vec![];
        if !self.opts.include_cards
            && self
                .pkg
                .manifest
                .contents
                .get("cards")
                .copied()
                .unwrap_or(0)
                > 0
        {
            out.push("the addon's sample cards were not installed".into());
        }
        out
    }
}

/// Ids of the effects already in `<project>/effects/`.
pub(crate) fn project_effect_ids(root: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let Ok(dir) = std::fs::read_dir(root.join("effects")) else {
        return out;
    };
    for e in dir.flatten() {
        let m = e.path().join(crate::extensions::MANIFEST_FILE);
        if let Ok(raw) = std::fs::read(&m) {
            if let Some(id) = serde_json::from_slice::<Value>(&raw)
                .ok()
                .and_then(|v| v["id"].as_str().map(String::from))
            {
                out.insert(id);
            }
        }
    }
    out
}

/// The addons installed in a project, with how many of their items still
/// exist and how many the user has edited.
pub fn installed(project: &Project) -> CoreResult<Vec<InstalledInfo>> {
    let conn = project.db().conn();
    let rows: Vec<(String, String, String, String, String)> = {
        let mut stmt = conn.prepare("SELECT id, version, name, manifest, installed_at FROM addons ORDER BY name COLLATE NOCASE")?;
        let r = stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?;
        r.collect::<Result<_, _>>()?
    };
    let mut out = vec![];
    for (id, version, name, manifest, installed_at) in rows {
        let m: Value = serde_json::from_str(&manifest).unwrap_or_default();
        let kind = if m["type"] == "pack" {
            AddonType::Pack
        } else {
            AddonType::Game
        };
        let (items, edited) = item_counts(&conn, &id)?;
        out.push(InstalledInfo {
            id,
            name,
            version,
            kind,
            author: m["author"].as_str().unwrap_or_default().to_string(),
            description: m["description"].as_str().unwrap_or_default().to_string(),
            installed_at,
            items,
            edited,
        });
    }
    Ok(out)
}

/// (items that still exist, items edited since install) for one addon's setup items and cards.
fn item_counts(conn: &rusqlite::Connection, addon: &str) -> CoreResult<(usize, usize)> {
    let mut stmt =
        conn.prepare("SELECT kind, item_id, base_hash FROM addon_items WHERE addon_id = ?1")?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map([addon], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let (mut items, mut edited) = (0, 0);
    for (kind, id, base_hash) in rows {
        let now: Option<(String, Value)> =
            if let Some(k) = SetupKind::ALL.into_iter().find(|k| kind_code(*k) == kind) {
                crate::setup::get_item(conn, k, &id)?.map(|i| (i.name, i.data))
            } else if kind == "card" {
                conn.query_row(
                    "SELECT name, data FROM cards WHERE id = ?1 AND deleted_at IS NULL",
                    [&id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?
                .map(|(n, d)| (n, serde_json::from_str(&d).unwrap_or_default()))
            } else {
                // Rules, assets and effects are counted once they have update support.
                continue;
            };
        let Some((name, data)) = now else { continue };
        items += 1;
        if base_of(&name, &data).1 != base_hash {
            edited += 1;
        }
    }
    Ok((items, edited))
}

/// Record an item as it is now as installed by `addon` (base for later updates).
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_current(
    tx: &Transaction<'_>,
    addon: &str,
    key: &str,
    kind: &str,
    item_id: &str,
    version: &str,
    name: &str,
    data: &Value,
) -> CoreResult<()> {
    let (base, hash) = base_of(name, data);
    tx.execute(
        "INSERT OR REPLACE INTO addon_items(addon_id, item_key, kind, item_id, base_version, base_hash, base_data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![addon, key, kind, item_id, version, hash, base],
    )?;
    Ok(())
}

pub(crate) fn insert_addon_row(tx: &Transaction<'_>, pkg: &Package) -> CoreResult<()> {
    let m = &pkg.manifest;
    let now = now_iso();
    tx.execute(
        "INSERT INTO addons(id, version, name, type, manifest, package_hash, installed_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            m.id,
            m.version,
            m.name,
            match m.kind {
                AddonType::Game => "game",
                AddonType::Pack => "pack",
            },
            serde_json::to_string(m).unwrap_or_default(),
            package_hash(pkg),
            now
        ],
    )?;
    Ok(())
}

/// Forget items of `addon` that no longer exist in the project.
pub(crate) fn forget_missing(tx: &Transaction<'_>, addon: &str) -> CoreResult<()> {
    let rows: Vec<(String, String, String)> = {
        let mut stmt =
            tx.prepare("SELECT item_key, kind, item_id FROM addon_items WHERE addon_id = ?1")?;
        let r = stmt.query_map([addon], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        r.collect::<Result<_, _>>()?
    };
    for (key, kind, id) in rows {
        let table = match SetupKind::ALL.into_iter().find(|k| kind_code(*k) == kind) {
            Some(k) => k.table(),
            None => match kind.as_str() {
                "card" => "cards",
                "asset" => "assets",
                "rules" => "game_rules",
                _ => continue,
            },
        };
        let n: i64 = if table == "game_rules" {
            tx.query_row("SELECT count(*) FROM game_rules", [], |r| r.get(0))?
        } else {
            tx.query_row(
                &format!("SELECT count(*) FROM {table} WHERE id = ?1"),
                [&id],
                |r| r.get(0),
            )?
        };
        if n == 0 {
            tx.execute(
                "DELETE FROM addon_items WHERE addon_id = ?1 AND item_key = ?2",
                params![addon, key],
            )?;
        }
    }
    Ok(())
}

/// Install the built-in demo addon: no checks against the user (it is ours),
/// no backup, and a reinstall replaces the earlier record of it.
pub(crate) fn install_demo(
    project: &Project,
    pkg: &Package,
    opts: &InstallOptions,
) -> CoreResult<InstallReport> {
    if project.is_read_only() {
        return Err(refuse("project is open read-only"));
    }
    let (setup, cards) = content::parse(pkg).map_err(|e| refuse(e.join("; ")))?;
    let root = project.root().to_path_buf();
    project.db().with_transaction(|tx| {
        tx.execute("DELETE FROM addons WHERE id = ?1", [&pkg.manifest.id])?;
        let mut ctx = Ctx {
            root: &root,
            pkg,
            opts,
            demo: true,
            preview: false,
            shared_ids: false,
            created: vec![],
        };
        install_tx(tx, &mut ctx, &setup, &cards)
    })
}

/// Project ids of an installed addon's items and cards, by (kind, item key).
pub(crate) fn item_ids(
    project: &Project,
    addon_id: &str,
) -> CoreResult<HashMap<(String, String), String>> {
    let conn = project.db().conn();
    let mut st =
        conn.prepare("SELECT kind, item_key, item_id FROM addon_items WHERE addon_id = ?1")?;
    let rows = st.query_map([addon_id], |r| {
        Ok((
            (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut out = HashMap::new();
    for r in rows {
        let (k, v) = r?;
        out.insert(k, v);
    }
    Ok(out)
}
