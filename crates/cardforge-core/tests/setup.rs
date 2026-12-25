//! Game setup: item validation, references, usage checks, rules, rule set
//! import/export, demo content and card storage.

use cardforge_core::project::{OpenOptions, Project};
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::model::*;
use cardforge_core::setup::ruleset::{self, ImportOptions};
use cardforge_core::setup::{self, demo, ItemInput};
use cardforge_core::CoreError;
use serde_json::json;

fn new_project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Setup Test", "").unwrap();
    (d, p)
}

fn save(
    p: &Project,
    kind: SetupKind,
    name: &str,
    data: serde_json::Value,
) -> Result<SetupItem, CoreError> {
    setup::save_item(
        p,
        kind,
        ItemInput {
            id: None,
            name: name.into(),
            data,
        },
    )
}

fn basic_rules() -> GameRules {
    serde_json::from_value(json!({
        "zones": [
            {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
            {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
            {"id": "field", "name": "Field", "role": "play"}
        ],
        "phases": [{"id": "main", "name": "Main"}]
    }))
    .unwrap()
}

#[test]
fn migration_creates_setup_tables() {
    let (_d, p) = new_project();
    assert_eq!(
        p.db().schema_version().unwrap(),
        cardforge_core::db::latest_version()
    );
    let snap = setup::snapshot(p.db()).unwrap();
    assert!(snap.card_types.is_empty() && !snap.rules_configured && snap.problems.is_empty());
}

#[test]
fn creates_and_updates_each_kind() {
    let (_d, p) = new_project();
    let r = save(&p, SetupKind::Rarity, "Common", json!({"color": "#888888"})).unwrap();
    assert_eq!(r.kind, SetupKind::Rarity);
    save(
        &p,
        SetupKind::Resource,
        "Gold",
        json!({"color": "#ffcc00", "startingValue": 3, "maxValue": 5}),
    )
    .unwrap();
    save(&p, SetupKind::Element, "Light", json!({"color": "#ffffff"})).unwrap();
    save(
        &p,
        SetupKind::Keyword,
        "Flying",
        json!({"reminderText": "Can only be blocked by Flying."}),
    )
    .unwrap();
    save(
        &p,
        SetupKind::CardType,
        "Hero",
        json!({"fields": [{"id": "power", "label": "Power", "kind": "number"}]}),
    )
    .unwrap();
    let updated = setup::save_item(
        &p,
        SetupKind::Rarity,
        ItemInput {
            id: Some(r.id.clone()),
            name: "Basic".into(),
            data: json!({"color": "#777777"}),
        },
    )
    .unwrap();
    assert_eq!(updated.name, "Basic");
    assert_eq!(updated.data["color"], "#777777");
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.rarities.len(), 1);
    assert_eq!(
        snap.resources[0].data["generation"]["perTurn"], 0,
        "defaults are filled in"
    );
}

#[test]
fn rejects_invalid_documents() {
    let (_d, p) = new_project();
    let cases = [
        (SetupKind::Rarity, json!({"color": "red"}), "color"),
        (
            SetupKind::Rarity,
            json!({"color": "#ffffff", "typo": 1}),
            "unknown field",
        ),
        (
            SetupKind::Resource,
            json!({"color": "#ffffff", "startingValue": -1}),
            "below the minimum",
        ),
        (
            SetupKind::Resource,
            json!({"color": "#ffffff", "startingValue": 9, "maxValue": 5}),
            "above the maximum",
        ),
        (
            SetupKind::Keyword,
            json!({"behavior": {"run": "x"}}),
            "expected a sequence",
        ),
        (
            SetupKind::Keyword,
            json!({"behavior": [{"id": "a", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "cardforge.nope"}]}]}),
            "no built-in effect",
        ),
        (
            SetupKind::Keyword,
            json!({"parameters": [{"key": "amount"}], "behavior": [{"id": "a", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {"count": {"$param": "other"}}}]}]}),
            "no parameter \"other\"",
        ),
        (
            SetupKind::CardType,
            json!({"fields": [{"id": "Bad Key", "label": "X", "kind": "text"}]}),
            "field key",
        ),
        (
            SetupKind::CardType,
            json!({"fields": [{"id": "name", "label": "X", "kind": "text"}]}),
            "reserved",
        ),
        (
            SetupKind::CardType,
            json!({"fields": [{"id": "a", "label": "A", "kind": "text"}, {"id": "a", "label": "B", "kind": "text"}]}),
            "two fields",
        ),
        (
            SetupKind::CardType,
            json!({"fields": [{"id": "c", "label": "C", "kind": "choice"}]}),
            "at least one option",
        ),
        (
            SetupKind::CardType,
            json!({"fields": [{"id": "n", "label": "N", "kind": "number", "min": 5, "max": 1}]}),
            "minimum is above",
        ),
        (
            SetupKind::CardType,
            json!({"fields": [{"id": "n", "label": "N", "kind": "number", "max": 3, "default": 7}]}),
            "default",
        ),
        (
            SetupKind::Requirement,
            json!({"condition": {"type": "all", "conditions": []}}),
            "at least one condition",
        ),
        (
            SetupKind::Requirement,
            json!({"condition": {"type": "custom", "description": " "}}),
            "description",
        ),
    ];
    for (kind, data, expect) in cases {
        let err = save(&p, kind, "Thing", data.clone()).unwrap_err();
        assert!(
            err.to_string().contains(expect),
            "{kind:?} {data}: expected \"{expect}\" in \"{err}\""
        );
    }
    assert!(
        save(&p, SetupKind::Rarity, "  ", json!({"color": "#ffffff"})).is_err(),
        "blank name"
    );
    let snap = setup::snapshot(p.db()).unwrap();
    assert!(
        snap.rarities.is_empty() && snap.card_types.is_empty(),
        "nothing partial was written"
    );
}

#[test]
fn names_are_unique_per_kind() {
    let (_d, p) = new_project();
    save(&p, SetupKind::Element, "Fire", json!({"color": "#ff0000"})).unwrap();
    let err = save(&p, SetupKind::Element, "fire", json!({"color": "#ff0000"})).unwrap_err();
    assert!(matches!(err, CoreError::AlreadyExists(_)), "{err}");
    save(&p, SetupKind::Keyword, "Fire", json!({})).expect("same name in another kind is fine");
}

#[test]
fn references_must_exist() {
    let (_d, p) = new_project();
    let ghost = uuid::Uuid::new_v4().to_string();
    let err = save(
        &p,
        SetupKind::CardType,
        "Unit",
        json!({"requirementIds": [ghost]}),
    )
    .unwrap_err();
    assert!(err.to_string().contains("no longer exists"), "{err}");
    let err = save(
        &p,
        SetupKind::Requirement,
        "On field",
        json!({"condition": {"type": "cardCount", "zone": "field", "count": 1}}),
    )
    .unwrap_err();
    assert!(err.to_string().contains("zone \"field\""), "{err}");
    setup::save_rules(&p, &basic_rules()).unwrap();
    save(
        &p,
        SetupKind::Requirement,
        "On field",
        json!({"condition": {"type": "cardCount", "zone": "field", "count": 1}}),
    )
    .expect("zone exists now");
    assert!(
        setup::snapshot(p.db()).unwrap().card_types.is_empty(),
        "failed save rolled back"
    );
}

#[test]
fn delete_is_blocked_while_in_use_and_soft_references_are_cleaned() {
    let (_d, p) = new_project();
    setup::save_rules(&p, &basic_rules()).unwrap();
    let gold = save(&p, SetupKind::Resource, "Gold", json!({"color": "#ffcc00"})).unwrap();
    let req = save(
        &p,
        SetupKind::Requirement,
        "Pay gold",
        json!({"condition": {"type": "resourceCost", "resourceId": gold.id, "amount": null}}),
    )
    .unwrap();
    let fire = save(&p, SetupKind::Element, "Fire", json!({"color": "#ff0000"})).unwrap();
    let ice = save(
        &p,
        SetupKind::Element,
        "Ice",
        json!({"color": "#99ccff", "relations": {fire.id.clone(): "weak"}}),
    )
    .unwrap();

    let uses = setup::usages(p.db(), SetupKind::Resource, &gold.id).unwrap();
    assert_eq!(uses.len(), 1);
    assert!(uses[0].blocking);
    assert_eq!(uses[0].source_name, "Pay gold");

    let err = setup::delete_item(&p, SetupKind::Resource, &gold.id, true).unwrap_err();
    assert!(err.to_string().contains("Pay gold"), "{err}");
    assert!(matches!(
        setup::delete_item(&p, SetupKind::Requirement, &req.id, false),
        Err(CoreError::Cancelled(_))
    ));
    setup::delete_item(&p, SetupKind::Requirement, &req.id, true).unwrap();
    setup::delete_item(&p, SetupKind::Resource, &gold.id, true).expect("no longer used");

    // Element interactions are soft: deleting Fire removes Ice's relation to it.
    let report = setup::delete_item(&p, SetupKind::Element, &fire.id, true).unwrap();
    assert_eq!(report.cleaned.len(), 1);
    let snap = setup::snapshot(p.db()).unwrap();
    let ice_now = snap.elements.iter().find(|e| e.id == ice.id).unwrap();
    assert_eq!(ice_now.data["relations"], json!({}));
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);
    let audit: i64 = p
        .db()
        .conn()
        .query_row(
            "SELECT count(*) FROM audit_log WHERE action = 'setup.delete'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audit, 3, "deleted items are kept in the audit log");
}

#[test]
fn rules_cannot_drop_a_zone_that_is_used() {
    let (_d, p) = new_project();
    setup::save_rules(&p, &basic_rules()).unwrap();
    save(
        &p,
        SetupKind::Requirement,
        "On field",
        json!({"condition": {"type": "cardCount", "zone": "field", "count": 1}}),
    )
    .unwrap();
    let mut rules = basic_rules();
    rules.zones.retain(|z| z.id != "field");
    let err = setup::save_rules(&p, &rules).unwrap_err();
    assert!(err.to_string().contains("On field"), "{err}");
    assert_eq!(
        setup::get_rules(p.db()).unwrap().zones.len(),
        3,
        "rules unchanged"
    );
}

#[test]
fn rules_are_validated() {
    let (_d, p) = new_project();
    let mut r = basic_rules();
    r.zones.push(r.zones[0].clone());
    assert!(setup::save_rules(&p, &r)
        .unwrap_err()
        .to_string()
        .contains("two zones"));
    let mut r = basic_rules();
    r.players = 0;
    assert!(setup::save_rules(&p, &r).is_err());
    let mut r = basic_rules();
    r.deck.min_size = 40;
    r.deck.max_size = Some(30);
    assert!(setup::save_rules(&p, &r)
        .unwrap_err()
        .to_string()
        .contains("deck size"));
    let mut r = basic_rules();
    r.win_conditions.push(WinCondition::EmptyZoneDraw {
        zone: "library".into(),
    });
    assert!(setup::save_rules(&p, &r)
        .unwrap_err()
        .to_string()
        .contains("library"));
}

#[test]
fn reorder_requires_every_item() {
    let (_d, p) = new_project();
    let a = save(&p, SetupKind::Rarity, "A", json!({"color": "#000000"})).unwrap();
    let b = save(&p, SetupKind::Rarity, "B", json!({"color": "#000000"})).unwrap();
    assert!(setup::reorder(&p, SetupKind::Rarity, std::slice::from_ref(&a.id)).is_err());
    setup::reorder(&p, SetupKind::Rarity, &[b.id.clone(), a.id.clone()]).unwrap();
    let names: Vec<String> = setup::snapshot(p.db())
        .unwrap()
        .rarities
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, ["B", "A"]);
}

#[test]
fn demo_content_is_complete_consistent_and_idempotent() {
    let (_d, p) = new_project();
    let report = demo::add(&p).unwrap();
    assert_eq!(report.cards_added, 119, "{report:?}");
    assert!(report.cards_skipped.is_empty(), "{report:?}");
    let snap = setup::snapshot(p.db()).unwrap();
    for (label, n) in [
        ("card types", snap.card_types.len()),
        ("elements", snap.elements.len()),
        ("resources", snap.resources.len()),
        ("keywords", snap.keywords.len()),
        ("requirements", snap.requirements.len()),
        ("rarities", snap.rarities.len()),
    ] {
        assert!(n >= 2, "demo has at least two {label}");
    }
    assert!(snap.rules_configured);
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);
    assert!(snap.card_types.iter().all(|i| i.is_demo));

    let again = demo::add(&p).unwrap();
    assert!(
        again.added.is_empty() && again.cards_added == 0,
        "{again:?}"
    );
    assert_eq!(
        cards::list(p.db(), &CardQuery::default()).unwrap().len(),
        119
    );
}

#[test]
fn demo_removal_keeps_what_user_content_needs() {
    let (_d, p) = new_project();
    demo::add(&p).unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    let unit = snap
        .card_types
        .iter()
        .find(|t| t.name == "Unit")
        .unwrap()
        .clone();
    let fire = snap
        .elements
        .iter()
        .find(|t| t.name == "Fire")
        .unwrap()
        .id
        .clone();
    let common = snap
        .rarities
        .iter()
        .find(|t| t.name == "Common")
        .unwrap()
        .id
        .clone();
    // A card of the user's own that uses demo items.
    cards::save(
        &p,
        CardInput {
            id: None,
            card_type_id: unit.id.clone(),
            name: "My Dragon".into(),
            values: json!({"cost": {fire.clone(): 2, "any": 3}, "element": fire, "attack": 5, "health": 5, "rarity": common})
                .as_object()
                .cloned()
                .unwrap(),
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    // Editing a demo item makes it the user's own.
    let earth = snap
        .elements
        .iter()
        .find(|t| t.name == "Earth")
        .unwrap()
        .clone();
    setup::save_item(
        &p,
        SetupKind::Element,
        ItemInput {
            id: Some(earth.id.clone()),
            name: "Stone".into(),
            data: earth.data.clone(),
        },
    )
    .unwrap();

    assert!(matches!(
        demo::remove(&p, false),
        Err(CoreError::Cancelled(_))
    ));
    let report = demo::remove(&p, true).unwrap();
    let after = setup::snapshot(p.db()).unwrap();
    let names = |v: &Vec<SetupItem>| v.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&after.card_types), ["Unit"], "{report:?}");
    assert!(names(&after.elements).contains(&"Fire".to_string()));
    assert!(
        names(&after.elements).contains(&"Stone".to_string()),
        "edited demo item is untouched"
    );
    assert!(!names(&after.elements).contains(&"Water".to_string()));
    assert!(!report.kept.is_empty());
    let left = cards::list(p.db(), &CardQuery::default()).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "My Dragon");
    assert!(after.problems.is_empty(), "{:?}", after.problems);
}

#[test]
fn demo_removal_on_untouched_project_removes_everything() {
    let (_d, p) = new_project();
    demo::add(&p).unwrap();
    let report = demo::remove(&p, true).unwrap();
    assert!(report.kept.is_empty(), "{report:?}");
    assert!(report.rules_removed);
    let snap = setup::snapshot(p.db()).unwrap();
    assert!(
        snap.card_types.is_empty()
            && snap.elements.is_empty()
            && snap.resources.is_empty()
            && !snap.rules_configured
    );
}

#[test]
fn ruleset_round_trips_between_projects() {
    let (d, a) = new_project();
    demo::add(&a).unwrap();
    let file = d.path().join("rules.cfrules.json");
    ruleset::export(&a, &file).unwrap();

    let b = Project::create(d.path(), "Other Game", "").unwrap();
    let parsed = ruleset::read_file(&file).unwrap();
    assert!(parsed.cards.is_empty(), "rule sets do not carry cards");
    let report = ruleset::import(
        &b,
        &parsed,
        ImportOptions {
            include_rules: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.added.len(), parsed.items.len());
    let (sa, sb) = (
        setup::snapshot(a.db()).unwrap(),
        setup::snapshot(b.db()).unwrap(),
    );
    assert_eq!(sa.rules, sb.rules);
    assert_eq!(sa.card_types.len(), sb.card_types.len());
    assert!(sb.problems.is_empty());
    assert!(
        sb.card_types.iter().all(|t| !t.is_demo),
        "imported items are the user's own"
    );
}

#[test]
fn ruleset_import_reuses_same_named_items_and_needs_rules_for_zones() {
    let (d, a) = new_project();
    demo::add(&a).unwrap();
    let file = d.path().join("r.json");
    ruleset::export(&a, &file).unwrap();
    let parsed = ruleset::read_file(&file).unwrap();

    let b = Project::create(d.path(), "B", "").unwrap();
    // Without rules, requirements that check zones cannot resolve: nothing is imported.
    let err = ruleset::import(&b, &parsed, ImportOptions::default()).unwrap_err();
    assert!(err.to_string().contains("nothing was imported"), "{err}");
    assert!(setup::snapshot(b.db()).unwrap().elements.is_empty());

    // An existing "Fire" is kept and the file's references point at it.
    let my_fire = save(&b, SetupKind::Element, "Fire", json!({"color": "#aa0000"})).unwrap();
    let report = ruleset::import(
        &b,
        &parsed,
        ImportOptions {
            include_rules: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(report.kept_existing.iter().any(|k| k.contains("Fire")));
    let snap = setup::snapshot(b.db()).unwrap();
    assert_eq!(snap.elements.iter().filter(|e| e.name == "Fire").count(), 1);
    let water = snap.elements.iter().find(|e| e.name == "Water").unwrap();
    assert!(
        water.data["relations"].get(&my_fire.id).is_some(),
        "relation remapped to the existing Fire"
    );
    assert!(snap.problems.is_empty(), "{:?}", snap.problems);
}

#[test]
fn ruleset_rejects_foreign_or_newer_files() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("x.json");
    std::fs::write(&path, r#"{"format": "something-else", "formatVersion": 1}"#).unwrap();
    assert!(ruleset::read_file(&path)
        .unwrap_err()
        .to_string()
        .contains("not a Homebrew rule set"));
    std::fs::write(
        &path,
        r#"{"format": "cardforge.ruleset", "formatVersion": 99}"#,
    )
    .unwrap();
    assert!(matches!(
        ruleset::read_file(&path),
        Err(CoreError::TooNew { .. })
    ));
    std::fs::write(&path, "not json").unwrap();
    assert!(matches!(
        ruleset::read_file(&path),
        Err(CoreError::Json { .. })
    ));
}

#[test]
fn cards_are_validated_against_their_type() {
    let (_d, p) = new_project();
    demo::add(&p).unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    let spell = snap
        .card_types
        .iter()
        .find(|t| t.name == "Spell")
        .unwrap()
        .id
        .clone();
    let input = |values: serde_json::Value| CardInput {
        id: None,
        card_type_id: spell.clone(),
        name: "Test Spell".into(),
        values: values.as_object().cloned().unwrap(),
        parked: None,
        template_id: None,
        layout: None,
    };
    let err = cards::save(&p, input(json!({}))).unwrap_err().to_string();
    assert!(
        err.contains("Cost is required") && err.contains("Rules text is required"),
        "{err}"
    );
    let err = cards::save(&p, input(json!({"power": 3})))
        .unwrap_err()
        .to_string();
    assert!(err.contains("\"power\" is not a field"), "{err}");
    let ghost = uuid::Uuid::new_v4().to_string();
    let water = snap
        .elements
        .iter()
        .find(|r| r.name == "Water")
        .unwrap()
        .id
        .clone();
    let err = cards::save(
        &p,
        input(json!({"cost": {water.clone(): 1}, "element": ghost, "text": "x"})),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("no longer exists"), "{err}");
    let card = cards::save(
        &p,
        input(json!({"cost": {water.clone(): 1}, "element": water, "text": "Splash."})),
    )
    .unwrap();
    assert!(card.values.contains_key("rarity"), "default rarity applied");
    assert!(!card.is_demo);

    let found = cards::list(
        p.db(),
        &CardQuery {
            search: Some("test".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    let spells = cards::list(
        p.db(),
        &CardQuery {
            card_type_id: Some(spell.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(spells.len(), 35);
    let none = cards::list(
        p.db(),
        &CardQuery {
            search: Some("100%_".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(none.is_empty(), "LIKE wildcards are escaped");

    // A card type in use cannot be deleted.
    let err = setup::delete_item(&p, SetupKind::CardType, &spell, true).unwrap_err();
    assert!(
        err.to_string().contains("is still used by") && err.to_string().contains("more"),
        "{err}"
    );
    cards::delete(&p, &card.id, true).unwrap();
    assert!(
        cards::get(p.db(), &card.id).unwrap().deleted_at.is_some(),
        "delete moves to the trash"
    );
}

#[test]
fn setup_survives_reopen() {
    let d = tempfile::tempdir().unwrap();
    let root = {
        let p = Project::create(d.path(), "Persist", "").unwrap();
        demo::add(&p).unwrap();
        p.root().to_path_buf()
    };
    let p = Project::open(
        &root,
        OpenOptions {
            backup_on_open: false,
            keep_backups: 1,
        },
    )
    .unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.card_count, 119);
    assert_eq!(snap.rules.zones.len(), 6);
}

#[test]
fn version_one_projects_upgrade_with_a_backup() {
    use cardforge_core::db::{Database, MIGRATIONS};
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("game.db");
    drop(Database::open_with(&path, d.path(), &MIGRATIONS[..1]).unwrap());
    let (db, report) = Database::open(&path, &d.path().join("backups")).unwrap();
    assert_eq!(
        (report.from_version, report.to_version),
        (1, cardforge_core::db::latest_version())
    );
    assert!(report.pre_migration_backup.is_some());
    assert!(setup::snapshot(&db).unwrap().problems.is_empty());
}

#[test]
fn assets_used_as_icons_cannot_be_removed() {
    use cardforge_core::assets::{self, AssetKind, ConflictPolicy, ImportOptions};
    let (d, p) = new_project();
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let src = d.path().join("flame.png");
    std::fs::write(&src, png).unwrap();
    let opts = ImportOptions {
        on_conflict: ConflictPolicy::Rename,
        allow_duplicate: false,
    };
    let asset = match assets::import(&p, &src, AssetKind::Icons, opts).unwrap() {
        assets::ImportOutcome::Imported { asset } => asset,
        other => panic!("{other:?}"),
    };
    let fire = save(
        &p,
        SetupKind::Element,
        "Fire",
        json!({"color": "#ff0000", "iconAssetId": asset.id}),
    )
    .unwrap();
    let err = assets::remove(&p, &asset.id, true).unwrap_err();
    assert!(err.to_string().contains("element \"Fire\""), "{err}");
    let mut data = fire.data.clone();
    data["iconAssetId"] = serde_json::Value::Null;
    setup::save_item(
        &p,
        SetupKind::Element,
        ItemInput {
            id: Some(fire.id),
            name: "Fire".into(),
            data,
        },
    )
    .unwrap();
    assets::remove(&p, &asset.id, true).expect("unused now");
}

#[test]
fn rarity_icons_are_saved_validated_and_in_use() {
    use cardforge_core::assets::{self, AssetKind, ConflictPolicy, ImportOptions};
    let (d, p) = new_project();
    let err = save(
        &p,
        SetupKind::Rarity,
        "Cursed",
        json!({"color": "#cc0000", "iconAssetId": "not an id"}),
    )
    .unwrap_err();
    assert!(!err.to_string().is_empty());
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let src = d.path().join("skull.png");
    std::fs::write(&src, png).unwrap();
    let opts = ImportOptions {
        on_conflict: ConflictPolicy::Rename,
        allow_duplicate: false,
    };
    let asset = match assets::import(&p, &src, AssetKind::Icons, opts).unwrap() {
        assets::ImportOutcome::Imported { asset } => asset,
        other => panic!("{other:?}"),
    };
    let cursed = save(
        &p,
        SetupKind::Rarity,
        "Cursed",
        json!({"color": "#cc0000", "iconAssetId": asset.id}),
    )
    .unwrap();
    assert_eq!(cursed.data["iconAssetId"], json!(asset.id));
    let err = assets::remove(&p, &asset.id, true).unwrap_err();
    assert!(err.to_string().contains("rarity \"Cursed\""), "{err}");
    // Rarities without an icon keep their old shape on disk.
    let plain = save(&p, SetupKind::Rarity, "Common", json!({"color": "#888888"})).unwrap();
    assert_eq!(plain.data, json!({"color": "#888888"}));
}

#[test]
fn table_look_is_validated_and_its_images_are_in_use() {
    use cardforge_core::assets::{self, AssetKind, ConflictPolicy, ImportOptions, ImportOutcome};
    let (d, p) = new_project();
    let mut r = basic_rules();
    r.table.theme.background_color = Some("green".into());
    let err = setup::save_rules(&p, &r).unwrap_err();
    assert!(err.to_string().contains("table background color"), "{err}");
    r.table.theme.background_color = Some("#1d6b3a".into());
    r.table.theme.font_family = Some("Georgia; color: red".into());
    assert!(setup::save_rules(&p, &r).is_err());
    r.table.theme.font_family = Some("Georgia".into());
    r.table.card_back_asset_id = Some("missing".into());
    assert!(
        setup::save_rules(&p, &r).is_err(),
        "the card back must exist"
    );

    // A real image as card back and background: removing it is blocked.
    let file = d.path().join("back.png");
    std::fs::write(
        &file,
        [
            0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99,
            0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ],
    )
    .unwrap();
    let asset = match assets::import(
        &p,
        &file,
        AssetKind::Backgrounds,
        ImportOptions {
            on_conflict: ConflictPolicy::Rename,
            allow_duplicate: false,
        },
    )
    .unwrap()
    {
        ImportOutcome::Imported { asset } => asset,
        other => panic!("{other:?}"),
    };
    r.table.card_back_asset_id = Some(asset.id.clone());
    r.table.theme.background_asset_id = Some(asset.id.clone());
    r.table.zones.insert(
        "deck".into(),
        ZoneLayout {
            area: TableArea::Main,
            display: ZoneDisplay::Row,
            ..Default::default()
        },
    );
    setup::save_rules(&p, &r).unwrap();
    let err = assets::remove(&p, &asset.id, true).unwrap_err();
    assert!(err.to_string().contains("card back"), "{err}");

    // The table round-trips, and an untouched table is left out of the rules.
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.rules.table, r.table);
    let plain = serde_json::to_value(basic_rules()).unwrap();
    assert!(plain.get("table").is_none());
}

#[test]
fn free_table_layout_round_trips_and_is_validated() {
    let (_d, p) = new_project();
    let mut r = basic_rules();
    r.table = serde_json::from_value(json!({
        "mode": "free",
        "panel": "left",
        "playerInfo": {"x": 2, "y": 88, "w": 20, "h": 8},
        "zones": {
            "field": {"box": {"x": 10, "y": 55, "w": 70, "h": 22}, "cardSize": 18, "label": "Battlefield",
                       "frame": {"fill": "#102030", "radius": 12, "opacity": 0.8, "hideLabel": true}},
            "deck": {"box": {"x": 85, "y": 60, "w": 10, "h": 18}, "opponentBox": {"x": 5, "y": 5, "w": 10, "h": 18}}
        },
        "opponent": "own",
        "layers": [
            {"id": "mat", "kind": "shape", "fill": "#2f6b45", "radius": 3, "box": {"x": 5, "y": 52, "w": 90, "h": 46}, "side": "eachPlayer"},
            {"id": "title", "name": "Title", "kind": "text", "text": "Duel", "size": 6, "bold": true, "box": {"x": 40, "y": 45, "w": 20, "h": 10}, "rotation": -5, "opacity": 0.5}
        ]
    }))
    .unwrap();
    setup::save_rules(&p, &r).unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.rules.table, r.table);
    assert_eq!(snap.rules.table.mode, TableMode::Free);
    let b = snap.rules.table.zones["field"].area_box.unwrap();
    assert_eq!(
        b.mirrored(),
        TableBox {
            x: 20.0,
            y: 23.0,
            w: 70.0,
            h: 22.0
        }
    );

    let mut bad = r.clone();
    bad.table.zones.get_mut("field").unwrap().area_box = Some(TableBox {
        x: 10.0,
        y: 10.0,
        w: 0.0,
        h: 5.0,
    });
    assert!(setup::save_rules(&p, &bad)
        .unwrap_err()
        .to_string()
        .contains("Field"));
    let mut bad = r.clone();
    bad.table.layers.push(bad.table.layers[0].clone());
    assert!(setup::save_rules(&p, &bad)
        .unwrap_err()
        .to_string()
        .contains("unique id"));
    let mut bad = r.clone();
    bad.table.layers.push(serde_json::from_value(json!({"id": "pic", "kind": "image", "assetId": "nope", "box": {"x": 0, "y": 0, "w": 10, "h": 10}})).unwrap());
    assert!(
        setup::save_rules(&p, &bad).is_err(),
        "an image layer must use an existing asset"
    );
}

#[test]
fn a_rearranged_realms_table_round_trips_and_is_validated() {
    let (_d, p) = new_project();
    let mut r = basic_rules();
    let table = json!({
        "mode": "realms",
        "realms": {
            "zones": {"field": {"box": {"x": 10.0, "y": 55.0, "w": 70.0, "h": 22.0}, "opponentBox": {"x": 10.0, "y": 12.0, "w": 70.0, "h": 22.0}}},
            "parts": {"you": {"x": 1.0, "y": 70.0, "w": 11.0, "h": 28.0}, "actions": {"x": 80.0, "y": 40.0, "w": 16.0, "h": 20.0}},
            "layers": [{"id": "title", "kind": "text", "text": "Duel", "size": 6.0, "box": {"x": 40.0, "y": 45.0, "w": 20.0, "h": 10.0}}]
        }
    });
    r.table = serde_json::from_value(table.clone()).unwrap();
    setup::save_rules(&p, &r).unwrap();
    let saved = setup::snapshot(p.db()).unwrap().rules.table;
    assert_eq!(serde_json::to_value(&saved).unwrap(), table);

    let refuses = |patch: &dyn Fn(&mut RealmsDesign), says: &str| {
        let mut bad = r.clone();
        patch(&mut bad.table.realms);
        let e = setup::save_rules(&p, &bad).unwrap_err().to_string();
        assert!(e.contains(says), "{e}");
    };
    let none = TableBox::default();
    refuses(
        &|d| d.zones.get_mut("field").unwrap().opponent_box = Some(none),
        "Field",
    );
    refuses(
        &|d| {
            d.parts.insert(RealmsPart::Log, none);
        },
        "part of the table",
    );
    refuses(&|d| d.layers.push(d.layers[0].clone()), "unique id");
    // A picture on it is in use, so it has to exist.
    let picture = json!({"id": "pic", "kind": "image", "assetId": "nope", "box": {"x": 0, "y": 0, "w": 10, "h": 10}});
    let mut bad = r.clone();
    (bad.table.realms.layers).push(serde_json::from_value(picture).unwrap());
    assert!(setup::save_rules(&p, &bad).is_err());
}

#[test]
fn battle_screen_settings_round_trip_are_validated_and_cleaned_up() {
    let (_d, p) = new_project();
    let health = save(
        &p,
        SetupKind::Resource,
        "Health",
        json!({"color": "#cc2222", "startingValue": 20}),
    )
    .unwrap();
    let fire = save(&p, SetupKind::Element, "Fire", json!({"color": "#ff6600"})).unwrap();
    let spark = save(
        &p,
        SetupKind::VisualEffect,
        "Spark",
        json!({"layers": [{"kind": "burst", "color": "#ffcc00"}]}),
    )
    .unwrap();
    let mut r = basic_rules();
    r.table = serde_json::from_value(json!({
        "hoverZoom": {"delay": 0.8, "size": 60, "allZones": true},
        "showElements": true,
        "amounts": {
            health.id.clone(): {"style": "bar", "color": "#ff0000", "max": 30, "hideName": true},
            fire.id.clone(): {"style": "pips"}
        },
        "zones": {
            "hand": {"display": "hand", "spread": 45},
            "deck": {"drawMotion": "flip", "drawEffect": {"effect": spark.id.clone(), "speed": 2.0}}
        }
    }))
    .unwrap();
    setup::save_rules(&p, &r).unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.rules.table, r.table);
    assert_eq!(snap.rules.table.zones["hand"].display, ZoneDisplay::Hand);
    assert_eq!(snap.rules.table.zones["deck"].draw_motion, DrawMotion::Flip);
    assert_eq!(snap.rules.table.amounts[&health.id].style, AmountStyle::Bar);

    // Out-of-range values are refused.
    for (patch, msg) in [
        (json!({"hoverZoom": {"delay": 11, "size": 50}}), "delay"),
        (json!({"hoverZoom": {"delay": 1, "size": 5}}), "size"),
        (json!({"zones": {"hand": {"spread": 200}}}), "spread"),
        (
            json!({"zones": {"deck": {"drawEffect": {"effect": spark.id.clone(), "speed": 9}}}}),
            "speed",
        ),
        (
            json!({"amounts": {health.id.clone(): {"max": 0}}}),
            "full bar",
        ),
        (
            json!({"amounts": {health.id.clone(): {"color": "red"}}}),
            "color",
        ),
    ] {
        let mut bad = basic_rules();
        bad.table = serde_json::from_value(patch).unwrap();
        let err = setup::save_rules(&p, &bad).unwrap_err().to_string();
        assert!(err.contains(msg), "{msg}: {err}");
    }
    // A look for a resource that does not exist, or an unknown draw effect, is refused.
    let mut bad = basic_rules();
    bad.table = serde_json::from_value(json!({"amounts": {"nope": {"style": "bar"}}})).unwrap();
    assert!(setup::save_rules(&p, &bad).is_err());
    let mut bad = basic_rules();
    bad.table =
        serde_json::from_value(json!({"zones": {"deck": {"drawEffect": {"effect": "nope"}}}}))
            .unwrap();
    assert!(setup::save_rules(&p, &bad).is_err());

    // Deleting what the looks name is not blocked: the looks are removed.
    setup::delete_item(&p, SetupKind::Resource, &health.id, true).unwrap();
    setup::delete_item(&p, SetupKind::Element, &fire.id, true).unwrap();
    setup::delete_item(&p, SetupKind::VisualEffect, &spark.id, true).unwrap();
    let t = setup::snapshot(p.db()).unwrap().rules.table;
    assert!(t.amounts.is_empty());
    assert!(t.zones["deck"].draw_effect.is_none());
    assert_eq!(t.zones["deck"].draw_motion, DrawMotion::Flip);
}

#[test]
fn tag_settings_are_saved_and_validated() {
    let (_d, p) = new_project();
    let mut r = basic_rules();
    r.tags = vec![
        TagInfo {
            name: "Treasure".into(),
            color: Some("#d4af37".into()),
            description: String::new(),
        },
        TagInfo {
            name: "Raccoon".into(),
            color: None,
            description: "Side deck only".into(),
        },
    ];
    setup::save_rules(&p, &r).unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.rules.tags, r.tags);
    let json = serde_json::to_value(&snap.rules).unwrap();
    assert_eq!(
        json["tags"][1],
        json!({"name": "Raccoon", "description": "Side deck only"})
    );

    let mut bad = r.clone();
    bad.tags[0].color = Some("gold".into());
    assert!(setup::save_rules(&p, &bad).is_err());
    let mut twice = r.clone();
    twice.tags[1].name = "treasure".into();
    assert!(setup::save_rules(&p, &twice).is_err());
    let mut unnamed = r.clone();
    unnamed.tags[1].name = "  ".into();
    assert!(setup::save_rules(&p, &unnamed).is_err());

    // Rules without tag settings don't write the key.
    let plain = serde_json::to_value(basic_rules()).unwrap();
    assert!(plain.get("tags").is_none());
    // Templates can use the tag color.
    let paint: Paint =
        serde_json::from_value(json!({"type": "tags", "fallback": "#888888"})).unwrap();
    assert_eq!(
        paint,
        Paint::Tags {
            fallback: "#888888".into()
        }
    );
}
