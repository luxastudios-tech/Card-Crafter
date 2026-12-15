//! Installing addons into projects (addons milestone 2).

mod support;

use cardforge_core::addons::demo::DEMO_ADDON_ID;
use cardforge_core::addons::install::{self, InstallOptions, NameChoice, RulesChoice};
use cardforge_core::addons::package::{self, Package};
use cardforge_core::addons::Limits;
use cardforge_core::project::{OpenOptions, Project};
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::{self, demo, model::SetupKind};
use cardforge_core::CoreError;
use serde_json::{json, Value};
use std::path::Path;
use support::Builder;
use tempfile::TempDir;

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn project(d: &TempDir, name: &str) -> Project {
    Project::create(d.path(), name, "").unwrap()
}

fn pkg(b: &Builder, d: &TempDir) -> Package {
    let path = b.write(d.path());
    package::read(&path, Limits::default()).unwrap()
}

fn with_cards() -> InstallOptions {
    InstallOptions {
        include_cards: true,
        ..Default::default()
    }
}

fn count(p: &Project, sql: &str) -> i64 {
    p.db().conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

fn item_id(p: &Project, kind: SetupKind, name: &str) -> String {
    setup::list_items(&p.db().conn(), kind)
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("{name}"))
        .id
}

fn element_data(p: &Project, name: &str) -> Value {
    setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
        .data
}

fn backups(root: &Path) -> Vec<String> {
    std::fs::read_dir(root.join("backups"))
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn game_addon_installs_into_an_empty_project() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Fresh");
    let pk = pkg(&Builder::game(), &d);
    let plan = install::plan(&p, &pk, &sandbox()).unwrap();
    assert!(
        plan.blockers.is_empty() && plan.conflicts.is_empty() && !plan.rules_conflict,
        "{plan:?}"
    );

    let r = install::install(&mut p, &pk, &sandbox(), &with_cards()).unwrap();
    assert_eq!(r.added.len(), 38, "{r:?}");
    assert_eq!(r.rules, "Game rules installed.");
    assert_eq!((r.assets_added, r.assets_reused), (1, 0));
    assert_eq!(r.effects_added, ["tester.echo"]);
    assert!(r.cards_added >= 30 && r.cards_skipped.is_empty(), "{r:?}");

    // Files are copied into the project; nothing points outside it.
    assert!(p.root().join("assets/icons/fire.png").is_file());
    assert!(p.root().join("effects/echo/main.lua").is_file());
    let fire_icon = element_data(&p, "Fire")["iconAssetId"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        count(
            &p,
            &format!("SELECT count(*) FROM assets WHERE id = '{fire_icon}'")
        ),
        1
    );

    let snap = setup::snapshot(p.db()).unwrap();
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);
    assert!(
        snap.card_types.iter().all(|t| !t.is_demo),
        "addon items are not demo items"
    );

    // Provenance: the addon, its items, project.json and a backup.
    let list = install::installed(&p).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (
            list[0].id.as_str(),
            list[0].version.as_str(),
            list[0].edited
        ),
        ("tester.five-realms", "1.0.0", 0)
    );
    assert!(list[0].items >= 56, "{}", list[0].items);
    assert_eq!(p.manifest().addons.len(), 1);
    assert_eq!(p.manifest().addons[0].id, "tester.five-realms");
    assert!(r.backup.as_ref().unwrap().is_dir());
    assert!(backups(p.root())
        .iter()
        .any(|b| b.starts_with("pre-addon-")));

    // Editing an item is noticed (it changes how updates will treat it).
    let fire = setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Fire")
        .unwrap();
    setup::save_item(
        &p,
        SetupKind::Element,
        setup::ItemInput {
            id: Some(fire.id),
            name: "Flame".into(),
            data: fire.data,
        },
    )
    .unwrap();
    assert_eq!(install::installed(&p).unwrap()[0].edited, 1);

    // The record survives reopening, and project.json lists the addon.
    let root = p.root().to_path_buf();
    drop(p);
    let p = Project::open(
        &root,
        OpenOptions {
            backup_on_open: false,
            keep_backups: 1,
        },
    )
    .unwrap();
    assert_eq!(p.manifest().addons[0].version, "1.0.0");
    let raw: Value =
        serde_json::from_slice(&std::fs::read(root.join("project.json")).unwrap()).unwrap();
    assert_eq!(raw["addons"][0]["id"], "tester.five-realms");
}

#[test]
fn preview_matches_the_install_and_changes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Preview");
    let pk = pkg(&Builder::game(), &d);
    let pre = install::preview(&p, &pk, &sandbox(), &with_cards()).unwrap();
    assert!(pre.preview);
    assert_eq!(count(&p, "SELECT count(*) FROM elements"), 0);
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 0);
    assert!(
        !p.root().join("assets/icons/fire.png").exists(),
        "a preview copies no files"
    );
    assert!(!p.root().join("effects/echo").exists());
    assert!(backups(p.root()).is_empty(), "a preview writes no backup");

    let real = install::install(&mut p, &pk, &sandbox(), &with_cards()).unwrap();
    assert_eq!(pre.added, real.added);
    assert_eq!(pre.renamed, real.renamed);
    assert_eq!(
        (pre.assets_added, pre.cards_added),
        (real.assets_added, real.cards_added)
    );
    assert_eq!(pre.effects_added, real.effects_added);
    assert_eq!(pre.rules, real.rules);
}

#[test]
fn sample_cards_are_off_by_default() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "No cards");
    let r = install::install(
        &mut p,
        &pkg(&Builder::game(), &d),
        &sandbox(),
        &InstallOptions::default(),
    )
    .unwrap();
    assert_eq!(r.cards_added, 0);
    assert!(
        r.warnings.iter().any(|w| w.contains("sample cards")),
        "{:?}",
        r.warnings
    );
    assert_eq!(count(&p, "SELECT count(*) FROM cards"), 0);
}

/// A project with one element of the user's own named Fire.
fn project_with_own_fire(d: &TempDir) -> Project {
    let p = project(d, "Mine");
    setup::save_item(
        &p,
        SetupKind::Element,
        setup::ItemInput {
            id: None,
            name: "Fire".into(),
            data: json!({ "color": "#ff0000", "description": "Mine" }),
        },
    )
    .unwrap();
    p
}

#[test]
fn name_clash_renames_by_default() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project_with_own_fire(&d);
    let pk = pkg(&Builder::game(), &d);
    let plan = install::plan(&p, &pk, &sandbox()).unwrap();
    assert_eq!(plan.conflicts.len(), 1, "{:?}", plan.conflicts);
    let c = &plan.conflicts[0];
    assert_eq!(
        (c.item_key.as_str(), c.default),
        ("element.fire", NameChoice::Rename)
    );
    assert_eq!(
        c.choices,
        [
            NameChoice::Rename,
            NameChoice::UseExisting,
            NameChoice::Replace
        ]
    );

    let r = install::install(&mut p, &pk, &sandbox(), &InstallOptions::default()).unwrap();
    assert_eq!(r.renamed.len(), 1, "{r:?}");
    let renamed = item_id(&p, SetupKind::Element, "Fire (Five Realms (test))");
    assert_eq!(
        element_data(&p, "Fire")["description"],
        "Mine",
        "the user's Fire is untouched"
    );
    // References inside the addon follow the renamed copy.
    let water = element_data(&p, "Water");
    assert!(
        water["relations"]
            .as_object()
            .unwrap()
            .contains_key(&renamed),
        "{water}"
    );
}

#[test]
fn name_clash_can_use_the_existing_item() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project_with_own_fire(&d);
    let mine = item_id(&p, SetupKind::Element, "Fire");
    let opts = InstallOptions {
        names: [("element.fire".to_string(), NameChoice::UseExisting)].into(),
        ..Default::default()
    };
    let r = install::install(&mut p, &pkg(&Builder::game(), &d), &sandbox(), &opts).unwrap();
    assert_eq!(r.used_existing, ["element \"Fire\""]);
    assert_eq!(
        count(&p, "SELECT count(*) FROM elements WHERE name LIKE 'Fire%'"),
        1
    );
    assert!(element_data(&p, "Water")["relations"]
        .as_object()
        .unwrap()
        .contains_key(&mine));
    assert_eq!(
        count(
            &p,
            &format!("SELECT count(*) FROM addon_items WHERE item_id = '{mine}'")
        ),
        0,
        "the user's item is not claimed"
    );
}

#[test]
fn replacing_needs_confirmation() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project_with_own_fire(&d);
    let pk = pkg(&Builder::game(), &d);
    let mut opts = InstallOptions {
        names: [("element.fire".to_string(), NameChoice::Replace)].into(),
        ..Default::default()
    };
    let err = install::install(&mut p, &pk, &sandbox(), &opts).unwrap_err();
    assert!(matches!(err, CoreError::Cancelled(_)), "{err}");
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 0);
    opts.confirmed = true;
    let r = install::install(&mut p, &pk, &sandbox(), &opts).unwrap();
    assert_eq!(r.replaced, ["element \"Fire\""]);
    assert_eq!(element_data(&p, "Fire")["color"], "#e4572e");
}

#[test]
fn project_rules_are_kept_by_default() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Has rules");
    demo::add(&p).unwrap();
    let before = setup::get_rules(p.db()).unwrap();
    let pk = pkg(&Builder::game(), &d);
    let plan = install::plan(&p, &pk, &sandbox()).unwrap();
    assert!(plan.rules_conflict);
    // Every item clashes with an untouched demo item: the addon's version
    // replaces it by default, without confirmation.
    assert_eq!(plan.conflicts.len(), 37, "{}", plan.conflicts.len());
    assert!(plan
        .conflicts
        .iter()
        .all(|c| c.demo && c.default == NameChoice::Replace));
    assert!(plan.rules_demo);
    let r = install::install(&mut p, &pk, &sandbox(), &InstallOptions::default()).unwrap();
    assert_eq!(r.rules, "This project's game rules were kept.");
    assert_eq!(setup::get_rules(p.db()).unwrap(), before);
    assert_eq!(install::installed(&p).unwrap().len(), 2);
}

#[test]
fn a_failed_install_leaves_the_project_as_it_was() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Rollback");
    demo::add(&p).unwrap();
    let rules_before = setup::get_rules(p.db()).unwrap();
    let elements_before = count(&p, "SELECT count(*) FROM elements");
    // The addon calls the play area "arena", so replacing the rules would
    // remove the "field" zone that the demo items still use.
    let mut b = Builder::game();
    let text = String::from_utf8(
        b.files
            .iter()
            .find(|(p, _)| p == "content/setup.json")
            .unwrap()
            .1
            .clone(),
    )
    .unwrap();
    b.set(
        "content/setup.json",
        text.replace("\"field\"", "\"arena\"")
            .replace("\"arena\":", "\"field\":")
            .into_bytes(),
    );
    let cards = String::from_utf8(
        b.files
            .iter()
            .find(|(p, _)| p == "content/cards.json")
            .unwrap()
            .1
            .clone(),
    )
    .unwrap();
    b.set(
        "content/cards.json",
        cards
            .replace("\"field\"", "\"arena\"")
            .replace("\"arena\":", "\"field\":")
            .into_bytes(),
    );
    let pk = pkg(&b, &d);
    let opts = InstallOptions {
        rules: RulesChoice::Replace,
        confirmed: true,
        ..Default::default()
    };
    let err = install::install(&mut p, &pk, &sandbox(), &opts).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("nothing was installed") && msg.contains("field"),
        "{msg}"
    );

    assert_eq!(setup::get_rules(p.db()).unwrap(), rules_before);
    assert_eq!(count(&p, "SELECT count(*) FROM elements"), elements_before);
    assert_eq!(
        count(
            &p,
            "SELECT count(*) FROM addons WHERE id = 'tester.five-realms'"
        ),
        0
    );
    assert!(
        !p.root().join("assets/icons/fire.png").exists(),
        "copied files are removed again"
    );
    assert!(!p.root().join("effects/echo").exists());
    assert!(
        backups(p.root())
            .iter()
            .any(|b| b.starts_with("pre-addon-")),
        "the backup stays"
    );
}

#[test]
fn blockers_stop_the_install() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Blocked");
    let pk = pkg(&Builder::game(), &d);
    install::install(&mut p, &pk, &sandbox(), &InstallOptions::default()).unwrap();

    // Installing the same addon again.
    let plan = install::plan(&p, &pk, &sandbox()).unwrap();
    assert!(
        plan.blockers
            .iter()
            .any(|b| b.contains("already installed")),
        "{:?}",
        plan.blockers
    );
    assert!(install::install(&mut p, &pk, &sandbox(), &InstallOptions::default()).is_err());

    // A declared conflict with an installed addon.
    let mut other = Builder::game();
    other.manifest["id"] = json!("tester.rival");
    other.manifest["conflicts"] =
        json!([{ "id": "tester.five-realms", "reason": "Both define Fire" }]);
    let plan = install::plan(&p, &pkg(&other, &d), &sandbox()).unwrap();
    assert!(
        plan.blockers.iter().any(|b| b.contains("Both define Fire")),
        "{:?}",
        plan.blockers
    );

    // A missing dependency.
    let mut needy = Builder::game();
    needy.manifest["id"] = json!("tester.needy");
    needy.manifest["dependencies"] = json!([{ "id": "tester.base", "version": "^2.0" }]);
    let plan = install::plan(&p, &pkg(&needy, &d), &sandbox()).unwrap();
    assert!(
        plan.blockers.iter().any(|b| b.contains("tester.base ^2.0")),
        "{:?}",
        plan.blockers
    );

    // An installed dependency with the wrong version.
    needy.manifest["dependencies"] = json!([{ "id": "tester.five-realms", "version": "^2.0" }]);
    let plan = install::plan(&p, &pkg(&needy, &d), &sandbox()).unwrap();
    assert!(
        plan.blockers
            .iter()
            .any(|b| b.contains("has version 1.0.0")),
        "{:?}",
        plan.blockers
    );

    // An incompatible addon.
    let mut future = Builder::game();
    future.manifest["id"] = json!("tester.future");
    future.manifest["compatibility"]["minAppVersion"] = json!("99.0.0");
    let plan = install::plan(&p, &pkg(&future, &d), &sandbox()).unwrap();
    assert!(
        plan.blockers.iter().any(|b| b.contains("incompatible")),
        "{:?}",
        plan.blockers
    );
}

/// A pack with one element that is weak against the game addon's Fire.
fn storm_pack() -> Builder {
    let mut b = Builder::game();
    b.manifest["id"] = json!("tester.storm");
    b.manifest["name"] = json!("Storm pack");
    b.manifest["type"] = json!("pack");
    b.manifest["dependencies"] = json!([{ "id": "tester.five-realms", "version": "^1.0" }]);
    b.remove("content/cards.json");
    b.remove("assets/icons/fire.png");
    b.remove("effects/echo/effect.json");
    b.remove("effects/echo/main.lua");
    b.set_json(
        "content/setup.json",
        &json!({ "format": "cardforge.addon.setup", "formatVersion": 1, "items": [
            { "key": "element.storm", "kind": "element", "name": "Storm",
              "data": { "color": "#4455ff", "relations": { "tester.five-realms:element.fire": "weak" } } }
        ]}),
    );
    b
}

#[test]
fn a_pack_uses_its_dependency_items() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Packs");
    let storm = pkg(&storm_pack(), &d);
    let plan = install::plan(&p, &storm, &sandbox()).unwrap();
    assert!(
        plan.blockers
            .iter()
            .any(|b| b.contains("tester.five-realms")),
        "{:?}",
        plan.blockers
    );

    install::install(
        &mut p,
        &pkg(&Builder::game(), &d),
        &sandbox(),
        &InstallOptions::default(),
    )
    .unwrap();
    let r = install::install(&mut p, &storm, &sandbox(), &InstallOptions::default()).unwrap();
    assert_eq!(r.added, ["element \"Storm\""]);
    let fire = item_id(&p, SetupKind::Element, "Fire");
    assert_eq!(element_data(&p, "Storm")["relations"][&fire], "weak");
    assert!(setup::snapshot(p.db()).unwrap().problems.is_empty());
}

#[test]
fn a_pack_needs_the_zones_it_uses() {
    let d = tempfile::tempdir().unwrap();
    let p = project(&d, "No rules");
    let mut b = Builder::game();
    b.manifest["type"] = json!("pack");
    b.edit_setup(|s| {
        s.as_object_mut().unwrap().remove("rules");
    });
    let plan = install::plan(&p, &pkg(&b, &d), &sandbox()).unwrap();
    assert!(
        plan.blockers
            .iter()
            .any(|b| b.contains("needs a project with game rules")),
        "{:?}",
        plan.blockers
    );
}

// ------------------------------------------------------------- demo addon

#[test]
fn demo_content_is_the_official_demo_addon() {
    let d = tempfile::tempdir().unwrap();
    let p = project(&d, "Demo");
    let r = demo::add(&p).unwrap();
    assert_eq!(r.cards_added, 119);
    let list = install::installed(&p).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, DEMO_ADDON_ID);
    assert_eq!(list[0].items, 37 + 119);
    // The demo keeps its ids, so the demo decks find their cards.
    assert_eq!(
        count(
            &p,
            "SELECT count(*) FROM cards WHERE id = 'cf0de007-0000-4000-8000-000000000001'"
        ),
        1
    );
    assert_eq!(count(&p, "SELECT count(*) FROM elements WHERE id = 'cf0de003-0000-4000-8000-000000000001' AND is_demo = 1"), 1);

    // Every demo element comes with its default icon, installed as an asset file.
    assert_eq!(
        count(
            &p,
            "SELECT count(*) FROM assets WHERE kind = 'icons' AND mime = 'image/svg+xml'"
        ),
        7
    );
    let conn = p.db().conn();
    let mut stmt = conn
        .prepare("SELECT e.name, a.relative_path FROM elements e LEFT JOIN assets a ON a.id = json_extract(e.data, '$.iconAssetId')")
        .unwrap();
    let icons: Vec<(String, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    drop(stmt);
    drop(conn);
    assert_eq!(icons.len(), 7);
    for (name, path) in &icons {
        let path = path
            .as_deref()
            .unwrap_or_else(|| panic!("{name} has no icon"));
        assert!(p.root().join(path).is_file(), "{name}: {path} is missing");
    }

    // Adding it again adds nothing and keeps the record.
    let again = demo::add(&p).unwrap();
    assert!(
        again.added.is_empty() && again.cards_added == 0,
        "{again:?}"
    );
    assert_eq!(install::installed(&p).unwrap()[0].items, 37 + 119);

    // Removing it forgets the addon.
    demo::remove(&p, true).unwrap();
    assert!(install::installed(&p).unwrap().is_empty());
}

#[test]
fn demo_items_of_older_projects_are_linked_on_open() {
    let d = tempfile::tempdir().unwrap();
    let p = project(&d, "Older");
    demo::add(&p).unwrap();
    // As if the project was made before addons existed.
    p.db().conn().execute_batch("DELETE FROM addons").unwrap();
    assert_eq!(count(&p, "SELECT count(*) FROM addon_items"), 0);
    let root = p.root().to_path_buf();
    drop(p);
    let p = Project::open(
        &root,
        OpenOptions {
            backup_on_open: false,
            keep_backups: 1,
        },
    )
    .unwrap();
    let list = install::installed(&p).unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].items, 37 + 119);
    assert_eq!(p.manifest().addons[0].id, DEMO_ADDON_ID);
}

#[test]
fn a_card_the_setup_names_is_installed_even_without_sample_cards() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Tokens");
    let mut b = Builder::game();
    b.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["key"] == "keyword.echo" {
                it["data"]["behavior"][0]["steps"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({
                        "do": "effect", "effect": "cardforge.create-token", "target": "controller",
                        "params": { "card": "card.skeleton", "zone": "field", "count": 1 }
                    }));
            }
        }
    });
    let pk = pkg(&b, &d);
    let r = install::install(&mut p, &pk, &sandbox(), &InstallOptions::default()).unwrap();
    assert_eq!(r.cards_added, 1, "{r:?}");
    let skeleton = cardforge_core::setup::cards::list(p.db(), &Default::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == "Skeleton")
        .unwrap();
    let echo = setup::list_items(&p.db().conn(), SetupKind::Keyword)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Echo")
        .unwrap();
    assert_eq!(
        echo.data["behavior"][0]["steps"][1]["params"]["card"],
        json!(skeleton.id)
    );
}
