//! Named checkpoints: what they keep, what they say changed, and putting
//! chosen cards back.

use cardforge_core::error::CoreError;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::model::*;
use cardforge_core::setup::{self, checkpoints, demo, history, ItemInput};
use serde_json::json;

fn project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Checkpoints", "").unwrap();
    demo::add(&p).unwrap();
    // Saves within one second count as one in a card's history.
    p.db()
        .conn()
        .execute("UPDATE cards SET updated_at = '2026-01-01T00:00:00Z'", [])
        .unwrap();
    (d, p)
}

fn library(p: &Project) -> Vec<Card> {
    cards::list(p.db(), &CardQuery::default()).unwrap()
}

fn named(p: &Project, name: &str) -> Card {
    library(p).into_iter().find(|c| c.name == name).unwrap()
}

fn input(c: &Card) -> CardInput {
    CardInput {
        id: Some(c.id.clone()),
        card_type_id: c.card_type_id.clone(),
        name: c.name.clone(),
        values: c.values.clone(),
        parked: None,
        template_id: Some(c.template_id.clone()),
        layout: Some(c.layout.clone()),
    }
}

/// Everything about a card but when it was saved and whether it is demo
/// content (a changed demo card is the creator's).
fn same(a: &Card, b: &Card) {
    assert_eq!(
        (&a.id, &a.name, &a.card_type_id, &a.values, &a.parked),
        (&b.id, &b.name, &b.card_type_id, &b.values, &b.parked)
    );
    assert_eq!(
        (&a.template_id, a.template_version, &a.layout, &a.created_at),
        (&b.template_id, b.template_version, &b.layout, &b.created_at)
    );
}

fn states(p: &Project) -> i64 {
    p.db()
        .conn()
        .query_row("SELECT count(*) FROM checkpoint_states", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn says_what_changed_and_puts_back_only_the_chosen_cards() {
    let (_d, p) = project();
    let all = library(&p).len();
    let point = checkpoints::create(&p, "  Before the Fire rework ").unwrap();
    assert_eq!(point.name, "Before the Fire rework");
    assert_eq!(point.cards, all);
    let same_now = checkpoints::compare(&p, point.id).unwrap();
    assert_eq!(same_now.unchanged, all);
    assert!(same_now.changed.is_empty() && same_now.gone.is_empty() && same_now.added.is_empty());

    let scout = named(&p, "Ember Scout");
    let fireball = named(&p, "Fireball");
    let kindle = named(&p, "Kindle");
    let golem = named(&p, "Iron Golem");
    for (c, name) in [(&scout, "Ember Captain"), (&fireball, "Fire Storm")] {
        let mut i = input(c);
        i.name = name.into();
        cards::save(&p, i).unwrap();
    }
    cards::trash(&p, &[kindle.id.clone(), golem.id.clone()]).unwrap();
    cards::delete_forever(&p, std::slice::from_ref(&golem.id), true).unwrap();
    let mut fresh = input(&scout);
    fresh.id = None;
    fresh.name = "New Card".into();
    cards::save(&p, fresh).unwrap();

    let c = checkpoints::compare(&p, point.id).unwrap();
    let changed: Vec<_> = c
        .changed
        .iter()
        .map(|x| (x.before.name.as_str(), x.now.name.as_str()))
        .collect();
    assert_eq!(
        changed,
        [("Ember Scout", "Ember Captain"), ("Fireball", "Fire Storm")]
    );
    let gone: Vec<_> = c
        .gone
        .iter()
        .map(|x| (x.before.name.as_str(), x.in_trash))
        .collect();
    assert_eq!(gone, [("Iron Golem", false), ("Kindle", true)]);
    assert_eq!(c.added.len(), 1);
    assert_eq!(c.unchanged, all - 4);

    // Only the chosen ones go back; the card deleted for good returns whole.
    let r = checkpoints::restore(
        &p,
        point.id,
        &[scout.id.clone(), kindle.id.clone(), golem.id.clone()],
    )
    .unwrap();
    assert_eq!(r.restored.len(), 3);
    assert!(r.failed.is_empty());
    same(&named(&p, "Ember Scout"), &scout);
    same(&named(&p, "Kindle"), &kindle);
    same(&named(&p, "Iron Golem"), &golem);
    assert_eq!(named(&p, "Fire Storm").id, fireball.id);
    named(&p, "New Card");
    // What the card was before going back is in its history.
    assert!(history::list(p.db(), &scout.id)
        .unwrap()
        .iter()
        .any(|s| s.card.name == "Ember Scout"));

    let c = checkpoints::compare(&p, point.id).unwrap();
    assert_eq!((c.changed.len(), c.gone.len(), c.added.len()), (1, 0, 1));
}

#[test]
fn a_card_that_can_not_go_back_is_left_alone_and_the_rest_still_go() {
    let (_d, p) = project();
    // A card of a type of its own, and a normal one.
    let kind = setup::save_item(
        &p,
        SetupKind::CardType,
        ItemInput {
            id: None,
            name: "Relic".into(),
            data: json!({ "fields": [] }),
        },
    )
    .unwrap();
    let relic = cards::save(
        &p,
        CardInput {
            id: None,
            card_type_id: kind.id.clone(),
            name: "Old Relic".into(),
            values: Default::default(),
            parked: None,
            template_id: None,
            layout: None,
        },
    )
    .unwrap();
    let scout = named(&p, "Ember Scout");
    let point = checkpoints::create(&p, "With relics").unwrap();
    cards::trash(&p, &[relic.id.clone(), scout.id.clone()]).unwrap();
    cards::delete_forever(&p, std::slice::from_ref(&relic.id), true).unwrap();
    setup::delete_item(&p, SetupKind::CardType, &kind.id, true).unwrap();

    let r = checkpoints::restore(&p, point.id, &[relic.id.clone(), scout.id.clone()]).unwrap();
    assert_eq!(r.restored, std::slice::from_ref(&scout.id));
    assert_eq!(r.failed[0].name, "Old Relic");
    assert!(r.failed[0].problems[0].contains("card type"));
    same(&named(&p, "Ember Scout"), &scout);
    assert!(library(&p).iter().all(|c| c.id != relic.id));
}

#[test]
fn values_kept_aside_come_back_even_after_they_were_discarded() {
    let (_d, p) = project();
    let scout = named(&p, "Ember Scout");
    let spell = named(&p, "Fireball").card_type_id;
    // Changing the type keeps values without a home aside.
    let mut i = input(&scout);
    i.card_type_id = spell;
    i.values.retain(|k, _| k == "element" || k == "rarity");
    i.values = named(&p, "Fireball").values;
    let turned = cards::save(&p, i).unwrap();
    assert!(!turned.parked.is_empty());
    let point = checkpoints::create(&p, "As a spell").unwrap();
    let mut i = input(&turned);
    i.parked = Some(Default::default());
    assert!(cards::save(&p, i).unwrap().parked.is_empty());
    checkpoints::restore(&p, point.id, std::slice::from_ref(&scout.id)).unwrap();
    assert_eq!(named(&p, "Ember Scout").parked, turned.parked);
}

#[test]
fn a_second_checkpoint_stores_only_what_changed_and_deleting_cleans_up() {
    let (_d, p) = project();
    let first = checkpoints::create(&p, "One").unwrap();
    let base = states(&p);
    let mut i = input(&named(&p, "Ember Scout"));
    i.name = "Other".into();
    cards::save(&p, i).unwrap();
    let second = checkpoints::create(&p, "Two").unwrap();
    assert_eq!(states(&p), base + 1);
    checkpoints::rename(&p, second.id, "Second").unwrap();
    let names: Vec<_> = checkpoints::list(p.db())
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["Second", "One"]);

    assert!(matches!(
        checkpoints::delete(&p, first.id, false),
        Err(CoreError::Cancelled(_))
    ));
    checkpoints::delete(&p, first.id, true).unwrap();
    assert_eq!(states(&p), base);
    assert_eq!(
        checkpoints::compare(&p, second.id).unwrap().changed.len(),
        0
    );
    checkpoints::delete(&p, second.id, true).unwrap();
    assert_eq!(states(&p), 0);

    assert!(checkpoints::create(&p, "  ").is_err());
    assert!(checkpoints::create(&p, &"x".repeat(121)).is_err());
    assert!(matches!(
        checkpoints::compare(&p, second.id),
        Err(CoreError::NotFound(_))
    ));
}
