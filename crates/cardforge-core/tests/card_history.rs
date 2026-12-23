//! Earlier states of a card: kept whatever changed it, compared and put back.

use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::demo;
use cardforge_core::setup::history;
use cardforge_core::setup::model::*;
use cardforge_core::setup::studio::{self, FindReplace};
use serde_json::json;

fn project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "History", "").unwrap();
    demo::add(&p).unwrap();
    (d, p)
}

fn scout(p: &Project) -> Card {
    cards::list(p.db(), &CardQuery::default())
        .unwrap()
        .into_iter()
        .find(|c| c.name == "Ember Scout")
        .unwrap()
}

/// The card's last save, moved back in time: times are whole seconds, and
/// saves of the same second count as one.
fn age(p: &Project, id: &str, at: &str) {
    p.db()
        .conn()
        .execute("UPDATE cards SET updated_at = ?2 WHERE id = ?1", [id, at])
        .unwrap();
}

fn save(p: &Project, c: &Card, name: &str, attack: i64) -> Card {
    let mut values = c.values.clone();
    values.insert("attack".into(), json!(attack));
    cards::save(
        p,
        CardInput {
            id: Some(c.id.clone()),
            card_type_id: c.card_type_id.clone(),
            name: name.into(),
            values,
            parked: None,
            template_id: Some(c.template_id.clone()),
            layout: Some(c.layout.clone()),
        },
    )
    .unwrap()
}

#[test]
fn every_change_is_kept_whatever_made_it() {
    let (_d, p) = project();
    let c = scout(&p);
    assert!(history::list(p.db(), &c.id).unwrap().is_empty());

    age(&p, &c.id, "2026-01-01T00:00:00Z");
    save(&p, &c, "First", 5);
    age(&p, &c.id, "2026-01-02T00:00:00Z");
    // Saving without a change adds nothing.
    save(&p, &c, "First", 5);
    age(&p, &c.id, "2026-01-02T00:00:00Z");
    assert_eq!(history::list(p.db(), &c.id).unwrap().len(), 1);
    // Another way of changing cards.
    let q = FindReplace {
        find: "First".into(),
        replace: "Second".into(),
        match_case: true,
        whole_words: false,
        names: true,
        ids: vec![],
    };
    // A preview takes everything back, the history too.
    studio::find_replace(&p, &q, None, false).unwrap();
    assert_eq!(history::list(p.db(), &c.id).unwrap().len(), 1);
    studio::find_replace(&p, &q, None, true).unwrap();
    // Trash and notes are not changes to the card.
    cards::trash(&p, std::slice::from_ref(&c.id)).unwrap();
    cards::restore(&p, std::slice::from_ref(&c.id)).unwrap();

    let list = history::list(p.db(), &c.id).unwrap();
    let seen: Vec<_> = list
        .iter()
        .map(|s| (s.card.name.as_str(), s.saved_at.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            ("First", "2026-01-02T00:00:00Z"),
            (c.name.as_str(), "2026-01-01T00:00:00Z")
        ]
    );
    assert_eq!(list[1].card.values, c.values);
    // Other cards have none, and a card deleted for good takes its own along.
    let conn = p.db().conn();
    let n = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(n("SELECT count(*) FROM card_history"), 2);
    drop(conn);
    cards::trash(&p, std::slice::from_ref(&c.id)).unwrap();
    cards::delete_forever(&p, std::slice::from_ref(&c.id), true).unwrap();
    assert!(history::list(p.db(), &c.id).unwrap().is_empty());
}

#[test]
fn a_state_can_be_named_and_put_back() {
    let (_d, p) = project();
    let c = scout(&p);
    age(&p, &c.id, "2026-01-01T00:00:00Z");
    save(&p, &c, "Changed", 9);
    age(&p, &c.id, "2026-01-02T00:00:00Z");
    let first = history::list(p.db(), &c.id).unwrap()[0].clone();
    history::set_note(&p, &c.id, first.id, " Before the buff ").unwrap();
    assert!(history::set_note(&p, "someone else", first.id, "x").is_err());
    assert!(history::set_note(&p, &c.id, first.id, &"x".repeat(201)).is_err());

    let back = history::restore(&p, &c.id, first.id).unwrap();
    assert_eq!(
        (&back.name, &back.values, back.template_version),
        (&c.name, &c.values, c.template_version)
    );
    // What it was before going back is kept, and can be put back as well.
    let list = history::list(p.db(), &c.id).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].card.name, "Changed");
    assert_eq!(list[1].note, "Before the buff");
    age(&p, &c.id, "2026-01-03T00:00:00Z");
    let again = history::restore(&p, &c.id, list[0].id).unwrap();
    assert_eq!(again.values["attack"], 9);
    assert!(history::restore(&p, &c.id, 9999).is_err());
}

#[test]
fn only_the_newest_states_and_named_ones_stay() {
    let (_d, p) = project();
    let c = scout(&p);
    for i in 0..130 {
        age(
            &p,
            &c.id,
            &format!("2026-01-01T00:{:02}:{:02}Z", i / 60, i % 60),
        );
        save(&p, &c, &format!("Save {i}"), i % 90);
        if i == 3 {
            let s = &history::list(p.db(), &c.id).unwrap()[0];
            history::set_note(&p, &c.id, s.id, "keep me").unwrap();
        }
    }
    let list = history::list(p.db(), &c.id).unwrap();
    assert_eq!(list.len(), 101);
    assert_eq!(list[0].card.name, "Save 128");
    assert_eq!(list.last().unwrap().card.name, "Save 2");
}
