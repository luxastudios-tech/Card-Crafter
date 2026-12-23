//! Shared abilities: one ability used by many cards, kept equal everywhere.

use crate::world::{item, World};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, linked};
use serde_json::{json, Value};

fn shared(count: i64) -> Ability {
    serde_json::from_value(json!({
        "id": "s1", "name": "Study", "trigger": {"event": "played"},
        "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {"count": count}}]
    }))
    .unwrap()
}

fn copy(own_id: &str, count: i64) -> Value {
    let mut a = serde_json::to_value(shared(count)).unwrap();
    a["id"] = json!(own_id);
    a["link"] = json!("s1");
    a
}

fn abilities(w: &World, card: &str) -> Vec<Ability> {
    let c = cards::get(w.p.db(), card).unwrap();
    serde_json::from_value(c.values["abilities"].clone()).unwrap()
}

fn drawn(a: &Ability) -> Value {
    serde_json::to_value(&a.steps).unwrap()[0]["params"]["count"].clone()
}

#[test]
fn a_change_reaches_every_user_and_nothing_else() {
    let w = World::new();
    linked::save(&w.p, &shared(1)).unwrap();
    let a = w.card(
        &w.unit,
        "Scholar",
        json!({"health": 1, "abilities": [copy("x", 1)]}),
    );
    let trashed = w.card(
        &w.unit,
        "Old",
        json!({"health": 1, "abilities": [copy("y", 1)]}),
    );
    cards::trash(&w.p, std::slice::from_ref(&trashed)).unwrap();
    let mut own = serde_json::to_value(shared(1)).unwrap();
    own["id"] = json!("z");
    let other = w.card(&w.unit, "Other", json!({"health": 1, "abilities": [own]}));
    let kw = item(
        &w.p,
        SetupKind::Keyword,
        "Wise",
        json!({"behavior": [copy("k", 1)]}),
    );

    let r = linked::save(&w.p, &shared(3)).unwrap();
    let mut names: Vec<&str> = r.changed.iter().map(|c| c.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Old", "Scholar", "Wise"]);

    let list = abilities(&w, &a);
    assert_eq!(drawn(&list[0]), json!(3));
    assert_eq!(list[0].id, "x", "a copy keeps its own id");
    assert_eq!(list[0].link.as_deref(), Some("s1"));
    assert_eq!(drawn(&abilities(&w, &other)[0]), json!(1));
    let snap = setup::snapshot(w.p.db()).unwrap();
    let k = snap.keywords.iter().find(|k| k.id == kw).unwrap();
    assert_eq!(k.data["behavior"][0]["steps"][0]["params"]["count"], 3);

    // Saving it again unchanged rewrites nothing.
    assert!(linked::save(&w.p, &shared(3)).unwrap().changed.is_empty());

    let uses = linked::uses(&w.p).unwrap();
    let mut users: Vec<&str> = uses["s1"].iter().map(|u| u.name.as_str()).collect();
    users.sort();
    assert_eq!(
        users,
        ["Scholar", "Wise"],
        "cards in the trash are left out"
    );
}

#[test]
fn an_older_screen_cannot_undo_a_shared_change() {
    let w = World::new();
    linked::save(&w.p, &shared(1)).unwrap();
    let id = w.card(
        &w.unit,
        "Scholar",
        json!({"health": 1, "abilities": [copy("x", 1)]}),
    );
    let before = setup::get_rules(w.p.db()).unwrap();
    linked::save(&w.p, &shared(4)).unwrap();

    // The card editor still holds the old copy.
    let c = cards::get(w.p.db(), &id).unwrap();
    cards::save(
        &w.p,
        CardInput {
            id: Some(id.clone()),
            card_type_id: c.card_type_id,
            name: c.name,
            values: json!({"health": 2, "abilities": [copy("x", 1)]})
                .as_object()
                .cloned()
                .unwrap(),
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    assert_eq!(drawn(&abilities(&w, &id)[0]), json!(4));

    // The Rules screen still holds the old rules.
    setup::save_rules(&w.p, &before).unwrap();
    let now = setup::get_rules(w.p.db()).unwrap();
    assert_eq!(drawn(&now.shared_abilities[0]), json!(4));
}

#[test]
fn removing_it_leaves_separate_copies() {
    let w = World::new();
    linked::save(&w.p, &shared(2)).unwrap();
    let id = w.card(
        &w.unit,
        "Scholar",
        json!({"health": 1, "abilities": [copy("x", 2)]}),
    );
    let r = linked::delete(&w.p, "s1").unwrap();
    assert_eq!(r.changed.len(), 1);
    let list = abilities(&w, &id);
    assert_eq!(drawn(&list[0]), json!(2));
    assert_eq!(list[0].link, None);
    assert!(linked::delete(&w.p, "s1").is_err());
    // A new one with the same id does not take the card back over.
    linked::save(&w.p, &shared(5)).unwrap();
    assert_eq!(drawn(&abilities(&w, &id)[0]), json!(2));
}

#[test]
fn it_is_checked_and_protects_what_it_uses() {
    let w = World::new();
    let mut bad = shared(1);
    bad.name = " ".into();
    assert!(linked::save(&w.p, &bad).is_err());
    let mut twin = shared(1);
    linked::save(&w.p, &twin).unwrap();
    twin.id = "s2".into();
    twin.name = "study".into();
    assert!(linked::save(&w.p, &twin).is_err(), "names are unique");

    let mut uses_fire = shared(1);
    uses_fire.condition = serde_json::from_value(json!({
        "type": "hasElement", "elementId": w.earth
    }))
    .unwrap();
    linked::save(&w.p, &uses_fire).unwrap();
    let e = setup::delete_item(&w.p, SetupKind::Element, &w.earth, true).unwrap_err();
    assert!(e.to_string().contains("shared ability \"Study\""), "{e}");
}

#[test]
fn an_imported_rule_set_keeps_the_projects_own_shared_abilities() {
    use setup::ruleset::{self, ImportOptions};
    let w = World::new();
    linked::save(&w.p, &shared(2)).unwrap();
    let id = w.card(
        &w.unit,
        "Scholar",
        json!({"health": 1, "abilities": [copy("x", 2)]}),
    );
    let mut snap = setup::snapshot(w.p.db()).unwrap();
    snap.rules.shared_abilities.clear();
    let file = ruleset::build(&snap, "Other");
    ruleset::import(
        &w.p,
        &file,
        ImportOptions {
            replace_rules: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        setup::get_rules(w.p.db()).unwrap().shared_abilities.len(),
        1
    );
    assert!(abilities(&w, &id)[0].link.is_some());
}
