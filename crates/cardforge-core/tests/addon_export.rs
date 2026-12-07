//! Exporting a project as an addon (addons milestone 3).

mod support;

use cardforge_core::addons::export::{self, ExportRequest, ItemRef};
use cardforge_core::addons::install::{self, InstallOptions};
use cardforge_core::addons::manifest::AddonType;
use cardforge_core::addons::package::{self, Package};
use cardforge_core::addons::{AddonStatus, Limits};
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::project::Project;
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::{self, cards, model::SetupKind};
use serde_json::Value;
use std::collections::BTreeMap;
use support::Builder;
use tempfile::TempDir;

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn registry(p: &Project) -> Registry {
    extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    )
}

fn count(p: &Project, sql: &str) -> i64 {
    p.db().conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

/// An author's project: the test game (demo content, an icon on Fire and a
/// Lua effect used by the Echo keyword), as if they had built it themselves.
fn author_project(d: &TempDir) -> Project {
    let mut p = Project::create(d.path(), "Five Realms", "A game of five elements.").unwrap();
    let path = Builder::game().write(d.path());
    let pkg = package::read(&path, Limits::default()).unwrap();
    install::install(
        &mut p,
        &pkg,
        &sandbox(),
        &InstallOptions {
            include_cards: true,
            ..Default::default()
        },
    )
    .unwrap();
    p.db().conn().execute_batch("DELETE FROM addons").unwrap();
    p
}

fn request(p: &Project) -> ExportRequest {
    let mut r = export::defaults(p).unwrap().request;
    r.details.id = "tester.realms".into();
    r.details.author = "Tester".into();
    r
}

fn names(p: &Project) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for k in SetupKind::ALL {
        let mut n: Vec<String> = setup::list_items(&p.db().conn(), k)
            .unwrap()
            .into_iter()
            .map(|i| i.name)
            .collect();
        n.sort();
        out.insert(k.label().to_string(), n);
    }
    let mut c: Vec<String> = cards::list(p.db(), &Default::default())
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    c.sort();
    out.insert("cards".into(), c);
    out
}

/// A plain new element's data, copied from Water (no icon, no links).
fn plain_element(p: &Project) -> Value {
    let mut d = setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Water")
        .unwrap()
        .data;
    d["relations"] = serde_json::json!({});
    d["iconAssetId"] = Value::Null;
    d
}

fn read(path: &std::path::Path) -> Package {
    package::read(path, Limits::default()).unwrap()
}

fn setup_json(pkg: &Package) -> Value {
    serde_json::from_str(pkg.text("content/setup.json").unwrap()).unwrap()
}

fn key_of(setup: &Value, name: &str) -> String {
    setup["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == name)
        .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn export_then_install_reproduces_the_game() {
    let d = tempfile::tempdir().unwrap();
    let mut a = author_project(&d);
    let mut req = request(&a);
    req.cards = cards::list(a.db(), &Default::default())
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    let reg = registry(&a);
    let r = export::export(&mut a, &reg, &sandbox(), &req, None).unwrap();
    assert_eq!(r.report.status, AddonStatus::Valid, "{:?}", r.report.errors);
    assert!(r.path.starts_with(a.root().join("exports")));
    assert!(
        r.path.ends_with("five-realms-1.0.0.cfaddon"),
        "{}",
        r.path.display()
    );
    assert_eq!(r.plan.assets.len(), 1);
    assert_eq!(r.plan.assets[0].path, "assets/icons/fire.png");
    assert_eq!(r.plan.effects.len(), 1);
    assert!(r.plan.effects[0].bundled);

    let pkg = read(&r.path);
    assert_eq!(pkg.manifest.id, "tester.realms");
    assert_eq!(pkg.manifest.kind, AddonType::Game);
    assert_eq!(
        pkg.manifest.compatibility.scripting_api.as_deref(),
        Some("^1.1")
    );
    assert!(pkg.text("README.md").unwrap().contains("Five Realms"));

    let mut b = Project::create(d.path(), "Player", "").unwrap();
    let report = install::install(
        &mut b,
        &pkg,
        &sandbox(),
        &InstallOptions {
            include_cards: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        report.renamed.is_empty() && report.replaced.is_empty(),
        "{report:?}"
    );
    assert_eq!(names(&a), names(&b));
    assert_eq!(
        setup::get_rules(b.db()).unwrap().zones,
        setup::get_rules(a.db()).unwrap().zones
    );
    assert_eq!(count(&b, "SELECT count(*) FROM assets"), 1);
    assert!(b.root().join("effects/echo/effect.json").is_file());
    assert!(
        setup::check_project(b.db()).unwrap().is_empty(),
        "{:?}",
        setup::check_project(b.db()).unwrap()
    );
    let fire = setup::list_items(&b.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Fire")
        .unwrap();
    let icon = fire.data["iconAssetId"].as_str().unwrap();
    assert_eq!(
        count(
            &b,
            &format!("SELECT count(*) FROM assets WHERE id = '{icon}'")
        ),
        1
    );
}

#[test]
fn a_second_export_keeps_every_item_key() {
    let d = tempfile::tempdir().unwrap();
    let mut a = author_project(&d);
    let reg = registry(&a);
    let req = request(&a);
    let first = export::export(&mut a, &reg, &sandbox(), &req, None).unwrap();
    let keys1 = setup_json(&read(&first.path));
    assert_eq!(key_of(&keys1, "Fire"), "element.fire");

    // Rename Fire to Flame: still the same item.
    let fire = setup::list_items(&a.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Fire")
        .unwrap();
    setup::save_item(
        &a,
        SetupKind::Element,
        setup::ItemInput {
            id: Some(fire.id.clone()),
            name: "Flame".into(),
            data: fire.data.clone(),
        },
    )
    .unwrap();

    let defaults = export::defaults(&a).unwrap();
    assert!(defaults.exported_before);
    assert_eq!(defaults.previous_version.as_deref(), Some("1.0.0"));
    assert_eq!(defaults.request.details.version, "1.0.1");
    assert_eq!(defaults.request.details.id, "tester.realms");
    assert_eq!(defaults.request.details.author, "Tester");
    let plan = export::plan(&a, &reg, &defaults.request).unwrap();
    assert_eq!(plan.suggested_version, "1.0.1", "an edit is a patch");
    let second = export::export(&mut a, &reg, &sandbox(), &defaults.request, None).unwrap();
    let keys2 = setup_json(&read(&second.path));
    assert_eq!(key_of(&keys2, "Flame"), "element.fire");
    for it in keys1["items"].as_array().unwrap() {
        if it["name"] != "Fire" {
            assert_eq!(
                key_of(&keys2, it["name"].as_str().unwrap()),
                it["key"].as_str().unwrap()
            );
        }
    }

    // A new element suggests a minor version; leaving one out, a major one.
    let mut req = export::defaults(&a).unwrap().request;
    let lightning = setup::save_item(
        &a,
        SetupKind::Element,
        setup::ItemInput {
            id: None,
            name: "Lightning".into(),
            data: plain_element(&a),
        },
    )
    .unwrap();
    req.items.push(ItemRef {
        kind: SetupKind::Element,
        id: lightning.id.clone(),
    });
    assert_eq!(
        export::plan(&a, &reg, &req).unwrap().suggested_version,
        "1.1.0"
    );
    let rarity = req
        .items
        .iter()
        .position(|i| {
            i.kind == SetupKind::Rarity
                && setup::get_item(&a.db().conn(), SetupKind::Rarity, &i.id)
                    .unwrap()
                    .unwrap()
                    .name
                    == "Rare"
        })
        .unwrap();
    req.items.remove(rarity);
    let plan = export::plan(&a, &reg, &req).unwrap();
    assert!(
        !plan.items.iter().any(|i| i.name == "Rare"),
        "nothing else needs Rare"
    );
    assert_eq!(plan.suggested_version, "2.0.0");
    // The version must go up.
    req.details.version = "1.0.1".into();
    let plan = export::plan(&a, &reg, &req).unwrap();
    assert!(
        plan.errors
            .iter()
            .any(|e| e.contains("higher than the last export")),
        "{:?}",
        plan.errors
    );
}

#[test]
fn picking_an_item_adds_what_it_needs() {
    let d = tempfile::tempdir().unwrap();
    let a = author_project(&d);
    let unit = setup::list_items(&a.db().conn(), SetupKind::CardType)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Unit")
        .unwrap();
    let mut req = request(&a);
    req.items = vec![ItemRef {
        kind: SetupKind::CardType,
        id: unit.id.clone(),
    }];
    let plan = export::plan(&a, &registry(&a), &req).unwrap();
    assert!(plan.errors.is_empty(), "{:?}", plan.errors);
    let chosen: Vec<&str> = plan
        .items
        .iter()
        .filter(|i| i.chosen)
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(chosen, vec!["Unit"]);
    let added: Vec<_> = plan.items.iter().filter(|i| !i.chosen).collect();
    assert!(
        added.iter().any(|i| i.kind == SetupKind::Template),
        "{added:?}"
    );
    assert!(added.iter().all(|i| !i.needed_by.is_empty()));
    assert!(
        added.len() < 20,
        "only what Unit needs, not the whole game: {}",
        added.len()
    );
}

#[test]
fn effects_outside_the_addon_namespace_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let mut a = author_project(&d);
    let mut req = request(&a);
    req.details.id = "someone.realms".into();
    let reg = registry(&a);
    let plan = export::plan(&a, &reg, &req).unwrap();
    assert!(
        plan.errors
            .iter()
            .any(|e| e.contains("tester.echo") && e.contains("namespace")),
        "{:?}",
        plan.errors
    );
    let err = export::export(&mut a, &reg, &sandbox(), &req, None).unwrap_err();
    assert!(err.to_string().contains("was not exported"), "{err}");
    assert_eq!(count(&a, "SELECT count(*) FROM addon_exports"), 0);
    assert!(std::fs::read_dir(a.root().join("exports"))
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn items_from_another_addon_become_a_dependency() {
    let d = tempfile::tempdir().unwrap();
    let mut p = Project::create(d.path(), "Expansion", "").unwrap();
    let path = Builder::game().write(d.path());
    let pkg = package::read(&path, Limits::default()).unwrap();
    install::install(&mut p, &pkg, &sandbox(), &InstallOptions::default()).unwrap();
    let storm = setup::save_item(
        &p,
        SetupKind::Element,
        setup::ItemInput {
            id: None,
            name: "Storm".into(),
            data: plain_element(&p),
        },
    )
    .unwrap();
    let fire = setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Fire")
        .unwrap();
    let mut data = storm.data.clone();
    data["relations"] = serde_json::json!({ fire.id.clone(): "strong" });
    setup::save_item(
        &p,
        SetupKind::Element,
        setup::ItemInput {
            id: Some(storm.id.clone()),
            name: "Storm".into(),
            data,
        },
    )
    .unwrap();

    let mut req = export::defaults(&p).unwrap().request;
    req.details.id = "tester.storm".into();
    req.details.kind = AddonType::Pack;
    req.include_rules = false;
    req.items = vec![ItemRef {
        kind: SetupKind::Element,
        id: storm.id.clone(),
    }];
    let reg = registry(&p);
    let plan = export::plan(&p, &reg, &req).unwrap();
    assert!(plan.errors.is_empty(), "{:?}", plan.errors);
    assert_eq!(
        plan.items.len(),
        1,
        "a soft link to Fire does not pull it in: {:?}",
        plan.items
    );
    let r = export::export(&mut p, &reg, &sandbox(), &req, None).unwrap();
    let s = setup_json(&read(&r.path));
    assert!(
        s["items"][0]["data"]["relations"]
            .as_object()
            .unwrap()
            .is_empty(),
        "the link to an item not exported is dropped"
    );

    // An item that needs Fire makes the game addon a dependency.
    let unit = setup::list_items(&p.db().conn(), SetupKind::CardType)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Unit")
        .unwrap();
    let mut req2 = req.clone();
    req2.details.version = "1.1.0".into();
    req2.items = vec![ItemRef {
        kind: SetupKind::CardType,
        id: unit.id.clone(),
    }];
    let plan = export::plan(&p, &reg, &req2).unwrap();
    assert_eq!(plan.dependencies.len(), 1, "{:?}", plan.errors);
    assert_eq!(plan.dependencies[0].id, "tester.five-realms");
    assert_eq!(plan.dependencies[0].version, "^1.0.0");
    assert!(plan
        .items
        .iter()
        .all(|i| i.dependency.as_deref() == Some("tester.five-realms")));
    // Copying instead keeps the pack free of dependencies.
    req2.copy_dependencies = true;
    let plan = export::plan(&p, &reg, &req2).unwrap();
    assert!(plan.dependencies.is_empty());
}

#[test]
fn an_export_never_overwrites_a_file_and_keeps_its_id() {
    let d = tempfile::tempdir().unwrap();
    let mut a = author_project(&d);
    let reg = registry(&a);
    let req = request(&a);
    let target = export::default_path(&a, &req.details);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, b"mine").unwrap();
    let err = export::export(&mut a, &reg, &sandbox(), &req, None).unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert_eq!(std::fs::read(&target).unwrap(), b"mine");
    assert_eq!(
        count(&a, "SELECT count(*) FROM addon_exports"),
        0,
        "nothing is recorded"
    );

    let other = d.path().join("elsewhere/realms.cfaddon");
    export::export(&mut a, &reg, &sandbox(), &req, Some(&other)).unwrap();
    assert!(other.is_file());
    let mut renamed = export::defaults(&a).unwrap().request;
    renamed.details.id = "tester.other".into();
    let plan = export::plan(&a, &reg, &renamed).unwrap();
    assert!(
        plan.errors.iter().any(|e| e.contains("cannot change")),
        "{:?}",
        plan.errors
    );
}

#[test]
fn games_bring_rules_and_packs_do_not() {
    let d = tempfile::tempdir().unwrap();
    let a = author_project(&d);
    let reg = registry(&a);
    let mut req = request(&a);
    req.include_rules = false;
    assert!(export::plan(&a, &reg, &req)
        .unwrap()
        .errors
        .iter()
        .any(|e| e.contains("game rules")));
    req.details.kind = AddonType::Pack;
    let plan = export::plan(&a, &reg, &req).unwrap();
    assert!(plan.errors.is_empty(), "{:?}", plan.errors);
    assert!(
        plan.requires_zones.contains(&"field".to_string()),
        "{:?}",
        plan.requires_zones
    );
    req.include_rules = true;
    assert!(export::plan(&a, &reg, &req)
        .unwrap()
        .errors
        .iter()
        .any(|e| e.contains("cannot bring game rules")));
}

#[test]
fn an_asset_in_the_other_folder_is_packed_by_its_type() {
    let d = tempfile::tempdir().unwrap();
    let mut a = author_project(&d);
    let file = a.root().join("odd.png");
    std::fs::write(&file, support::PNG).unwrap();
    cardforge_core::assets::import(
        &a,
        &file,
        cardforge_core::assets::AssetKind::Other,
        cardforge_core::assets::ImportOptions {
            allow_duplicate: true,
            ..Default::default()
        },
    )
    .unwrap();
    let odd: String = a
        .db()
        .conn()
        .query_row("SELECT id FROM assets WHERE kind = 'other'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let water = setup::list_items(&a.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Water")
        .unwrap();
    let mut data = water.data.clone();
    data["iconAssetId"] = Value::String(odd.clone());
    setup::save_item(
        &a,
        SetupKind::Element,
        setup::ItemInput {
            id: Some(water.id),
            name: water.name,
            data,
        },
    )
    .unwrap();

    let req = request(&a);
    let reg = registry(&a);
    let r = export::export(&mut a, &reg, &sandbox(), &req, None).unwrap();
    assert_eq!(r.report.status, AddonStatus::Valid, "{:?}", r.report.errors);
    let packed = r.plan.assets.iter().find(|x| x.id == odd).unwrap();
    assert!(
        packed.path.starts_with("assets/artwork/"),
        "{}",
        packed.path
    );

    let mut b = Project::create(&d.path().join("b"), "Fresh", "").unwrap();
    install::install(&mut b, &read(&r.path), &sandbox(), &Default::default()).unwrap();
    let icon = setup::list_items(&b.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "Water")
        .unwrap()
        .data["iconAssetId"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        count(
            &b,
            &format!("SELECT count(*) FROM assets WHERE id = '{icon}'")
        ),
        1
    );
}
