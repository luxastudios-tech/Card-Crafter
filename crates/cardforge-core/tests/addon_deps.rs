//! Dependencies between addons and the addon library (addons milestone 5).

mod support;

use cardforge_core::addons::install::{self, InstallOptions};
use cardforge_core::addons::library::Library;
use cardforge_core::addons::package;
use cardforge_core::addons::update::{self, UpdateOptions};
use cardforge_core::addons::{AddonStatus, Limits};
use cardforge_core::project::Project;
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::{self, model::SetupKind};
use serde_json::{json, Value};
use std::path::Path;
use support::Builder;
use tempfile::TempDir;

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn count(p: &Project, sql: &str) -> i64 {
    p.db().conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

fn element(p: &Project, name: &str) -> Option<Value> {
    setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .map(|i| i.data)
}

/// A content pack with one element. `needs`: (addon id, range, optional).
fn pack(
    id: &str,
    name: &str,
    version: &str,
    element: Value,
    needs: &[(&str, &str, bool)],
) -> Builder {
    let mut b = Builder::game();
    b.manifest["id"] = json!(id);
    b.manifest["name"] = json!(name);
    b.manifest["version"] = json!(version);
    b.manifest["type"] = json!("pack");
    b.manifest["dependencies"] = Value::Array(
        needs
            .iter()
            .map(|(i, v, o)| json!({ "id": i, "version": v, "optional": o }))
            .collect(),
    );
    b.remove("content/cards.json");
    b.remove("assets/icons/fire.png");
    b.remove("effects/echo/effect.json");
    b.remove("effects/echo/main.lua");
    b.set_json(
        "content/setup.json",
        &json!({ "format": "cardforge.addon.setup", "formatVersion": 1, "items": [element] }),
    );
    b
}

fn el(key: &str, name: &str, relations: Value) -> Value {
    json!({ "key": key, "kind": "element", "name": name,
            "data": { "color": "#4455ff", "relations": relations } })
}

fn game(version: &str) -> Builder {
    let mut b = Builder::game();
    b.manifest["version"] = json!(version);
    b
}

/// Five Realms (game) <- Storm pack <- Thunder pack.
fn storm() -> Builder {
    pack(
        "tester.storm",
        "Storm pack",
        "1.0.0",
        el(
            "element.storm",
            "Storm",
            json!({ "tester.five-realms:element.fire": "weak" }),
        ),
        &[("tester.five-realms", "^1.0", false)],
    )
}

fn thunder(needs: &[(&str, &str, bool)]) -> Builder {
    pack(
        "tester.thunder",
        "Thunder pack",
        "1.0.0",
        el(
            "element.thunder",
            "Thunder",
            json!({ "tester.storm:element.storm": "ally" }),
        ),
        needs,
    )
}

fn shelf(d: &TempDir, books: &[&Builder]) -> (std::path::PathBuf, Library) {
    let dir = d.path().join("Addons");
    std::fs::create_dir_all(&dir).unwrap();
    for b in books {
        b.write(&dir);
    }
    let lib = Library::scan(&dir, &sandbox());
    (dir, lib)
}

fn read(path: &Path) -> package::Package {
    package::read(path, Limits::default()).unwrap()
}

#[test]
fn the_library_lists_files_with_three_statuses() {
    let d = tempfile::tempdir().unwrap();
    let mut future = storm();
    future.manifest["id"] = json!("tester.future");
    future.manifest["compatibility"]["minAppVersion"] = json!("99.0.0");
    let (dir, _) = shelf(&d, &[&game("1.0.0"), &future]);
    std::fs::write(dir.join("broken.cfaddon"), b"not a zip").unwrap();
    std::fs::write(dir.join("notes.txt"), b"ignored").unwrap();
    let lib = Library::scan(&dir, &sandbox());
    assert_eq!(lib.entries.len(), 3, "{:#?}", lib.entries);
    let status = |f: &dyn Fn(&cardforge_core::addons::library::LibraryEntry) -> bool| {
        lib.entries.iter().find(|e| f(e)).map(|e| e.status)
    };
    assert_eq!(
        status(&|e| e.file_name == "broken.cfaddon"),
        Some(AddonStatus::Invalid)
    );
    assert!(
        lib.entries
            .iter()
            .find(|e| e.file_name == "broken.cfaddon")
            .unwrap()
            .problems
            .len()
            == 1
    );
    assert_eq!(
        status(&|e| e.manifest.as_ref().is_some_and(|m| m.id == "tester.future")),
        Some(AddonStatus::Incompatible)
    );
    assert_eq!(
        status(&|e| e
            .manifest
            .as_ref()
            .is_some_and(|m| m.id == "tester.five-realms")),
        Some(AddonStatus::Valid)
    );
    // A missing folder is an empty library.
    assert!(Library::scan(&d.path().join("nowhere"), &sandbox())
        .entries
        .is_empty());
}

#[test]
fn a_chain_of_three_installs_in_order_from_the_library() {
    let d = tempfile::tempdir().unwrap();
    let (_, lib) = shelf(&d, &[&game("1.0.0"), &game("1.2.0"), &storm()]);
    let mut p = Project::create(d.path(), "Chain", "").unwrap();
    let top = read(&thunder(&[("tester.storm", "^1.0", false)]).write(d.path()));

    // Without the library, the missing dependency blocks.
    let plain = install::plan(&p, &top, &sandbox()).unwrap();
    assert!(
        plain
            .blockers
            .iter()
            .any(|b| b.contains("tester.storm ^1.0")),
        "{:?}",
        plain.blockers
    );

    let plan = install::plan_using(&p, &top, &sandbox(), &lib).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let order: Vec<(&str, &str)> = plan
        .chain
        .iter()
        .map(|s| (s.id.as_str(), s.version.as_str()))
        .collect();
    assert_eq!(
        order,
        [("tester.five-realms", "1.2.0"), ("tester.storm", "1.0.0")],
        "highest fitting version, dependencies first"
    );
    assert_eq!(
        count(&p, "SELECT count(*) FROM addons"),
        0,
        "planning changes nothing"
    );

    let pre =
        install::preview_using(&p, &top, &sandbox(), &InstallOptions::default(), &lib).unwrap();
    assert_eq!(pre.dependencies_installed.len(), 2);
    assert_eq!(
        count(&p, "SELECT count(*) FROM addons"),
        0,
        "the preview changes nothing"
    );

    let r =
        install::install_using(&mut p, &top, &sandbox(), &InstallOptions::default(), &lib).unwrap();
    assert_eq!(
        r.dependencies_installed
            .iter()
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        ["Five Realms (test)", "Storm pack"]
    );
    assert!(r.backup.is_some());
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 3);
    let installed: Vec<String> = p
        .manifest()
        .addons
        .iter()
        .map(|a| format!("{} {}", a.id, a.version))
        .collect();
    assert!(
        installed.contains(&"tester.five-realms 1.2.0".to_string()),
        "{installed:?}"
    );
    // The links across addons resolve.
    let storm_id = setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Storm")
        .unwrap()
        .id;
    assert_eq!(
        element(&p, "Thunder").unwrap()["relations"][&storm_id],
        "ally"
    );
    let snap = setup::snapshot(p.db()).unwrap();
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);
}

#[test]
fn a_version_clash_names_both_addons() {
    let d = tempfile::tempdir().unwrap();
    // In one chain: Thunder needs Storm (which needs Five Realms ^1) and Five Realms ^2.
    let (_, lib) = shelf(&d, &[&game("1.0.0"), &game("2.0.0"), &storm()]);
    let mut p = Project::create(d.path(), "Clash", "").unwrap();
    let top = read(
        &thunder(&[
            ("tester.storm", "^1.0", false),
            ("tester.five-realms", "^2.0", false),
        ])
        .write(d.path()),
    );
    let plan = install::plan_using(&p, &top, &sandbox(), &lib).unwrap();
    assert!(
        plan.blockers.iter().any(|b| b.contains("version clash")
            && b.contains("Thunder pack")
            && b.contains("Storm pack")),
        "{:?}",
        plan.blockers
    );
    assert!(
        install::install_using(&mut p, &top, &sandbox(), &InstallOptions::default(), &lib).is_err()
    );
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 0);
}

#[test]
fn a_clash_with_what_is_installed_names_both_addons() {
    let d = tempfile::tempdir().unwrap();
    let (_, lib) = shelf(&d, &[&game("1.0.0"), &storm()]);
    let mut p = Project::create(d.path(), "Clash", "").unwrap();
    let st = read(&storm().write(d.path()));
    install::install_using(&mut p, &st, &sandbox(), &InstallOptions::default(), &lib).unwrap();
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 2);

    // Another pack needs Five Realms 2, but Storm pack needs 1.
    let needs2 = read(&thunder(&[("tester.five-realms", "^2.0", false)]).write(d.path()));
    let plan = install::plan_using(&p, &needs2, &sandbox(), &lib).unwrap();
    assert!(
        plan.blockers
            .iter()
            .any(|b| b.contains("Thunder pack") && b.contains("Storm pack needs ^1.0")),
        "{:?}",
        plan.blockers
    );

    // Updating Five Realms to 2.0 is refused while Storm pack needs 1.x.
    let up = read(&game("2.0.0").write(d.path()));
    let plan = update::plan(&p, &up, &sandbox()).unwrap();
    assert!(
        plan.blockers
            .iter()
            .any(|b| b.contains("Storm pack needs ^1.0")),
        "{:?}",
        plan.blockers
    );
    assert!(update::update(
        &mut p,
        &up,
        &sandbox(),
        &UpdateOptions {
            confirmed: true,
            ..Default::default()
        }
    )
    .is_err());
}

#[test]
fn a_cycle_is_refused_with_both_names() {
    let d = tempfile::tempdir().unwrap();
    let a = pack(
        "tester.alpha",
        "Alpha",
        "1.0.0",
        el("element.alpha", "Alpha", json!({})),
        &[("tester.beta", "^1.0", false)],
    );
    let b = pack(
        "tester.beta",
        "Beta",
        "1.0.0",
        el("element.beta", "Beta", json!({})),
        &[("tester.alpha", "^1.0", false)],
    );
    let (_, lib) = shelf(&d, &[&a, &b]);
    let p = Project::create(d.path(), "Cycle", "").unwrap();
    let plan = install::plan_using(&p, &read(&a.write(d.path())), &sandbox(), &lib).unwrap();
    assert!(
        plan.blockers
            .iter()
            .any(|x| x.contains("dependency cycle") && x.contains("Alpha") && x.contains("Beta")),
        "{:?}",
        plan.blockers
    );
}

#[test]
fn references_to_an_absent_optional_dependency_are_left_out() {
    let d = tempfile::tempdir().unwrap();
    let mut p = Project::create(d.path(), "Optional", "").unwrap();
    install::install(
        &mut p,
        &read(&game("1.0.0").write(d.path())),
        &sandbox(),
        &InstallOptions::default(),
    )
    .unwrap();
    let extra = pack(
        "tester.extra",
        "Extra",
        "1.0.0",
        el(
            "element.mist",
            "Mist",
            json!({ "tester.five-realms:element.water": "ally", "tester.ice:element.ice": "weak" }),
        ),
        &[
            ("tester.five-realms", "^1.0", false),
            ("tester.ice", "^1.0", true),
        ],
    );
    let r = install::install(
        &mut p,
        &read(&extra.write(d.path())),
        &sandbox(),
        &InstallOptions::default(),
    )
    .unwrap();
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("tester.ice") && w.contains("tester.ice:element.ice")),
        "{:?}",
        r.warnings
    );
    let mist = element(&p, "Mist").unwrap();
    assert_eq!(mist["relations"].as_object().unwrap().len(), 1, "{mist}");
}
