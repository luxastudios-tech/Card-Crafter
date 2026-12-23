//! The dashboard's checks: what the editors would refuse, it lists.

use cardforge_core::assets::{self, AssetKind};
use cardforge_core::decks;
use cardforge_core::project::Project;
use cardforge_core::setup::{self, demo, health, refs::State};

#[test]
fn a_fresh_demo_game_has_nothing_to_fix() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Healthy", "").unwrap();
    assert_eq!(health::check(&p).unwrap(), Default::default());
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    assert_eq!(health::check(&p).unwrap(), Default::default());
}

#[test]
fn cards_decks_and_files_with_trouble_are_listed_with_the_reason() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Trouble", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();

    // A larger smallest deck breaks every deck made for the old one.
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.deck.min_size = 90;
    rules.deck.max_size = None;
    setup::save_rules(&p, &rules).unwrap();

    // A card without a value its type asks for.
    let card = {
        let state = State::load(&p.db().conn()).unwrap();
        let (item, ty) = state
            .card_types
            .iter()
            .find(|(_, t)| t.fields.iter().any(|f| f.required))
            .unwrap();
        let field = ty.fields.iter().find(|f| f.required).unwrap();
        let c = state
            .cards
            .iter()
            .find(|c| c.card_type_id == item.id && c.values.contains_key(&field.id))
            .unwrap();
        let mut values = c.values.clone();
        values.remove(&field.id);
        p.db()
            .conn()
            .execute(
                "UPDATE cards SET data = ?1 WHERE id = ?2",
                (serde_json::to_string(&values).unwrap(), &c.id),
            )
            .unwrap();
        c.clone()
    };

    // Artwork whose file is gone.
    let art = d.path().join("art.svg");
    std::fs::write(
        &art,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#,
    )
    .unwrap();
    assets::import(&p, &art, AssetKind::Artwork, Default::default()).unwrap();
    let file = assets::list(&p).unwrap()[0].relative_path.clone();
    std::fs::remove_file(p.root().join(&file)).unwrap();

    let h = health::check(&p).unwrap();
    assert_eq!(h.cards.len(), 1, "{:?}", h.cards);
    assert_eq!(h.cards[0].id, card.id);
    assert!(h.cards[0].problems[0].contains("is required"));
    assert_eq!(h.decks.len(), decks::list(p.db()).unwrap().len());
    assert!(h.decks[0].problems[0].contains("90"), "{:?}", h.decks[0]);
    assert_eq!(h.missing_files, [file]);

    // A card in the trash is no longer anyone's trouble.
    setup::cards::trash(&p, &[card.id]).unwrap();
    assert!(health::check(&p).unwrap().cards.is_empty());
}
