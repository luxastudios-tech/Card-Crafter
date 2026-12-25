//! Template families: variations follow their base's changes, keep their own,
//! and cards move only when the creator says so.

use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardQuery};
use cardforge_core::setup::families::{self, ClashKind};
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, demo, templates, ItemInput};
use serde_json::{json, Value};

fn project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Families", "").unwrap();
    demo::add(&p).unwrap();
    (d, p)
}

fn template(p: &Project, name: &str) -> SetupItem {
    let all = setup::snapshot(p.db()).unwrap().templates;
    all.into_iter().find(|t| t.name == name).unwrap()
}

fn save(p: &Project, t: &SetupItem, data: Value) {
    let input = ItemInput {
        id: Some(t.id.clone()),
        name: t.name.clone(),
        data,
    };
    setup::save_item(p, SetupKind::Template, input).unwrap();
}

/// Change one setting of a layer (`font.size` looks into the font).
fn with(data: &Value, layer: &str, path: &str, v: Value) -> Value {
    let mut out = data.clone();
    let list = out["components"].as_array_mut().unwrap();
    let c = list.iter_mut().find(|c| c["id"] == layer).unwrap();
    *c.pointer_mut(&format!("/{}", path.replace('.', "/")))
        .unwrap() = v;
    out
}

fn layer(data: &Value, id: &str) -> Value {
    let list = data["components"].as_array().unwrap();
    list.iter().find(|c| c["id"] == id).cloned().unwrap()
}

#[test]
fn a_change_to_the_base_reaches_its_variations() {
    let (_d, p) = project();
    let base = template(&p, "Unit frame");
    let own = with(&base.data, "name", "font.size", json!(30.0));
    let v = families::create(&p, &base.id, None, "Boss frame", own).unwrap();
    assert!(families::preview(p.db(), &base.id).unwrap().is_empty());

    // A card drawn with the variation.
    let card = cards::list(p.db(), &CardQuery::default())
        .unwrap()
        .remove(0);
    cards::save(
        &p,
        cards::CardInput {
            id: Some(card.id.clone()),
            card_type_id: card.card_type_id.clone(),
            name: card.name.clone(),
            values: card.values.clone(),
            parked: None,
            template_id: Some(Some(v.id.clone())),
            layout: None,
        },
    )
    .unwrap();

    // The variation also has a change that is not published.
    let draft = with(&v.data, "name", "x", json!(77.0));
    save(&p, &v, draft);

    // Saving the base changes nothing for others until it is published.
    let new = with(&base.data, "name", "font.weight", json!(900));
    let new = with(&new, "name", "font.size", json!(50.0));
    let new = with(&new, "name", "y", json!(5.0));
    save(&p, &base, new);
    assert!(families::preview(p.db(), &base.id).unwrap().is_empty());
    templates::publish(&p, &base.id, "").unwrap();

    let updates = families::preview(p.db(), &base.id).unwrap();
    assert_eq!(updates.len(), 1);
    let u = &updates[0];
    assert_eq!((u.from_version, u.to_version, u.has_draft), (1, 2, true));
    assert_eq!(u.clashes.len(), 1);
    assert_eq!(u.clashes[0].kind, ClashKind::Changed);
    assert_eq!(u.clashes[0].settings, ["font.size"]);

    let before = p.db().undo_state().unwrap();
    assert!(before.undo.is_none());
    let done = p
        .db()
        .record("Update template variations", "templates", || {
            families::update(&p, &base.id, None)
        })
        .unwrap();
    assert_eq!(done, std::slice::from_ref(&v.id));
    let published = templates::get_version(p.db(), &v.id, 2).unwrap();
    assert_eq!(published.note, "From Unit frame version 2");
    let name = layer(&published.data, "name");
    assert_eq!(name["font"]["size"], json!(30.0), "its own");
    assert_eq!(name["font"]["weight"], json!(900), "the base's");
    assert_eq!(name["y"], json!(5.0));
    assert_eq!(published.data, u.after);
    // The unpublished change got the update too and is still unpublished.
    let draft = layer(&template(&p, "Boss frame").data, "name");
    assert_eq!((&draft["x"], &draft["y"]), (&json!(77.0), &json!(5.0)));
    let info = setup::snapshot(p.db()).unwrap().template_info;
    let info = info.iter().find(|i| i.id == v.id).unwrap();
    assert!(info.has_draft_changes);
    // The card waits for "Review update".
    assert_eq!((info.card_count, info.outdated_count), (1, 1));
    assert!(families::preview(p.db(), &base.id).unwrap().is_empty());

    // Undo takes back the link's version too, so the update is offered again.
    p.db().undo(false).unwrap();
    let again = families::preview(p.db(), &base.id).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].after, u.after);
    p.db().undo(true).unwrap();
    assert!(families::preview(p.db(), &base.id).unwrap().is_empty());
}

#[test]
fn families_have_one_level_and_links_can_change() {
    let (_d, p) = project();
    let (a, b) = (template(&p, "Unit frame"), template(&p, "Spell frame"));
    let v = families::create(&p, &a.id, None, "One", a.data.clone()).unwrap();
    assert!(families::create(&p, &v.id, None, "Two", v.data.clone()).is_err());
    assert!(families::follow(&p, &a.id, Some(&b.id)).is_err());
    assert!(families::follow(&p, &a.id, Some(&a.id)).is_err());
    // A name that is taken leaves nothing behind.
    assert!(families::create(&p, &a.id, None, "Spell frame", a.data.clone()).is_err());
    assert_eq!(families::list(p.db()).unwrap().len(), 1);

    // An existing template keeps its look when it starts to follow.
    families::follow(&p, &b.id, Some(&a.id)).unwrap();
    assert_eq!(template(&p, "Spell frame").data, b.data);
    let changed = with(&a.data, "name", "x", json!(3.0));
    save(&p, &a, changed);
    templates::publish(&p, &a.id, "").unwrap();
    assert_eq!(families::preview(p.db(), &a.id).unwrap().len(), 2);
    // One at a time; asking twice is refused.
    families::update(&p, &a.id, Some(std::slice::from_ref(&v.id))).unwrap();
    assert!(families::update(&p, &a.id, Some(std::slice::from_ref(&v.id))).is_err());

    // A copy of a variation that is behind is behind as well.
    let copy = families::create(&p, &a.id, Some(&b.id), "Copy", b.data.clone()).unwrap();
    let links = families::list(p.db()).unwrap();
    let of = |id: &str| links.iter().find(|l| l.template_id == id).unwrap().clone();
    assert_eq!(of(&copy.id).base_version, 1);
    assert_eq!(of(&v.id).base_version, 2);
    assert_eq!(
        families::base_of(p.db(), &copy.id)
            .unwrap()
            .unwrap()
            .version,
        1
    );

    families::follow(&p, &copy.id, None).unwrap();
    assert!(families::base_of(p.db(), &copy.id).unwrap().is_none());
    // Without its base a variation is a template like any other.
    setup::delete_item(&p, SetupKind::Template, &copy.id, true).unwrap();
    families::follow(&p, &b.id, None).unwrap();
    assert_eq!(families::list(p.db()).unwrap().len(), 1);
}
