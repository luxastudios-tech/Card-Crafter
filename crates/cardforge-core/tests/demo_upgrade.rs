//! A game built on the demo content, exported as an addon and installed into
//! a project that has the demo (or does not), then upgraded to a newer
//! version of the game: the demo decks keep working. Also: keeping the demo
//! content as the project's own, and demo keys that survive renames.

use cardforge_core::addons::demo as demo_addon;
use cardforge_core::addons::install::{self, InstallOptions};
use cardforge_core::addons::update::{self, UpdateOptions};
use cardforge_core::addons::{export, package, Limits};
use cardforge_core::decks;
use cardforge_core::extensions::{self, EffectSource};
use cardforge_core::project::Project;
use cardforge_core::scripting::{Limits as LuaLimits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::{self, model::SetupKind};
use serde_json::json;
use std::path::{Path, PathBuf};

fn sandbox() -> Sandbox {
    Sandbox::new(LuaLimits::default()).unwrap()
}

fn count(p: &Project, sql: &str) -> i64 {
    p.db().conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

/// A new project with the demo content and the demo decks, as **New project** makes it.
fn demo_project(dir: &Path, name: &str) -> Project {
    let p = Project::create(dir, name, "").unwrap();
    setup::demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    p
}

/// Export the whole project (every item and card) as the game addon `me.game`.
fn export_game(p: &mut Project, version: &str) -> PathBuf {
    let reg = extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    );
    let mut r = export::defaults(p).unwrap().request;
    r.details.id = "me.game".into();
    r.details.author = "Me".into();
    r.details.version = version.into();
    r.cards = cards::list(p.db(), &Default::default())
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    export::export(p, &reg, &sandbox(), &r, None).unwrap().path
}

fn set_text(p: &Project, name: &str, text: &str) {
    let c = cards::list(p.db(), &Default::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap();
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

fn text_of(p: &Project, name: &str) -> String {
    cards::list(p.db(), &Default::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
        .values["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn assert_demo_decks_valid(p: &Project) {
    let all = decks::list(p.db()).unwrap();
    assert_eq!(all.len(), decks_count());
    for d in all {
        let r = decks::check_deck(p, &d.id).unwrap();
        assert!(r.valid, "{}: {:?}", d.name, r.problems);
    }
}

fn decks_count() -> usize {
    setup::demo::decks().len()
}

#[test]
fn a_game_built_on_the_demo_upgrades_a_project_that_has_the_demo() {
    let d = tempfile::tempdir().unwrap();
    let mut author = demo_project(&d.path().join("a"), "Author");
    set_text(&author, "Fireball", "Version one.");
    let v1 = export_game(&mut author, "1.0.0");

    let mut player = demo_project(&d.path().join("b"), "Player");
    let pkg1 = package::read(&v1, Limits::default()).unwrap();
    let plan = install::plan(&player, &pkg1, &sandbox()).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    // Every clash is with untouched demo content: replaced by default, no confirmation.
    assert!(plan.conflicts.iter().all(|c| c.demo));
    assert!(plan.rules_demo);
    let r = install::install(
        &mut player,
        &pkg1,
        &sandbox(),
        &InstallOptions {
            include_cards: true,
            rules: install::RulesChoice::Replace,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        r.renamed.is_empty(),
        "nothing is duplicated: {:?}",
        r.renamed
    );
    assert_eq!(r.replaced.len(), plan.conflicts.len());
    assert_eq!(r.cards_added, 0);
    assert_eq!(r.cards_replaced, 119);
    // The game's version replaced the demo card in place (same id), so the
    // demo decks still find every card.
    assert_eq!(text_of(&player, "Fireball"), "Version one.");
    assert_eq!(
        count(&player, "SELECT count(*) FROM cards WHERE is_demo = 1"),
        0
    );
    assert_demo_decks_valid(&player);

    // Version two changes a card; the update reaches the player's project.
    set_text(&author, "Fireball", "Version two.");
    let v2 = export_game(&mut author, "1.1.0");
    let pkg2 = package::read(&v2, Limits::default()).unwrap();
    let plan = update::plan(&player, &pkg2, &sandbox()).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    update::update(
        &mut player,
        &pkg2,
        &sandbox(),
        &UpdateOptions {
            confirmed: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(text_of(&player, "Fireball"), "Version two.");
    assert_demo_decks_valid(&player);
}

#[test]
fn demo_decks_find_demo_cards_by_name_in_a_game_installed_from_an_addon() {
    let d = tempfile::tempdir().unwrap();
    let mut author = demo_project(&d.path().join("a"), "Author");
    let v1 = export_game(&mut author, "1.0.0");
    // A project without the demo: the game's cards get new ids.
    let mut player = Project::create(&d.path().join("b"), "Player", "").unwrap();
    let pkg = package::read(&v1, Limits::default()).unwrap();
    install::install(
        &mut player,
        &pkg,
        &sandbox(),
        &InstallOptions {
            include_cards: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        count(
            &player,
            "SELECT count(*) FROM cards WHERE id LIKE 'cf0de007-%'"
        ),
        0
    );
    assert_eq!(decks::add_demo(&player).unwrap(), decks_count());
    assert_demo_decks_valid(&player);
}

#[test]
fn keeping_the_demo_content_makes_it_the_projects_own() {
    let d = tempfile::tempdir().unwrap();
    let mut p = demo_project(d.path(), "Keep");
    assert!(matches!(
        setup::demo::promote(&p, false),
        Err(cardforge_core::CoreError::Cancelled(_))
    ));
    let items: usize = SetupKind::ALL
        .into_iter()
        .map(|k| setup::list_items(&p.db().conn(), k).unwrap().len())
        .sum();
    let r = setup::demo::promote(&p, true).unwrap();
    assert_eq!(r.items, items);
    assert_eq!(r.cards, 119);
    assert_eq!(r.decks, decks_count());
    assert!(r.rules);
    for table in ["cards", "decks", "game_rules", "elements", "card_types"] {
        assert_eq!(
            count(
                &p,
                &format!("SELECT count(*) FROM {table} WHERE is_demo = 1")
            ),
            0,
            "{table}"
        );
    }
    // No longer tracked as the demo addon: no demo updates, nothing to remove.
    assert!(install::installed(&p).unwrap().is_empty());
    p.sync_addons().unwrap();
    let removed = setup::demo::remove(&p, true).unwrap();
    assert!(removed.removed.is_empty(), "{:?}", removed.removed);
    assert_eq!(decks::remove_demo(&p).unwrap(), 0);
    assert_eq!(cards::list(p.db(), &Default::default()).unwrap().len(), 119);
    // Adding the demo again adds nothing that has the same name.
    let again = setup::demo::add(&p).unwrap();
    assert!(
        again.added.is_empty() && again.cards_added == 0,
        "{again:?}"
    );
}

#[test]
fn renamed_demo_items_keep_their_first_addon_key() {
    let (setup, cards) = demo_addon::content().unwrap();
    let key = |name: &str| {
        setup["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == name)
            .unwrap_or_else(|| panic!("{name}"))["key"]
            .as_str()
            .unwrap()
            .to_string()
    };
    // Equipment became Artifact; projects with the older demo see an update, not a new type.
    assert_eq!(key("Artifact"), "cardtype.equipment");
    assert_eq!(key("Artifact frame"), "template.equipment-frame");
    assert_eq!(key("Unit"), "cardtype.unit");
    // So did the leaders that got another name.
    for (name, first) in [
        ("Aurelius, Dawn Paladin", "card.aurelia-dawn-paladin"),
        ("Solaron, Dawnstorm Herald", "card.solara-dawnstorm-herald"),
        ("Archmage Velor", "card.archmage-velira"),
        ("Pyros, the Undying Flame", "card.pyra-the-undying-flame"),
        ("Nereus, Tide King", "card.nerissa-tide-queen"),
        ("Zephyr, King of Storms", "card.zephyra-queen-of-storms"),
    ] {
        let card = (cards["cards"].as_array().unwrap().iter()).find(|c| c["name"] == name);
        assert_eq!(card.unwrap_or_else(|| panic!("{name}"))["key"], first);
    }
}

#[test]
fn every_element_has_a_demo_deck_and_artifacts_are_colorless() {
    let d = tempfile::tempdir().unwrap();
    let p = demo_project(d.path(), "Decks");
    let elements = setup::list_items(&p.db().conn(), SetupKind::Element).unwrap();
    let all = decks::list(p.db()).unwrap();
    for e in &elements {
        let mono = all.iter().any(|dk| {
            let r = decks::check_deck(&p, &dk.id).unwrap();
            r.leader
                .as_ref()
                .is_some_and(|l| l.elements == vec![e.id.clone()])
        });
        assert!(mono, "a single-element demo deck for {}", e.name);
    }
    let artifact = all.iter().find(|d| d.name == "Artifact demo deck").unwrap();
    let cards = cards::list(p.db(), &Default::default()).unwrap();
    for entry in &artifact.cards {
        let c = cards.iter().find(|c| c.id == entry.card_id).unwrap();
        if c.values
            .get("subtypes")
            .is_some_and(|s| s == &json!(["Construct"]))
        {
            assert!(c.values.get("element").is_none(), "{} is colorless", c.name);
            let cost = c.values["cost"].as_object().unwrap();
            assert_eq!(cost.keys().collect::<Vec<_>>(), ["any"], "{}", c.name);
            assert!(c.values["supertype"].as_str().unwrap().contains("Artifact"));
        }
    }
    let types = setup::list_items(&p.db().conn(), SetupKind::CardType).unwrap();
    assert!(types.iter().any(|t| t.name == "Artifact"));
    assert!(!types.iter().any(|t| t.name == "Equipment"));
}
