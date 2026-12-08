//! Updating and removing installed addons (addons milestone 4).

mod support;

use cardforge_core::addons::install::{self, InstallOptions};
use cardforge_core::addons::package::{self, Package};
use cardforge_core::addons::update::{self, Choice, RowStatus, UpdateOptions, UpdatePlan};
use cardforge_core::addons::Limits;
use cardforge_core::project::Project;
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::{self, model::SetupKind, templates};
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

/// Each package is written to its own folder, so two versions can coexist.
fn pkg(b: &Builder, d: &TempDir) -> Package {
    let dir = d.path().join(format!(
        "pkg-{}-{}",
        b.manifest["id"].as_str().unwrap(),
        b.manifest["version"].as_str().unwrap()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = b.write(&dir);
    package::read(&path, Limits::default()).unwrap()
}

fn count(p: &Project, sql: &str) -> i64 {
    p.db().conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

fn item(p: &Project, kind: SetupKind, name: &str) -> Option<setup::model::SetupItem> {
    setup::list_items(&p.db().conn(), kind)
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
}

fn edit(p: &Project, kind: SetupKind, name: &str, f: impl FnOnce(&mut Value)) {
    let it = item(p, kind, name).unwrap_or_else(|| panic!("{name}"));
    let mut data = it.data.clone();
    f(&mut data);
    setup::save_item(
        p,
        kind,
        setup::ItemInput {
            id: Some(it.id),
            name: it.name,
            data,
        },
    )
    .unwrap();
}

fn card(p: &Project, name: &str) -> cardforge_core::setup::model::Card {
    cards::list(p.db(), &Default::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("card {name}"))
}

fn edit_card(p: &Project, name: &str, text: &str) {
    let c = card(p, name);
    let mut values = c.values.clone();
    values.insert("text".into(), json!(text));
    cards::save(
        p,
        CardInput {
            id: Some(c.id),
            card_type_id: c.card_type_id,
            name: c.name,
            values,
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
}

fn element(name: &str, description: &str) -> Value {
    json!({
        "key": format!("element.{}", name.to_lowercase()),
        "kind": "element",
        "name": name,
        "data": { "description": description, "color": "#778899", "iconAssetId": null, "relations": {} }
    })
}

fn set_description(b: &mut Builder, key: &str, text: &str) {
    b.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["key"] == key {
                it["data"]["description"] = json!(text);
            }
        }
    });
}

fn drop_item(b: &mut Builder, key: &str) {
    b.edit_setup(|s| {
        s["items"]
            .as_array_mut()
            .unwrap()
            .retain(|it| it["key"] != key)
    });
}

fn set_card_text(b: &mut Builder, name: &str, text: &str) {
    let mut c = b.json("content/cards.json");
    for card in c["cards"].as_array_mut().unwrap() {
        if card["name"] == name {
            card["values"]["text"] = json!(text);
        }
    }
    b.set_json("content/cards.json", &c);
}

/// Version 1.0.0: the game addon plus three extra elements.
fn v1() -> Builder {
    let mut b = Builder::game();
    b.edit_setup(|s| {
        let items = s["items"].as_array_mut().unwrap();
        items.push(element("Gale", "Leaves in 1.1."));
        items.push(element("Frost", "Leaves in 1.1; you edit it."));
        items.push(element("Mist", "You delete it."));
    });
    b
}

fn v2_from(b: &Builder) -> Builder {
    let mut n = Builder {
        manifest: b.manifest.clone(),
        files: b.files.clone(),
        unlisted: vec![],
        symlinks: vec![],
        raw_manifest: None,
        fix_counts: true,
    };
    n.manifest["version"] = json!("1.1.0");
    n
}

fn installed_v1(d: &TempDir) -> (Project, Builder) {
    let mut p = project(d, "Updates");
    let b = v1();
    install::install(
        &mut p,
        &pkg(&b, d),
        &sandbox(),
        &InstallOptions {
            include_cards: true,
            ..Default::default()
        },
    )
    .unwrap();
    (p, b)
}

fn row<'a>(plan: &'a UpdatePlan, key: &str) -> &'a update::UpdateRow {
    plan.rows
        .iter()
        .find(|r| r.key == key)
        .unwrap_or_else(|| panic!("no row {key}: {:#?}", plan.rows))
}

fn version(p: &Project, id: &str) -> String {
    p.db()
        .conn()
        .query_row("SELECT version FROM addons WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
}

fn tracked(p: &Project, key: &str) -> bool {
    count(
        p,
        &format!("SELECT count(*) FROM addon_items WHERE item_key = '{key}'"),
    ) == 1
}

fn backups(root: &Path, prefix: &str) -> usize {
    std::fs::read_dir(root.join("backups"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn every_row_of_the_update_table() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, b) = installed_v1(&d);

    // The person's changes.
    edit(&p, SetupKind::Element, "Water", |d| {
        d["description"] = json!("My water.")
    });
    edit(&p, SetupKind::Element, "Earth", |d| {
        d["description"] = json!("My earth.")
    });
    edit(&p, SetupKind::Element, "Frost", |d| {
        d["color"] = json!("#00ffff")
    });
    let mist = item(&p, SetupKind::Element, "Mist").unwrap();
    setup::delete_item(&p, SetupKind::Element, &mist.id, true).unwrap();

    // The new version's changes.
    let mut n = v2_from(&b);
    set_description(&mut n, "element.air", "New air.");
    set_description(&mut n, "element.earth", "New earth.");
    set_description(&mut n, "element.mist", "New mist.");
    drop_item(&mut n, "element.gale");
    drop_item(&mut n, "element.frost");
    n.edit_setup(|s| {
        s["items"]
            .as_array_mut()
            .unwrap()
            .push(element("Lightning", "New in 1.1."))
    });
    let pk = pkg(&n, &d);

    let plan = update::plan(&p, &pk, &sandbox()).unwrap();
    assert!(
        plan.blockers.is_empty(),
        "{:?} {:?}",
        plan.blockers,
        plan.report.errors
    );
    assert_eq!(
        (plan.from_version.as_str(), plan.to_version.as_str()),
        ("1.0.0", "1.1.0")
    );
    assert!(!plan.downgrade);

    // Untouched by the person, changed in the new version: updated.
    let air = row(&plan, "element.air");
    assert_eq!(air.status, RowStatus::Updated);
    assert!(air.choices.is_empty());
    // Edited by the person, unchanged in the new version: theirs is kept.
    assert_eq!(row(&plan, "element.water").status, RowStatus::KeptMine);
    // Edited on both sides: a choice, keep mine by default, with both copies.
    let earth = row(&plan, "element.earth");
    assert_eq!(earth.status, RowStatus::Conflict);
    assert_eq!(earth.default, Some(Choice::KeepMine));
    assert_eq!(
        earth.choices,
        [Choice::KeepMine, Choice::TakeTheirs, Choice::KeepBoth]
    );
    assert_eq!(
        earth.mine.as_ref().unwrap().data["description"],
        "My earth."
    );
    assert_eq!(
        earth.theirs.as_ref().unwrap().data["description"],
        "New earth."
    );
    // Gone from the new version: removed if untouched, kept if edited.
    let gale = row(&plan, "element.gale");
    assert_eq!(
        (gale.status, gale.default),
        (RowStatus::Removed, Some(Choice::Remove))
    );
    let frost = row(&plan, "element.frost");
    assert_eq!(
        (frost.status, frost.default),
        (RowStatus::Removed, Some(Choice::Keep))
    );
    // New in the new version: added.
    assert_eq!(row(&plan, "element.lightning").status, RowStatus::Added);
    // Deleted by the person: stays deleted unless added back.
    let mist = row(&plan, "element.mist");
    assert_eq!(
        (mist.status, mist.default),
        (RowStatus::Missing, Some(Choice::Skip))
    );
    // Nothing else is listed: untouched items that did not change are not rows.
    assert_eq!(plan.rows.len(), 7, "{:#?}", plan.rows);
    assert!(plan.unchanged > 40, "{}", plan.unchanged);

    // The preview changes nothing.
    let before = count(&p, "SELECT count(*) FROM elements");
    let pre = update::preview(&p, &pk, &sandbox(), &UpdateOptions::default()).unwrap();
    assert!(pre.preview);
    assert_eq!(count(&p, "SELECT count(*) FROM elements"), before);
    assert_eq!(version(&p, "tester.five-realms"), "1.0.0");

    let r = update::update(&mut p, &pk, &sandbox(), &UpdateOptions::default()).unwrap();
    assert_eq!(r.updated, pre.updated);
    assert_eq!(r.removed, pre.removed);
    assert_eq!(version(&p, "tester.five-realms"), "1.1.0");
    assert_eq!(p.manifest().addons[0].version, "1.1.0");
    assert!(r.backup.as_ref().unwrap().is_dir());
    assert_eq!(backups(p.root(), "pre-addon-update"), 1);

    assert_eq!(
        item(&p, SetupKind::Element, "Air").unwrap().data["description"],
        "New air."
    );
    assert_eq!(
        item(&p, SetupKind::Element, "Water").unwrap().data["description"],
        "My water."
    );
    assert_eq!(
        item(&p, SetupKind::Element, "Earth").unwrap().data["description"],
        "My earth."
    );
    assert!(item(&p, SetupKind::Element, "Gale").is_none(), "{r:?}");
    assert!(item(&p, SetupKind::Element, "Frost").is_some());
    assert!(
        !tracked(&p, "element.frost"),
        "a kept item no longer belongs to the addon"
    );
    assert!(item(&p, SetupKind::Element, "Mist").is_none());
    assert!(!tracked(&p, "element.mist"));
    assert!(item(&p, SetupKind::Element, "Lightning").is_some());
    assert!(tracked(&p, "element.lightning"));
    assert!(r.kept.iter().any(|k| k.contains("Earth")), "{r:?}");
    assert!(r.detached.iter().any(|k| k.contains("Frost")), "{r:?}");
    assert!(r.skipped.iter().any(|k| k.contains("Mist")), "{r:?}");
    let snap = setup::snapshot(p.db()).unwrap();
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);

    // Earth kept the person's version, but against the new base: still edited,
    // so a later version that changes it again asks again.
    let mut n3 = v2_from(&n);
    n3.manifest["version"] = json!("1.2.0");
    set_description(&mut n3, "element.earth", "Newer earth.");
    drop_item(&mut n3, "element.mist");
    let plan = update::plan(&p, &pkg(&n3, &d), &sandbox()).unwrap();
    assert_eq!(row(&plan, "element.earth").status, RowStatus::Conflict);
    assert!(
        plan.rows.iter().all(|r| r.key != "element.air"),
        "{:#?}",
        plan.rows
    );
}

#[test]
fn conflict_choices_take_theirs_and_keep_both() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, b) = installed_v1(&d);
    edit(&p, SetupKind::Element, "Earth", |d| {
        d["description"] = json!("My earth.")
    });
    edit(&p, SetupKind::Element, "Air", |d| {
        d["description"] = json!("My air.")
    });
    let mut n = v2_from(&b);
    set_description(&mut n, "element.earth", "New earth.");
    set_description(&mut n, "element.air", "New air.");
    let pk = pkg(&n, &d);

    let mut opts = UpdateOptions::default();
    opts.choices
        .insert("element.earth".into(), Choice::TakeTheirs);
    opts.choices.insert("element.air".into(), Choice::KeepBoth);

    // Replacing the person's edits needs confirmation.
    let e = update::update(&mut p, &pk, &sandbox(), &opts).unwrap_err();
    assert!(matches!(e, CoreError::Cancelled(_)), "{e:?}");
    // A choice a row does not offer is refused.
    let mut bad = opts.clone();
    bad.confirmed = true;
    bad.choices.insert("element.earth".into(), Choice::AddBack);
    assert!(update::update(&mut p, &pk, &sandbox(), &bad).is_err());

    opts.confirmed = true;
    let r = update::update(&mut p, &pk, &sandbox(), &opts).unwrap();
    assert_eq!(
        item(&p, SetupKind::Element, "Earth").unwrap().data["description"],
        "New earth."
    );
    // Keep both: the person's Air stays and the new version comes in beside it.
    assert_eq!(
        item(&p, SetupKind::Element, "Air").unwrap().data["description"],
        "My air."
    );
    let copy = setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name != "Air" && i.name.starts_with("Air"))
        .unwrap_or_else(|| panic!("{r:?}"));
    assert_eq!(copy.data["description"], "New air.");
    let owner: String = p
        .db()
        .conn()
        .query_row(
            "SELECT item_id FROM addon_items WHERE item_key = 'element.air'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(owner, copy.id, "the addon's key moves to the new copy");
}

#[test]
fn templates_never_change_how_cards_look_until_applied() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, b) = installed_v1(&d);
    let unit_frame = item(&p, SetupKind::Template, "Unit frame").unwrap();
    let scout = card(&p, "Ember Scout");
    let pinned = scout.template_version;
    assert!(pinned.is_some(), "{scout:?}");

    let mut n = v2_from(&b);
    n.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["name"] == "Unit frame" {
                it["data"]["cornerRadius"] = json!(4);
                it["data"]["description"] = json!("Sharper corners.");
            }
        }
    });
    let r = update::update(&mut p, &pkg(&n, &d), &sandbox(), &UpdateOptions::default()).unwrap();
    assert!(r.updated.iter().any(|u| u.contains("Unit frame")), "{r:?}");
    assert_eq!(r.templates_published.len(), 1, "{r:?}");

    let latest = templates::latest_version(&p.db().conn(), &unit_frame.id)
        .unwrap()
        .unwrap();
    assert!(Some(latest) > pinned);
    assert_eq!(
        card(&p, "Ember Scout").template_version,
        pinned,
        "the card's look did not change"
    );

    // Review update moves it.
    templates::apply_version(&p, &unit_frame.id, latest, None).unwrap();
    assert_eq!(card(&p, "Ember Scout").template_version, Some(latest));
}

#[test]
fn sample_cards_and_effects_update() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, b) = installed_v1(&d);
    edit_card(&p, "Spark Archer", "My archer.");
    let mut n = v2_from(&b);
    set_card_text(&mut n, "Ember Scout", "Faster than ever.");
    set_card_text(&mut n, "Spark Archer", "Their archer.");
    set_card_text(&mut n, "Tide Warden", "Only text changed upstream.");
    n.set(
        "effects/echo/main.lua",
        b"return { execute = function(params, ctx) cardforge.log(\"echo v2\") end }".to_vec(),
    );
    let pk = pkg(&n, &d);
    let plan = update::plan(&p, &pk, &sandbox()).unwrap();
    assert_eq!(row(&plan, "card.ember-scout").status, RowStatus::Updated);
    assert_eq!(row(&plan, "card.spark-archer").status, RowStatus::Conflict);
    assert_eq!(row(&plan, "effect.echo").status, RowStatus::Updated);

    let r = update::update(&mut p, &pk, &sandbox(), &UpdateOptions::default()).unwrap();
    assert_eq!(r.cards_updated, 2, "{r:?}");
    assert_eq!(card(&p, "Ember Scout").values["text"], "Faster than ever.");
    assert_eq!(card(&p, "Spark Archer").values["text"], "My archer.");
    assert_eq!(r.effects_updated, ["tester.echo"]);
    let lua = std::fs::read_to_string(p.root().join("effects/echo/main.lua")).unwrap();
    assert!(lua.contains("echo v2"));
    assert!(p.root().join("backups/trash").read_dir().unwrap().count() >= 1);
    assert!(!p.root().join("effects/.update-echo").exists());
}

#[test]
fn same_id_installs_point_to_update_and_versions_are_checked() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, b) = installed_v1(&d);
    let plan = install::plan(&p, &pkg(&b, &d), &sandbox()).unwrap();
    assert!(
        plan.blockers.iter().any(|x| x.contains("Update")),
        "{:?}",
        plan.blockers
    );

    let same = update::plan(&p, &pkg(&b, &d), &sandbox()).unwrap();
    assert!(
        same.blockers
            .iter()
            .any(|x| x.contains("already installed")),
        "{:?}",
        same.blockers
    );

    let mut old = v2_from(&b);
    old.manifest["version"] = json!("0.9.0");
    let old = pkg(&old, &d);
    let plan = update::plan(&p, &old, &sandbox()).unwrap();
    assert!(plan.downgrade && plan.blockers.is_empty(), "{plan:?}");
    let e = update::update(&mut p, &old, &sandbox(), &UpdateOptions::default()).unwrap_err();
    assert!(matches!(e, CoreError::Cancelled(_)), "{e:?}");
    update::update(
        &mut p,
        &old,
        &sandbox(),
        &UpdateOptions {
            confirmed: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(version(&p, "tester.five-realms"), "0.9.0");

    // Not installed at all.
    let mut other = v2_from(&b);
    other.manifest["id"] = json!("tester.other");
    assert!(update::plan(&p, &pkg(&other, &d), &sandbox()).is_err());
}

#[test]
fn removal_keeps_edited_and_used_items_and_says_why() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, _) = installed_v1(&d);
    edit(&p, SetupKind::Element, "Water", |d| {
        d["description"] = json!("My water.")
    });
    edit_card(&p, "Spark Archer", "My archer.");
    // A card of the person's own, using the addon's Unit type and Shadow.
    let unit = item(&p, SetupKind::CardType, "Unit").unwrap();
    let mut values = card(&p, "Ember Scout").values.clone();
    let shadow = item(&p, SetupKind::Element, "Shadow").unwrap();
    values.insert("element".into(), json!([shadow.id]));
    values.insert("text".into(), json!("Mine."));
    cards::save(
        &p,
        CardInput {
            id: None,
            card_type_id: unit.id,
            name: "My own card".into(),
            values,
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();

    let pre = update::removal_preview(&p, "tester.five-realms").unwrap();
    assert!(pre.preview);
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 1);
    assert!(item(&p, SetupKind::Element, "Gale").is_some());

    assert!(matches!(
        update::remove(&mut p, "tester.five-realms", false),
        Err(CoreError::Cancelled(_))
    ));
    let r = update::remove(&mut p, "tester.five-realms", true).unwrap();
    assert_eq!(r.removed, pre.removed);
    assert_eq!(r.kept, pre.kept);
    assert_eq!(backups(p.root(), "pre-addon-remove"), 1);
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 0);
    assert_eq!(count(&p, "SELECT count(*) FROM addon_items"), 0);
    assert!(p.manifest().addons.is_empty());

    // Untouched, unused items are gone; untouched sample cards too.
    assert!(item(&p, SetupKind::Element, "Gale").is_none(), "{r:#?}");
    assert!(cards::list(p.db(), &Default::default())
        .unwrap()
        .iter()
        .all(|c| c.name != "Ember Scout"));
    // Edited or in use: kept, each with a reason.
    assert!(item(&p, SetupKind::Element, "Water").is_some());
    assert!(
        r.kept
            .iter()
            .any(|k| k.contains("Water") && k.contains("you changed it")),
        "{r:#?}"
    );
    assert!(item(&p, SetupKind::Element, "Shadow").is_some());
    assert!(
        r.kept
            .iter()
            .any(|k| k.contains("Shadow") && k.contains("used")),
        "{r:#?}"
    );
    assert!(item(&p, SetupKind::CardType, "Unit").is_some());
    assert!(card(&p, "Spark Archer").values["text"] == "My archer.");
    assert!(r.kept.iter().any(|k| k.contains("Spark Archer")), "{r:#?}");
    assert!(
        !r.kept.iter().any(|k| k.contains("rules: you changed")),
        "tidying references out of the rules is not an edit: {r:#?}"
    );
    assert!(card(&p, "My own card").values["text"] == "Mine.");
    // The Echo keyword was untouched and unused, so its effect goes too.
    assert!(item(&p, SetupKind::Keyword, "Echo").is_none());
    assert_eq!(r.effects_removed, ["tester.echo"]);
    assert!(!p.root().join("effects/echo").exists());
    let snap = setup::snapshot(p.db()).unwrap();
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);
}

#[test]
fn removal_is_refused_while_another_addon_needs_it() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, _) = installed_v1(&d);
    let mut storm = Builder::game();
    storm.manifest["id"] = json!("tester.storm");
    storm.manifest["name"] = json!("Storm pack");
    storm.manifest["type"] = json!("pack");
    storm.manifest["dependencies"] = json!([{ "id": "tester.five-realms", "version": "^1.0" }]);
    storm.remove("content/cards.json");
    storm.remove("assets/icons/fire.png");
    storm.remove("effects/echo/effect.json");
    storm.remove("effects/echo/main.lua");
    storm.set_json(
        "content/setup.json",
        &json!({ "format": "cardforge.addon.setup", "formatVersion": 1, "items": [
            { "key": "element.storm", "kind": "element", "name": "Storm",
              "data": { "color": "#4455ff", "relations": { "tester.five-realms:element.fire": "weak" } } }
        ]}),
    );
    install::install(&mut p, &pkg(&storm, &d), &sandbox(), &Default::default()).unwrap();

    let e = update::remove(&mut p, "tester.five-realms", true).unwrap_err();
    assert!(e.to_string().contains("Storm pack"), "{e}");
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 2);
    assert!(update::removal_preview(&p, "tester.five-realms").is_err());

    // The pack itself can go, and then the game.
    let r = update::remove(&mut p, "tester.storm", true).unwrap();
    assert!(r.removed.iter().any(|x| x.contains("Storm")), "{r:?}");
    update::remove(&mut p, "tester.five-realms", true).unwrap();
    assert_eq!(count(&p, "SELECT count(*) FROM addons"), 0);
}

#[test]
fn removing_an_untouched_addon_removes_everything() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, _) = installed_v1(&d);
    let r = update::remove(&mut p, "tester.five-realms", true).unwrap();
    assert!(r.kept.is_empty(), "{r:#?}");
    assert!(r.rules_removed);
    assert_eq!(r.assets_removed, 1);
    for t in [
        "elements",
        "card_types",
        "keywords",
        "templates",
        "rarities",
        "resources",
        "requirements",
        "game_rules",
        "assets",
    ] {
        assert_eq!(
            count(&p, &format!("SELECT count(*) FROM {t}")),
            0,
            "{t}: {r:#?}"
        );
    }
    assert_eq!(
        count(&p, "SELECT count(*) FROM cards WHERE deleted_at IS NULL"),
        0
    );
    assert!(!p.root().join("assets/icons/fire.png").exists());
    assert!(!p.root().join("effects/echo").exists());
}

#[test]
fn removal_keeps_a_card_that_a_kept_card_names() {
    let d = tempfile::tempdir().unwrap();
    let (mut p, _) = installed_v1(&d);
    edit_card(&p, "Bone Caller", "Mine now.");
    let skeleton = card(&p, "Skeleton");
    assert_eq!(
        card(&p, "Bone Caller").values["abilities"][0]["steps"][0]["params"]["card"],
        json!(skeleton.id),
        "the install linked the token to the installed card"
    );
    let r = update::remove(&mut p, "tester.five-realms", true).unwrap();
    assert!(
        r.kept
            .iter()
            .any(|k| k.contains("Skeleton") && k.contains("Bone Caller")),
        "{r:#?}"
    );
    assert_eq!(card(&p, "Skeleton").id, skeleton.id);
    assert!(cards::list(p.db(), &Default::default())
        .unwrap()
        .iter()
        .all(|c| c.name != "Ember Scout"));
}

#[test]
fn an_update_links_new_cards_that_abilities_name() {
    let d = tempfile::tempdir().unwrap();
    let mut p = project(&d, "Tokens");
    let b = v1();
    // Installed without sample cards.
    install::install(&mut p, &pkg(&b, &d), &sandbox(), &InstallOptions::default()).unwrap();
    let mut n = v2_from(&b);
    let mut c = n.json("content/cards.json");
    c["cards"].as_array_mut().unwrap().push(json!({
        "key": "card.spark-token", "cardType": "cardtype.unit", "name": "Spark token",
        "values": { "attack": 1, "health": 1, "cost": { "resource.energy": 0 }, "element": ["element.fire"] }
    }));
    n.set_json("content/cards.json", &c);
    n.edit_setup(|s| {
        for it in s["items"].as_array_mut().unwrap() {
            if it["key"] == "keyword.echo" {
                it["data"]["behavior"][0]["steps"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({
                        "do": "effect", "effect": "cardforge.create-token", "target": "controller",
                        "params": { "card": "card.spark-token", "zone": "field", "count": 1 }
                    }));
            }
        }
    });
    let pk = pkg(&n, &d);
    let plan = update::plan(&p, &pk, &sandbox()).unwrap();
    assert!(
        plan.blockers.is_empty(),
        "{:?} {:?}",
        plan.blockers,
        plan.report.errors
    );
    assert_eq!(row(&plan, "card.spark-token").status, RowStatus::Added);
    assert!(
        plan.rows
            .iter()
            .all(|r| r.kind != "card" || r.key == "card.spark-token"),
        "{:#?}",
        plan.rows
    );
    let r = update::update(&mut p, &pk, &sandbox(), &UpdateOptions::default()).unwrap();
    assert_eq!(r.cards_added, 1, "{r:?}");
    let token = card(&p, "Spark token");
    let echo = item(&p, SetupKind::Keyword, "Echo").unwrap();
    assert_eq!(
        echo.data["behavior"][0]["steps"][1]["params"]["card"],
        json!(token.id)
    );
}
