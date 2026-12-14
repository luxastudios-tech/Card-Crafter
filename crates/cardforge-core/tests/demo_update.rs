//! Updating a project's demo content to a newer CardForge's: optional, and
//! only demo items the person has not changed are touched.

use cardforge_core::addons::demo::{self as demo_addon, DEMO_ADDON_ID};
use cardforge_core::addons::package::Package;
use cardforge_core::addons::update::{self, Choice, RowStatus, UpdateOptions, UpdatePlan};
use cardforge_core::project::Project;
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::demo::DEMO_JSON;
use cardforge_core::setup::{self, demo, model::SetupKind};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const NEXT: &str = "999.0.0";
const FIRE: &str = "cf0de003-0000-4000-8000-000000000001";
const NEW_CARD_ID: &str = "cf0de007-0000-4000-8000-0000000fffff";

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn count(p: &Project, sql: &str) -> i64 {
    p.db().conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

fn card(p: &Project, name: &str) -> cardforge_core::setup::model::Card {
    cards::list(p.db(), &Default::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("card {name}"))
}

fn set_card_text(p: &Project, name: &str, text: &str) {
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

fn element(p: &Project, name: &str) -> setup::model::SetupItem {
    setup::list_items(&p.db().conn(), SetupKind::Element)
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
}

fn set_element_description(p: &Project, name: &str, text: &str) {
    let it = element(p, name);
    let mut data = it.data.clone();
    data["description"] = json!(text);
    setup::save_item(
        p,
        SetupKind::Element,
        setup::ItemInput {
            id: Some(it.id),
            name: it.name,
            data,
        },
    )
    .unwrap();
}

/// A later release's demo: changed texts and one new card.
fn next_demo() -> Package {
    let mut d: Value = serde_json::from_str(DEMO_JSON).unwrap();
    let cards = d["cards"].as_array_mut().unwrap();
    for c in cards.iter_mut() {
        let name = c["name"].as_str().unwrap().to_string();
        if ["Ember Scout", "Spark Archer", "Fireball"].contains(&name.as_str()) {
            c["values"]["text"] = json!(format!("{name}, new in {NEXT}."));
        }
    }
    let mut extra = cards[0].clone();
    extra["id"] = json!(NEW_CARD_ID);
    extra["name"] = json!("Ember Recruit");
    cards.push(extra);
    for it in d["items"].as_array_mut().unwrap() {
        if it["name"] == "Fire" || it["name"] == "Water" {
            it["data"]["description"] = json!(format!(
                "{} element, new in {NEXT}.",
                it["name"].as_str().unwrap()
            ));
        }
    }
    demo_addon::package_with(&d.to_string(), NEXT).unwrap()
}

fn row<'a>(plan: &'a UpdatePlan, kind: &str, name: &str) -> &'a update::UpdateRow {
    plan.rows
        .iter()
        .find(|r| r.kind == kind && r.name == name)
        .unwrap_or_else(|| panic!("no row for {kind} {name}: {:#?}", plan.rows))
}

fn text(p: &Project, name: &str) -> String {
    card(p, name)
        .values
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

#[test]
fn a_demo_update_only_touches_demo_items_nobody_changed() {
    let d = tempfile::tempdir().unwrap();
    let mut p = Project::create(d.path(), "Demo", "").unwrap();
    demo::add(&p).unwrap();
    let sb = sandbox();

    // The person's own changes: one card and one element edited, and one card
    // edited and then put back (it is no longer marked as demo).
    set_card_text(&p, "Spark Archer", "My archer.");
    set_element_description(&p, "Water", "My water.");
    let original = text(&p, "Fireball");
    set_card_text(&p, "Fireball", "Changed my mind.");
    set_card_text(&p, "Fireball", &original);
    assert!(!card(&p, "Fireball").is_demo);

    let pkg = next_demo();
    let check = demo_addon::check_with(&p, &sb, &pkg).unwrap();
    assert!(check.available, "{check:?}");
    assert_eq!(check.app_version, NEXT);

    let plan = update::plan(&p, &pkg, &sb).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert_eq!(row(&plan, "card", "Ember Scout").status, RowStatus::Updated);
    assert_eq!(row(&plan, "element", "Fire").status, RowStatus::Updated);
    assert_eq!(row(&plan, "card", "Ember Recruit").status, RowStatus::Added);
    for (kind, name) in [
        ("card", "Spark Archer"),
        ("card", "Fireball"),
        ("element", "Water"),
    ] {
        let r = row(&plan, kind, name);
        assert_eq!(r.status, RowStatus::KeptMine, "{name}");
        assert!(
            r.choices.is_empty(),
            "{name} offers no choice: {:?}",
            r.choices
        );
    }
    // Nothing in a demo update can replace the person's changes.
    assert!(plan.rows.iter().all(
        |r| !r.choices.contains(&Choice::TakeTheirs) && !r.choices.contains(&Choice::KeepBoth)
    ));
    let key = plan
        .rows
        .iter()
        .find(|r| r.name == "Spark Archer")
        .unwrap()
        .key
        .clone();
    let forced = UpdateOptions {
        choices: BTreeMap::from([(key, Choice::TakeTheirs)]),
        confirmed: true,
        ..Default::default()
    };
    assert!(update::update(&mut p, &pkg, &sb, &forced).is_err());
    assert_eq!(text(&p, "Spark Archer"), "My archer.");

    let report = update::update(&mut p, &pkg, &sb, &UpdateOptions::default()).unwrap();
    assert!(report.backup.is_some());

    // Untouched demo items took the new version and are still demo items.
    let scout = card(&p, "Ember Scout");
    assert_eq!(
        scout.values.get("text").cloned().unwrap(),
        json!(format!("Ember Scout, new in {NEXT}."))
    );
    assert!(scout.is_demo);
    let fire = element(&p, "Fire");
    assert_eq!(
        fire.data["description"],
        json!(format!("Fire element, new in {NEXT}."))
    );
    assert!(fire.is_demo);
    assert_eq!(fire.id, FIRE);

    // The person's changes are exactly as they left them.
    assert_eq!(text(&p, "Spark Archer"), "My archer.");
    assert_eq!(text(&p, "Fireball"), original);
    assert_eq!(element(&p, "Water").data["description"], json!("My water."));
    assert!(!element(&p, "Water").is_demo);

    // New demo cards arrive as demo cards with the demo's own ids.
    let recruit = card(&p, "Ember Recruit");
    assert!(recruit.is_demo);
    assert_eq!(recruit.id, NEW_CARD_ID);

    // The project now has the new demo version, so nothing more is offered.
    assert_eq!(
        count(
            &p,
            &format!(
                "SELECT count(*) FROM addons WHERE id = '{DEMO_ADDON_ID}' AND version = '{NEXT}'"
            )
        ),
        1
    );
    assert!(!demo_addon::check_with(&p, &sb, &pkg).unwrap().available);

    // Removing demo content still works on the updated demo.
    demo::remove(&p, true).unwrap();
    assert_eq!(
        count(
            &p,
            "SELECT count(*) FROM cards WHERE is_demo = 1 AND deleted_at IS NULL"
        ),
        0
    );
    assert_eq!(text(&p, "Spark Archer"), "My archer.");
}

#[test]
fn a_demo_update_is_only_offered_when_it_changes_something() {
    let d = tempfile::tempdir().unwrap();
    let sb = sandbox();

    // No demo content: nothing to update.
    let plain = Project::create(d.path(), "Plain", "").unwrap();
    let check = demo_addon::check_with(&plain, &sb, &next_demo()).unwrap();
    assert!(!check.available && check.installed_version.is_none());

    // Demo content from this version: nothing newer.
    let p = Project::create(d.path(), "Demo", "").unwrap();
    demo::add(&p).unwrap();
    assert!(!demo_addon::update_check(&p, &sb).unwrap().available);

    // A newer version number with the same content: not offered.
    let same = demo_addon::package_with(DEMO_JSON, NEXT).unwrap();
    let check = demo_addon::check_with(&p, &sb, &same).unwrap();
    assert!(!check.available, "{check:?}");
    assert_eq!(check.changes, 0);

    // Checking changes nothing.
    assert!(
        demo_addon::check_with(&p, &sb, &next_demo())
            .unwrap()
            .available
    );
    assert_ne!(
        text(&p, "Ember Scout"),
        format!("Ember Scout, new in {NEXT}.")
    );
    assert_eq!(
        count(
            &p,
            "SELECT count(*) FROM cards WHERE name = 'Ember Recruit'"
        ),
        0
    );
}
