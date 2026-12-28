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

/// A project with the demo content and its own rules (40 to 75 cards and
/// a Legendary leader).
fn demo_rules_project() -> (tempfile::TempDir, Project) {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Deck Test", "").unwrap();
    demo::add(&p).unwrap();
    (d, p)
}

/// The demo cards with simple deck rules (15 to 40 cards, no leader), so
/// each check can be tried on its own.
fn demo_project() -> (tempfile::TempDir, Project) {
    let (d, p) = demo_rules_project();
    let mut r = setup::get_rules(p.db()).unwrap();
    r.deck.min_size = 15;
    r.deck.max_size = Some(40);
    r.deck.leader = None;
    setup::save_rules(&p, &r).unwrap();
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
        format_id: None,
        id: None,
        name: name.into(),
        description: String::new(),
        cards,
        leader_id: None,
        kind: Default::default(),
        secondary_id: None,
        prints: Default::default(),
    }
}

fn set_deck_rules(p: &Project, f: impl FnOnce(&mut DeckRules)) {
    let mut r = setup::get_rules(p.db()).unwrap();
    f(&mut r.deck);
    setup::save_rules(p, &r).unwrap();
}

fn kinds(p: &Project, cards: &[DeckEntry]) -> Vec<ProblemKind> {
    let state = State::load(&p.db().conn()).unwrap();
    decks::check(&state, cards, None)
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
    let (_d, p) = demo_rules_project();
    assert_eq!(decks::add_demo(&p).unwrap(), 10);
    assert_eq!(decks::add_demo(&p).unwrap(), 0, "adding twice adds nothing");
    let all = decks::list(p.db()).unwrap();
    assert_eq!(all.len(), 10);
    for d in &all {
        assert!(d.is_demo);
        assert!(d.leader_id.is_some(), "{} has a leader", d.name);
        let report = decks::check_deck(&p, &d.id).unwrap();
        assert!(report.valid, "{}: {:?}", d.name, report.problems);
        let big = ["Dawnstorm Crusade", "Veilborn Covenant"].contains(&d.name.as_str());
        assert_eq!(report.size, 75, "{}", d.name);
        // Every card fits the leader's elements. The artifact deck is
        // colorless: its cards name no element, and any land pays for them.
        let leader = report.leader.as_ref().unwrap();
        if d.name == "Artifact demo deck" {
            assert!(leader.elements.is_empty());
        } else {
            assert!(
                report.elements.iter().all(|e| leader.elements.contains(e)),
                "{}",
                d.name
            );
        }
        if big {
            assert!((2..=3).contains(&leader.elements.len()), "{}", d.name);
        }
    }
    let fire = decks::check_deck(&p, FIRE_DECK).unwrap();
    assert_eq!(fire.elements, vec![FIRE.to_string()]);
    // The leader rule really applies: a Water card in the Fire deck breaks it.
    let mut fire_deck = decks::get(p.db(), FIRE_DECK).unwrap();
    fire_deck.cards[0] = entry(&card_id(&p, "Brook Sprite"), 3);
    let state = State::load(&p.db().conn()).unwrap();
    let r = decks::check(&state, &fire_deck.cards, fire_deck.leader_id.as_deref());
    assert!(r
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::LeaderElement));

    // Editing a demo deck makes it the user's own, so removing the demo keeps it.
    let water = all.iter().find(|d| d.name == "Water demo deck").unwrap();
    decks::rename(&p, &water.id, "My water deck").unwrap();
    assert_eq!(decks::remove_demo(&p).unwrap(), 9);
    let left = decks::list(p.db()).unwrap();
    assert_eq!(left.len(), 1);
    assert!(!left[0].is_demo);
}

#[test]
fn demo_decks_skip_cards_the_project_lacks() {
    let (_d, p) = demo_rules_project();
    let scout = card_id(&p, "Ember Scout");
    cards::trash(&p, std::slice::from_ref(&scout)).unwrap();
    decks::add_demo(&p).unwrap();
    let fire = decks::get(p.db(), FIRE_DECK).unwrap();
    assert!(!fire.cards.iter().any(|e| e.card_id == scout));
    assert_eq!(fire.size(), 71);
}

#[test]
fn size_and_copy_limits_are_checked() {
    let (_d, p) = demo_project();
    let scout = card_id(&p, "Ember Scout");
    let pyra = card_id(&p, "Pyros, the Undying Flame");
    // Demo rules: 15 to 40 cards, 4 copies, Rare at most 2.
    assert_eq!(kinds(&p, &[entry(&scout, 3)]), vec![ProblemKind::TooFew]);
    let state = State::load(&p.db().conn()).unwrap();
    let r = decks::check(&state, &[entry(&scout, 5), entry(&pyra, 3)], None);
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
        .any(|x| x.card_ids == vec![scout.clone()] && x.message.contains("at most 4")));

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
                ..Default::default()
            },
            DeckRule {
                name: "Rares".into(),
                filter: DeckCardFilter {
                    rarity_id: Some(RARE.into()),
                    ..Default::default()
                },
                min: Some(1),
                max: None,
                ..Default::default()
            },
        ];
    });
    let state = State::load(&p.db().conn()).unwrap();
    let r = decks::check(
        &state,
        &[entry(&scout, 3), entry(&bolt, 2), entry(&fireball, 2)],
        None,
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
    let pyra = card_id(&p, "Pyros, the Undying Flame");
    assert!(decks::check(&state, &[entry(&bolt, 2), entry(&pyra, 1)], None).valid);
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
        ..Default::default()
    }];
    assert!(setup::save_rules(&p, &r).is_err());
    r.deck.custom = vec![DeckRule {
        name: "Backwards".into(),
        filter: DeckCardFilter::default(),
        min: Some(3),
        max: Some(1),
        ..Default::default()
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
        ..Default::default()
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
    assert_eq!(
        file.leader.as_ref().unwrap().name,
        "Pyros, the Undying Flame"
    );
    let json = serde_json::to_string(&file).unwrap();
    let back: DeckFile = serde_json::from_str(&json).unwrap();

    let imp = decks::import(&p, &back).unwrap();
    assert_eq!(imp.deck.name, "Fire demo deck (copy)");
    assert!(!imp.deck.is_demo);
    assert_eq!(imp.deck.cards, decks::get(p.db(), FIRE_DECK).unwrap().cards);
    assert!(imp.matched_by_name.is_empty() && imp.unmatched.is_empty());

    // Another project with other ids: cards are found by name.
    let file = DeckFile {
        play_format: None,
        format: "cardforge-deck".into(),
        format_version: 1,
        exported_with: String::new(),
        game: None,
        project: None,
        name: "Shared".into(),
        description: "from a friend".into(),
        cards: vec![
            DeckFileEntry {
                card_id: Some("00000000-0000-4000-8000-000000000001".into()),
                key: None,
                name: "ember scout".into(),
                count: 2,
                prints: Default::default(),
            },
            DeckFileEntry {
                card_id: None,
                key: None,
                name: "Unknown Card".into(),
                count: 1,
                prints: Default::default(),
            },
        ],
        kind: Default::default(),
        leader: Some(DeckFileEntry {
            card_id: None,
            key: None,
            name: "pyros, the undying flame".into(),
            count: 1,
            prints: Default::default(),
        }),
    };
    let imp = decks::import(&p, &file).unwrap();
    assert_eq!(imp.deck.cards, vec![entry(&card_id(&p, "Ember Scout"), 2)]);
    assert_eq!(
        imp.deck.leader_id,
        Some(card_id(&p, "Pyros, the Undying Flame"))
    );
    assert_eq!(
        imp.matched_by_name,
        vec!["ember scout", "pyros, the undying flame"]
    );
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

fn check_with_leader(p: &Project, cards: &[DeckEntry], leader: Option<&str>) -> decks::DeckReport {
    let state = State::load(&p.db().conn()).unwrap();
    decks::check(&state, cards, leader)
}

#[test]
fn leader_rule_checks_the_leader_and_its_elements() {
    let (_d, p) = demo_project();
    let pyra = card_id(&p, "Pyros, the Undying Flame");
    let scout = card_id(&p, "Ember Scout");
    let sprite = card_id(&p, "Brook Sprite");
    let warden = card_id(&p, "Tide Warden"); // Water and Earth
    let blade = card_id(&p, "Iron Blade"); // no element
    let base = vec![
        entry(&scout, 3),
        entry(&blade, 2),
        entry(&sprite, 3),
        entry(&warden, 3),
        entry(&card_id(&p, "Flame Imp"), 3),
        entry(&card_id(&p, "Spark Archer"), 1),
    ];

    // Without a leader rule the leader is ignored.
    let r = check_with_leader(&p, &base, Some(&pyra));
    assert!(r.leader.is_none());
    assert!(r.valid, "{:?}", r.problems);

    set_deck_rules(&p, |d| {
        d.leader = Some(LeaderRule {
            label: "Champion".into(),
            ..Default::default()
        })
    });
    // A deck needs a leader, named as the game calls it.
    let r = check_with_leader(&p, &base, None);
    assert_eq!(r.problems[0].kind, ProblemKind::Leader);
    assert!(
        r.problems[0].message.contains("Champion"),
        "{}",
        r.problems[0].message
    );
    let r = check_with_leader(&p, &base, Some(&pyra));
    assert!(r.valid, "{:?}", r.problems);
    assert_eq!(r.leader.as_ref().unwrap().elements, vec![FIRE.to_string()]);
    assert_eq!(r.size, 15);

    // Eligibility: tags (tag fields or words of a text field such as Supertype),
    // card types and rarities.
    set_deck_rules(&p, |d| {
        let l = d.leader.as_mut().unwrap();
        l.eligible.tags = vec!["legendary".into()];
        l.eligible.card_type_ids = vec![UNIT.into()];
        l.eligible.rarity_ids = vec![RARE.into()];
    });
    assert!(check_with_leader(&p, &base, Some(&pyra)).valid);
    let r = check_with_leader(&p, &base, Some(&scout));
    let msg = &r
        .problems
        .iter()
        .find(|x| x.kind == ProblemKind::Leader)
        .unwrap()
        .message;
    assert!(msg.contains("Ember Scout cannot be the Champion"), "{msg}");
    assert!(
        msg.contains("Legendary") || msg.contains("legendary"),
        "{msg}"
    );
    assert!(msg.contains("Rare"), "{msg}");

    // The leader counts as a copy, and toward size when the rule says so.
    let r = check_with_leader(&p, &[entry(&pyra, 2)], Some(&pyra));
    assert!(r.problems.iter().any(|x| x.kind == ProblemKind::Copies));
    set_deck_rules(&p, |d| d.leader.as_mut().unwrap().counts_toward_size = true);
    assert_eq!(check_with_leader(&p, &base, Some(&pyra)).size, 16);

    // Match the leader's elements: Water cards are out, no-element cards stay.
    set_deck_rules(&p, |d| d.leader.as_mut().unwrap().match_elements = true);
    let r = check_with_leader(&p, &base, Some(&pyra));
    let off: Vec<&str> = r
        .problems
        .iter()
        .filter(|x| x.kind == ProblemKind::LeaderElement)
        .flat_map(|x| x.card_ids.iter().map(String::as_str))
        .collect();
    assert_eq!(off, vec![sprite.as_str(), warden.as_str()]);
    let warden_msg = r
        .problems
        .iter()
        .find(|x| x.card_ids == vec![warden.clone()])
        .unwrap();
    assert!(
        warden_msg.message.contains("Water and Earth"),
        "{}",
        warden_msg.message
    );

    // Always-allowed elements.
    set_deck_rules(&p, |d| {
        d.leader.as_mut().unwrap().always_allowed_elements = vec![WATER.into()]
    });
    let r = check_with_leader(&p, &base, Some(&pyra));
    let off: Vec<&String> = r
        .problems
        .iter()
        .filter(|x| x.kind == ProblemKind::LeaderElement)
        .flat_map(|x| &x.card_ids)
        .collect();
    assert_eq!(off, vec![&warden]);
    assert_eq!(r.leader.unwrap().allowed_elements.len(), 2);

    // Only element costs: the Water cost of the Water and Earth Tide
    // Warden is still off; Brook Sprite pays Water too.
    set_deck_rules(&p, |d| d.leader.as_mut().unwrap().only_element_costs = true);
    let r = check_with_leader(&p, &base, Some(&pyra));
    assert!(r
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::LeaderElement));

    // Saved decks keep their leader; a deleted leader is reported.
    let mut i = input("Pyros", base.clone());
    i.leader_id = Some(pyra.clone());
    let d = decks::save(&p, i).unwrap();
    assert_eq!(d.leader_id.as_deref(), Some(pyra.as_str()));
    let c = decks::duplicate(&p, &d.id).unwrap();
    assert_eq!(c.leader_id, d.leader_id);
    let f = decks::export(&p, &d.id).unwrap();
    assert_eq!(f.leader.unwrap().name, "Pyros, the Undying Flame");
    cards::trash(&p, std::slice::from_ref(&pyra)).unwrap();
    let r = decks::check_deck(&p, &d.id).unwrap();
    assert!(r
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::Leader && x.card_ids == vec![pyra.clone()]));
    assert!(!r
        .problems
        .iter()
        .any(|x| x.kind == ProblemKind::MissingCard));
}

#[test]
fn leader_rules_are_validated_and_block_deletes() {
    let (_d, p) = demo_project();
    let mut r = setup::get_rules(p.db()).unwrap();
    r.deck.leader = Some(LeaderRule {
        label: " ".into(),
        ..Default::default()
    });
    assert!(setup::save_rules(&p, &r).is_err());
    r.deck.leader = Some(LeaderRule {
        start_zone: "nowhere".into(),
        ..Default::default()
    });
    assert!(setup::save_rules(&p, &r).is_err());
    r.deck.leader = Some(LeaderRule {
        eligible: LeaderEligibility {
            tags: vec!["".into()],
            ..Default::default()
        },
        ..Default::default()
    });
    assert!(setup::save_rules(&p, &r).is_err());
    r.deck.leader = Some(LeaderRule {
        start_zone: "field".into(),
        always_allowed_elements: vec![WATER.into()],
        ..Default::default()
    });
    setup::save_rules(&p, &r).unwrap();
    // The always-allowed element is now in use by the rules.
    let state = State::load(&p.db().conn()).unwrap();
    let used = cardforge_core::setup::refs::usages_of(
        &state,
        &cardforge_core::setup::refs::Target::Item(SetupKind::Element, WATER.into()),
    );
    assert!(
        used.iter().any(|u| u.detail.contains("Leader rule")),
        "{used:?}"
    );
}

#[test]
fn an_unpublished_projects_deck_file_names_the_project() {
    let (_d, p) = demo_project();
    decks::add_demo(&p).unwrap();
    let file = decks::export(&p, FIRE_DECK).unwrap();
    assert!(file.game.is_none());
    assert_eq!(file.project.as_ref().unwrap().id, p.manifest().id);
    assert!(file.cards.iter().all(|e| e.key.is_none()));
    // Same project: no "other source".
    let imp = decks::import(&p, &file).unwrap();
    assert_eq!(imp.other_source, None);
    // Another project: named, cards found by name.
    let mut other = file.clone();
    other.project = Some(decks::DeckFileSource {
        id: "another".into(),
        name: "Friend's game".into(),
    });
    for e in other.cards.iter_mut() {
        e.card_id = None;
    }
    let imp = decks::import(&p, &other).unwrap();
    assert_eq!(imp.other_source.as_deref(), Some("Friend's game"));
    assert!(imp.unmatched.is_empty());
}

#[test]
fn leader_stats_add_deck_rules_for_the_decks_they_lead() {
    let (_d, p) = demo_project();
    let pyra = card_id(&p, "Pyros, the Undying Flame");
    let scout = card_id(&p, "Ember Scout");
    let sprite = card_id(&p, "Brook Sprite");
    let deck = vec![
        entry(&scout, 4),
        entry(&sprite, 4),
        entry(&card_id(&p, "Flame Imp"), 4),
        entry(&card_id(&p, "Spark Archer"), 3),
    ];
    // Pyros cannot use Water and needs at least 10 Fire cards.
    let c = cards::get(p.db(), &pyra).unwrap();
    let mut values = c.values.clone();
    values.insert(
        "$leader".into(),
        serde_json::json!({ "deckRules": [
            { "name": "Water (deficiency)", "filter": { "elementId": WATER }, "max": 0 },
            { "name": "Fire (proficiency)", "filter": { "elementId": FIRE }, "min": 13 }
        ] }),
    );
    cards::save(
        &p,
        cards::CardInput::values_only(Some(c.id), c.card_type_id, c.name, values),
    )
    .unwrap();
    set_deck_rules(&p, |d| {
        d.leader = Some(LeaderRule {
            label: "Wizard".into(),
            ..Default::default()
        })
    });
    // The game-wide switch is off: the leader's own rules are not checked.
    let r = check_with_leader(&p, &deck, Some(&pyra));
    assert!(r.valid, "{:?}", r.problems);

    set_deck_rules(&p, |d| d.leader.as_mut().unwrap().leader_stats = true);
    let r = check_with_leader(&p, &deck, Some(&pyra));
    let msgs: Vec<&str> = r.problems.iter().map(|x| x.message.as_str()).collect();
    assert!(!r.valid);
    assert!(
        msgs.iter()
            .any(|m| m.starts_with("Water (deficiency): the deck has 4")),
        "{msgs:?}"
    );
    assert!(
        msgs.iter().any(|m| m.starts_with("Fire (proficiency)")),
        "{msgs:?}"
    );
    assert!(
        r.rules
            .iter()
            .any(|x| x.name == "Fire (proficiency)" && x.count == 12),
        "{:?}",
        r.rules
    );
    // Another leader without stats: no extra rules.
    let r = check_with_leader(&p, &deck, Some(&scout));
    assert!(!r.problems.iter().any(|x| x.kind == ProblemKind::Rule));

    // A rule naming an element that does not exist is refused.
    let c = cards::get(p.db(), &pyra).unwrap();
    let mut values = c.values.clone();
    values.insert(
        "$leader".into(),
        serde_json::json!({ "deckRules": [
            { "name": "Nope", "filter": { "elementId": "00000000-0000-4000-8000-000000000000" }, "max": 0 }
        ] }),
    );
    assert!(cards::save(
        &p,
        cards::CardInput::values_only(Some(c.id), c.card_type_id, c.name, values)
    )
    .is_err());
}

#[test]
fn trashing_a_card_lists_its_decks_and_users_and_can_fix_the_decks() {
    let (_d, p) = demo_project();
    decks::add_demo(&p).unwrap();
    let fire = decks::get(p.db(), FIRE_DECK).unwrap();
    let in_deck = fire.cards[0].card_id.clone();
    let impact = cards::trash_impact(&p, std::slice::from_ref(&in_deck)).unwrap();
    assert!(
        impact
            .decks
            .iter()
            .any(|u| u.deck_id == FIRE_DECK && u.copies == fire.cards[0].count),
        "{impact:?}"
    );
    // A token another card's ability creates is named by that card.
    let skeleton = card_id(&p, "Skeleton");
    let impact = cards::trash_impact(&p, std::slice::from_ref(&skeleton)).unwrap();
    assert!(
        impact
            .uses
            .iter()
            .any(|u| u.used_by == "card \"Bone Caller\""),
        "{impact:?}"
    );
    // Taking the card out of the decks keeps them demo decks.
    let changed = decks::remove_cards(&p, std::slice::from_ref(&in_deck)).unwrap();
    assert!(changed >= 1);
    let after = decks::get(p.db(), FIRE_DECK).unwrap();
    assert!(after.cards.iter().all(|e| e.card_id != in_deck));
    assert!(after.is_demo);
    assert!(cards::trash_impact(&p, &[in_deck])
        .unwrap()
        .decks
        .is_empty());
}

#[test]
fn a_main_deck_and_its_secondary_deck_are_saved_and_copied_together() {
    let (_d, p) = demo_rules_project();
    let mut r = setup::get_rules(p.db()).unwrap();
    r.deck.secondary = Some(SecondaryDeckRule {
        label: "Spell book".into(),
        zone: "command".into(),
        ..Default::default()
    });
    setup::save_rules(&p, &r).unwrap();
    let fireball = card_id(&p, "Fireball");
    let scout = card_id(&p, "Ember Scout");
    let mut main = input("Tim's deck", vec![entry(&scout, 3)]);
    main.leader_id = Some(scout.clone());
    let book = input("Tim's spell book", vec![entry(&fireball, 2)]);
    let (a, b) = decks::save_pair(&p, main, book).unwrap();
    assert_eq!(a.kind, decks::DeckKind::Primary);
    assert_eq!(b.kind, decks::DeckKind::Secondary);
    assert_eq!(a.secondary_id.as_deref(), Some(b.id.as_str()));
    assert_eq!(
        b.leader_id.as_deref(),
        Some(scout.as_str()),
        "built for the main deck's leader"
    );

    // Saving the pair again updates both, keeping their ids.
    let mut main = input("Tim's deck", vec![entry(&scout, 4)]);
    main.id = Some(a.id.clone());
    let mut book = input("Tim's spell book", vec![entry(&fireball, 1)]);
    book.id = Some(b.id.clone());
    let (a2, b2) = decks::save_pair(&p, main, book).unwrap();
    assert_eq!((a2.id.clone(), b2.id.clone()), (a.id.clone(), b.id.clone()));
    assert_eq!(b2.size(), 1);

    // Renaming keeps the pair; a copy gets its own copy of the spell book.
    let renamed = decks::rename(&p, &a.id, "Tim").unwrap();
    assert_eq!(renamed.secondary_id.as_deref(), Some(b.id.as_str()));
    let copy = decks::duplicate(&p, &a.id).unwrap();
    let copy_book = copy.secondary_id.clone().expect("the copy is paired");
    assert_ne!(copy_book, b.id);
    assert_eq!(decks::get(p.db(), &copy_book).unwrap().size(), 1);

    // Only a primary deck can be paired, and only with a secondary deck.
    let mut bad = input("Wrong", vec![]);
    bad.secondary_id = Some(a.id.clone());
    assert!(decks::save(&p, bad).is_err());

    // Deleting the spell book leaves the main deck unpaired.
    decks::delete(&p, &b.id, true).unwrap();
    assert_eq!(decks::get(p.db(), &a.id).unwrap().secondary_id, None);
    assert!(decks::get(p.db(), &copy.id).unwrap().secondary_id.is_some());
}
