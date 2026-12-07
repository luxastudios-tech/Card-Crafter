//! Saved decks: storage, checking against the game's deck rules, deck files
//! and demo decks.

use cardforge_core::decks::{self, DeckEntry, DeckFile, DeckFileEntry, DeckInput, ProblemKind};
use cardforge_core::project::Project;
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, cards, demo};
use cardforge_core::CoreError;

const FIRE: &str = "cf0de003-0000-4000-8000-000000000001";
const WATER: &str = "cf0de003-0000-4000-8000-000000000002";
const RARE: &str = "cf0de001-0000-4000-8000-000000000003";
const UNIT: &str = "cf0de006-0000-4000-8000-000000000001";
const SPELL: &str = "cf0de006-0000-4000-8000-000000000002";
const FIRE_DECK: &str = "cf0de00c-0000-4000-8000-000000000001";

fn demo_project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Deck Test", "").unwrap();
    demo::add(&p).unwrap();
    (d, p)
}

fn card_id(p: &Project, name: &str) -> String {
    let state = State::load(&p.db().conn()).unwrap();
    state
        .cards
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no card {name}"))
        .id
        .clone()
}

fn entry(id: &str, count: u32) -> DeckEntry {
    DeckEntry {
        card_id: id.into(),
        count,
    }
}

fn input(name: &str, cards: Vec<DeckEntry>) -> DeckInput {
    DeckInput {
        id: None,
        name: name.into(),
        description: String::new(),
        cards,
    }
}

fn set_deck_rules(p: &Project, f: impl FnOnce(&mut DeckRules)) {
    let mut r = setup::get_rules(p.db()).unwrap();
    f(&mut r.deck);
    setup::save_rules(p, &r).unwrap();
}

fn kinds(p: &Project, cards: &[DeckEntry]) -> Vec<ProblemKind> {
    let state = State::load(&p.db().conn()).unwrap();
    decks::check(&state, cards)
        .problems
        .into_iter()
        .map(|x| x.kind)
        .collect()
}

#[test]
fn decks_are_saved_renamed_duplicated_and_deleted() {
    let (_d, p) = demo_project();
    let scout = card_id(&p, "Ember Scout");
    let imp = card_id(&p, "Flame Imp");
    // Repeated entries merge and zero counts are dropped.
    let d = decks::save(
        &p,
        input(
            "  Burn  ",
            vec![entry(&scout, 2), entry(&imp, 0), entry(&scout, 1)],
        ),
    )
    .unwrap();
    assert_eq!(d.name, "Burn");
    assert_eq!(d.cards, vec![entry(&scout, 3)]);
    assert!(!d.is_demo);
    assert_eq!(d.card_ids().len(), 3);

    // Names are unique, ignoring case.
    assert!(matches!(
        decks::save(&p, input("burn", vec![])),
        Err(CoreError::AlreadyExists(_))
    ));
    assert!(decks::save(&p, input("", vec![])).is_err());
    assert!(decks::save(&p, input("Bad", vec![entry("not-a-uuid", 1)])).is_err());
    assert!(decks::save(&p, input("Too many", vec![entry(&scout, 100)])).is_err());

    // Update keeps the id.
    let mut up = input("Burn", vec![entry(&scout, 3), entry(&imp, 2)]);
    up.id = Some(d.id.clone());
    let d2 = decks::save(&p, up).unwrap();
    assert_eq!((d2.id.as_str(), d2.size()), (d.id.as_str(), 5));

    let r = decks::rename(&p, &d.id, "Hot Hot").unwrap();
    assert_eq!(r.name, "Hot Hot");
    let c1 = decks::duplicate(&p, &d.id).unwrap();
    let c2 = decks::duplicate(&p, &c1.id).unwrap();
    assert_eq!(
        (c1.name.as_str(), c2.name.as_str()),
        ("Hot Hot (copy)", "Hot Hot (copy 2)")
    );
    assert_eq!(c1.cards, r.cards);

    assert!(decks::delete(&p, &c1.id, false).is_err());
    decks::delete(&p, &c1.id, true).unwrap();
    assert!(matches!(
        decks::get(p.db(), &c1.id),
        Err(CoreError::NotFound(_))
    ));
    let names: Vec<String> = decks::list(p.db())
        .unwrap()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(names, vec!["Hot Hot", "Hot Hot (copy 2)"]);
}

#[test]
fn decks_survive_reopening() {
    let d = tempfile::tempdir().unwrap();
    let (root, id) = {
        let p = Project::create(d.path(), "Reopen", "").unwrap();
        demo::add(&p).unwrap();
        let scout = card_id(&p, "Ember Scout");
        (
            p.root().to_path_buf(),
            decks::save(&p, input("Kept", vec![entry(&scout, 2)]))
                .unwrap()
                .id,
        )
    };
    let p = Project::open(&root, Default::default()).unwrap();
    assert_eq!(decks::get(p.db(), &id).unwrap().size(), 2);
}

#[test]
fn demo_decks_are_valid_under_the_demo_rules() {
    let (_d, p) = demo_project();
    assert_eq!(decks::add_demo(&p).unwrap(), 5);
    assert_eq!(decks::add_demo(&p).unwrap(), 0, "adding twice adds nothing");
    let all = decks::list(p.db()).unwrap();
    assert_eq!(all.len(), 5);
    for d in &all {
        assert!(d.is_demo);
        let report = decks::check_deck(&p, &d.id).unwrap();
        assert!(report.valid, "{}: {:?}", d.name, report.problems);
        assert_eq!(report.size, 15);
    }
    let fire = decks::check_deck(&p, FIRE_DECK).unwrap();
    assert_eq!(fire.elements, vec![FIRE.to_string()]);

    // Editing a demo deck makes it the user's own, so removing the demo keeps it.
    let water = all.iter().find(|d| d.name == "Water demo deck").unwrap();
    decks::rename(&p, &water.id, "My water deck").unwrap();
    assert_eq!(decks::remove_demo(&p).unwrap(), 4);
    let left = decks::list(p.db()).unwrap();
    assert_eq!(left.len(), 1);
    assert!(!left[0].is_demo);
}

#[test]
fn demo_decks_skip_cards_the_project_lacks() {
    let (_d, p) = demo_project();
    let scout = card_id(&p, "Ember Scout");
    cards::trash(&p, std::slice::from_ref(&scout)).unwrap();
    decks::add_demo(&p).unwrap();
    let fire = decks::get(p.db(), FIRE_DECK).unwrap();
    assert!(!fire.cards.iter().any(|e| e.card_id == scout));
    assert_eq!(fire.size(), 12);
}

#[test]
fn size_and_copy_limits_are_checked() {
    let (_d, p) = demo_project();
    let scout = card_id(&p, "Ember Scout");
    let pyra = card_id(&p, "Pyra, the Undying Flame");
    // Demo rules: 15 to 40 cards, 3 copies, Rare at most 2.
    assert_eq!(kinds(&p, &[entry(&scout, 3)]), vec![ProblemKind::TooFew]);
    let state = State::load(&p.db().conn()).unwrap();
    let r = decks::check(&state, &[entry(&scout, 4), entry(&pyra, 3)]);
    let copies: Vec<_> = r
        .problems
        .iter()
        .filter(|x| x.kind == ProblemKind::Copies)
        .collect();
    assert_eq!(copies.len(), 2);
    assert!(copies
        .iter()
        .any(|x| x.card_ids == vec![pyra.clone()] && x.message.contains("at most 2")));
    assert!(copies
        .iter()
        .any(|x| x.card_ids == vec![scout.clone()] && x.message.contains("at most 3")));

    set_deck_rules(&p, |d| {
        d.min_size = 0;
        d.max_size = Some(5);
    });
    assert_eq!(
        kinds(
            &p,
            &[
                entry(&scout, 3),
                entry(&pyra, 2),
                entry(&card_id(&p, "Flame Imp"), 1)
            ]
        ),
        vec![ProblemKind::TooMany]
    );

    // A card type limit beats the rarity limit.
    let state = State::load(&p.db().conn()).unwrap();
    let (item, mut data) = state
        .card_types
        .iter()
        .find(|(i, _)| i.id == UNIT)
        .cloned()
        .unwrap();
    data.restrictions.max_copies_per_deck = Some(1);
    setup::save_item(
        &p,
        SetupKind::CardType,
        setup::ItemInput {
            id: Some(item.id),
            name: item.name,
            data: serde_json::to_value(data).unwrap(),
        },
    )
    .unwrap();
    assert_eq!(kinds(&p, &[entry(&pyra, 2)]), vec![ProblemKind::Copies]);
}

#[test]
fn missing_cards_are_reported() {
    let (_d, p) = demo_project();
    set_deck_rules(&p, |d| d.min_size = 0);
    let scout = card_id(&p, "Ember Scout");
    let d = decks::save(&p, input("Gone", vec![entry(&scout, 2)])).unwrap();
    cards::trash(&p, std::slice::from_ref(&scout)).unwrap();
    let r = decks::check_deck(&p, &d.id).unwrap();
    assert!(!r.valid);
    assert_eq!(r.problems[0].kind, ProblemKind::MissingCard);
    assert_eq!(r.problems[0].card_ids, vec![scout]);
}

#[test]
fn element_rules_are_checked() {
    let (_d, p) = demo_project();
    let scout = card_id(&p, "Ember Scout");
    let water = {
        let state = State::load(&p.db().conn()).unwrap();
        let ty = &state
            .card_types
            .iter()
            .find(|(i, _)| i.id == UNIT)
            .unwrap()
            .1;
        state
            .cards
            .iter()
            .find(|c| c.card_type_id == UNIT && cards_with_element(c, ty, WATER))
            .unwrap()
            .id
            .clone()
    };
    set_deck_rules(&p, |d| {
        d.min_size = 0;
        d.allowed_elements = vec![FIRE.into()];
    });
    assert!(kinds(&p, &[entry(&scout, 1)]).is_empty());
    assert_eq!(
        kinds(&p, &[entry(&scout, 1), entry(&water, 1)]),
        vec![ProblemKind::Element]
    );

    set_deck_rules(&p, |d| {
        d.allowed_elements = vec![];
        d.max_elements = Some(1);
    });
    assert_eq!(
        kinds(&p, &[entry(&scout, 1), entry(&water, 1)]),
        vec![ProblemKind::ElementCount]
    );
    // An element in the allowed list cannot be deleted while the rules use it.
    set_deck_rules(&p, |d| d.allowed_elements = vec![WATER.into()]);
    let usages = setup::usages(p.db(), SetupKind::Element, WATER).unwrap();
    assert!(
        usages
            .iter()
            .any(|u| u.blocking && u.detail.contains("allowed in decks")),
        "{usages:?}"
    );
}

fn cards_with_element(c: &Card, _ty: &CardTypeData, element: &str) -> bool {
    serde_json::to_string(&c.values).unwrap().contains(element)
}

#[test]
fn custom_rules_count_matching_cards() {
    let (_d, p) = demo_project();
    let scout = card_id(&p, "Ember Scout");
    let bolt = card_id(&p, "Searing Bolt");
    let fireball = card_id(&p, "Fireball");
    set_deck_rules(&p, |d| {
        d.min_size = 0;
        d.custom = vec![
            DeckRule {
                name: "Spells".into(),
                filter: DeckCardFilter {
                    card_type_id: Some(SPELL.into()),
                    ..Default::default()
                },
                min: None,
                max: Some(3),
            },
            DeckRule {
                name: "Rares".into(),
                filter: DeckCardFilter {
                    rarity_id: Some(RARE.into()),
                    ..Default::default()
                },
                min: Some(1),
                max: None,
            },
        ];
    });
    let state = State::load(&p.db().conn()).unwrap();
    let r = decks::check(
        &state,
        &[entry(&scout, 3), entry(&bolt, 2), entry(&fireball, 2)],
    );
    assert_eq!(
        r.rules
            .iter()
            .map(|x| (x.name.as_str(), x.count))
            .collect::<Vec<_>>(),
        vec![("Spells", 4), ("Rares", 0)]
    );
    assert_eq!(r.problems.len(), 2);
    let spells = r
        .problems
        .iter()
        .find(|x| x.message.starts_with("Spells"))
        .unwrap();
    assert_eq!(spells.card_ids, vec![bolt.clone(), fireball.clone()]);
    let pyra = card_id(&p, "Pyra, the Undying Flame");
    assert!(decks::check(&state, &[entry(&bolt, 2), entry(&pyra, 1)]).valid);
}

#[test]
fn deck_rules_are_validated() {
    let (_d, p) = demo_project();
    let mut r = setup::get_rules(p.db()).unwrap();
    r.deck.custom = vec![DeckRule {
        name: "No limits".into(),
        filter: DeckCardFilter::default(),
        min: None,
        max: None,
    }];
    assert!(setup::save_rules(&p, &r).is_err());
    r.deck.custom = vec![DeckRule {
        name: "Backwards".into(),
        filter: DeckCardFilter::default(),
        min: Some(3),
        max: Some(1),
    }];
    assert!(setup::save_rules(&p, &r).is_err());
    r.deck.custom = vec![DeckRule {
        name: "Bad id".into(),
        filter: DeckCardFilter {
            element_id: Some("nope".into()),
            ..Default::default()
        },
        min: Some(1),
        max: None,
    }];
    assert!(setup::save_rules(&p, &r).is_err());
    r.deck.custom = vec![];
    r.deck.allowed_elements = vec!["nope".into()];
    assert!(setup::save_rules(&p, &r).is_err());
    // Rules may not name an element that does not exist.
    r.deck.allowed_elements = vec!["cf0de003-0000-4000-8000-0000000000ff".into()];
    assert!(setup::save_rules(&p, &r)
        .unwrap_err()
        .to_string()
        .contains("allowed in decks"));
    r.deck.allowed_elements = vec![FIRE.into()];
    setup::save_rules(&p, &r).unwrap();
}

#[test]
fn deck_files_round_trip_and_match_by_name() {
    let (_d, p) = demo_project();
    decks::add_demo(&p).unwrap();
    let file = decks::export(&p, FIRE_DECK).unwrap();
    assert_eq!(file.format, "cardforge-deck");
    assert!(file
        .cards
        .iter()
        .any(|e| e.name == "Pyra, the Undying Flame"));
    let json = serde_json::to_string(&file).unwrap();
    let back: DeckFile = serde_json::from_str(&json).unwrap();

    let imp = decks::import(&p, &back).unwrap();
    assert_eq!(imp.deck.name, "Fire demo deck (copy)");
    assert!(!imp.deck.is_demo);
    assert_eq!(imp.deck.cards, decks::get(p.db(), FIRE_DECK).unwrap().cards);
    assert!(imp.matched_by_name.is_empty() && imp.unmatched.is_empty());

    // Another project with other ids: cards are found by name.
    let file = DeckFile {
        format: "cardforge-deck".into(),
        format_version: 1,
        exported_with: String::new(),
        name: "Shared".into(),
        description: "from a friend".into(),
        cards: vec![
            DeckFileEntry {
                card_id: Some("00000000-0000-4000-8000-000000000001".into()),
                name: "ember scout".into(),
                count: 2,
            },
            DeckFileEntry {
                card_id: None,
                name: "Unknown Card".into(),
                count: 1,
            },
        ],
    };
    let imp = decks::import(&p, &file).unwrap();
    assert_eq!(imp.deck.cards, vec![entry(&card_id(&p, "Ember Scout"), 2)]);
    assert_eq!(imp.matched_by_name, vec!["ember scout"]);
    assert_eq!(imp.unmatched, vec!["Unknown Card"]);

    let mut bad = file.clone();
    bad.format = "something-else".into();
    assert!(decks::import(&p, &bad).is_err());
    let mut newer = file;
    newer.format_version = 99;
    assert!(decks::import(&p, &newer)
        .unwrap_err()
        .to_string()
        .contains("newer"));
}

#[test]
fn deleting_a_deck_is_audited() {
    let (_d, p) = demo_project();
    let d = decks::save(&p, input("Audit me", vec![])).unwrap();
    decks::delete(&p, &d.id, true).unwrap();
    let n: i64 = p
        .db()
        .conn()
        .query_row(
            "SELECT count(*) FROM audit_log WHERE action = 'deck.delete'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn deck_files_are_written_and_read() {
    let (d, p) = demo_project();
    decks::add_demo(&p).unwrap();
    let path = d.path().join("fire.cfdeck");
    decks::export_to(&p, FIRE_DECK, &path).unwrap();
    let f = decks::read_file(&path).unwrap();
    assert_eq!(f.name, "Fire demo deck");
    std::fs::write(&path, b"not json").unwrap();
    assert!(decks::read_file(&path).is_err());
}
