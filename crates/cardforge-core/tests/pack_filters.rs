//! Card packs filled by a filter: elements, tags, types, rarities, keywords
//! and cost.

use cardforge_core::extensions::{self, EffectSource};
use cardforge_core::packs;
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish;
use cardforge_core::publish::game::DeckMode;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::{Card, CardPack, SetupKind};
use cardforge_core::setup::pack_filter::PackFilter;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use serde_json::json;
use std::collections::BTreeSet;

const PACK: &str = "6f0a4b1e-2f0e-4c39-9f6a-333333333333";

fn project(dir: &std::path::Path) -> Project {
    let p = Project::create(dir, "Filters", "").unwrap();
    demo::add(&p).unwrap();
    p
}

fn state(p: &Project) -> State {
    State::load(&p.db().conn()).unwrap()
}

fn id(p: &Project, kind: SetupKind, name: &str) -> String {
    let snap = setup::list_items(&p.db().conn(), kind).unwrap();
    snap.into_iter().find(|i| i.name == name).unwrap().id
}

fn pack(filter: PackFilter) -> CardPack {
    CardPack {
        id: PACK.into(),
        name: "Filtered".into(),
        cards_per_pack: 3,
        // Ignored while the filter is there.
        cards: vec!["gone".into()],
        filter: Some(filter),
        ..CardPack::default()
    }
}

/// Names of the cards a filter lets into a pack.
fn pool(p: &Project, filter: PackFilter) -> BTreeSet<String> {
    let s = state(p);
    packs::pool_ids(&s, &pack(filter))
        .into_iter()
        .map(|id| s.cards.iter().find(|c| c.id == id).unwrap().name.clone())
        .collect()
}

fn names(p: &Project, fits: impl Fn(&Card) -> bool) -> BTreeSet<String> {
    let s = state(p);
    s.cards
        .iter()
        .filter(|c| c.deleted_at.is_none() && fits(c))
        .map(|c| c.name.clone())
        .collect()
}

fn has(c: &Card, field: &str, v: &str) -> bool {
    match c.values.get(field) {
        Some(serde_json::Value::Array(a)) => a.iter().any(|x| x == v || x["id"] == v),
        Some(x) => x == v,
        None => false,
    }
}

#[test]
fn a_filter_picks_by_element_tag_type_rarity_and_cost() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let (fire, water) = (
        id(&p, SetupKind::Element, "Fire"),
        id(&p, SetupKind::Element, "Water"),
    );
    let unit = id(&p, SetupKind::CardType, "Unit");
    let rare = id(&p, SetupKind::Rarity, "Rare");

    // No conditions: every card, except those kept out of the collection.
    assert_eq!(
        pool(&p, PackFilter::default()),
        names(&p, |c| c.name != "Skeleton")
    );

    let of = |f: PackFilter| pool(&p, f);
    let fires = of(PackFilter {
        element_ids: vec![fire.clone()],
        ..Default::default()
    });
    assert!(fires.contains("Ember Scout"));
    assert_eq!(fires, names(&p, |c| has(c, "element", &fire)));

    // Tags are matched by name, whatever their case.
    let imps = of(PackFilter {
        tags: vec!["iMP".into()],
        ..Default::default()
    });
    assert!(imps.contains("Ember Scout"));
    assert_eq!(imps, names(&p, |c| has(c, "subtypes", "Imp")));

    // Within a list any entry will do; every list must have a match.
    let both = of(PackFilter {
        element_ids: vec![fire.clone(), water.clone()],
        card_type_ids: vec![unit.clone()],
        rarity_ids: vec![rare.clone()],
        ..Default::default()
    });
    assert!(!both.is_empty());
    assert_eq!(
        both,
        names(&p, |c| (has(c, "element", &fire)
            || has(c, "element", &water))
            && c.card_type_id == unit
            && has(c, "rarity", &rare))
    );

    // Cost, and a card left out by hand.
    let scout = state(&p)
        .cards
        .iter()
        .find(|c| c.name == "Ember Scout")
        .unwrap()
        .id
        .clone();
    let cheap = |exclude: Vec<String>| {
        of(PackFilter {
            element_ids: vec![fire.clone()],
            max_cost: Some(1),
            exclude,
            ..Default::default()
        })
    };
    assert!(cheap(vec![]).contains("Ember Scout"));
    assert!(!cheap(vec![]).contains("Spark Archer")); // costs 2
    assert!(!cheap(vec![scout]).contains("Ember Scout"));
}

#[test]
fn keywords_count_from_the_field_the_text_and_hybrids_can_be_kept_out() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let guard = id(&p, SetupKind::Keyword, "Guard");
    let (fire, water) = (
        id(&p, SetupKind::Element, "Fire"),
        id(&p, SetupKind::Element, "Water"),
    );
    let base = state(&p)
        .cards
        .into_iter()
        .find(|c| c.name == "Ember Scout")
        .unwrap();
    let mut values = base.values.clone();
    values.insert("keywords".into(), json!([]));
    values.insert("text".into(), json!("{Guard} at the gate."));
    values.insert("element".into(), json!([fire, water]));
    cards::save(
        &p,
        CardInput::values_only(None, base.card_type_id, "Steam Guard".into(), values),
    )
    .unwrap();

    // A card made after the pack joins it by itself.
    let guards = pool(
        &p,
        PackFilter {
            keyword_ids: vec![guard],
            ..Default::default()
        },
    );
    assert!(guards.contains("Steam Guard"));
    assert!(!guards.contains("Ember Scout"));

    let fires = |only_elements| {
        pool(
            &p,
            PackFilter {
                element_ids: vec![fire.clone()],
                only_elements,
                ..Default::default()
            },
        )
    };
    assert!(fires(false).contains("Steam Guard"));
    assert!(!fires(true).contains("Steam Guard"));
    assert!(fires(true).contains("Ember Scout"));
}

#[test]
fn filters_are_checked_and_protect_what_they_name() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let fire = id(&p, SetupKind::Element, "Fire");
    let save = |pk: CardPack| {
        let mut rules = setup::get_rules(p.db()).unwrap();
        rules.packs.enabled = true;
        rules.packs.packs = vec![pk];
        setup::save_rules(&p, &rules)
    };
    // Bad ones are refused.
    assert!(save(pack(PackFilter {
        min_cost: Some(4),
        max_cost: Some(2),
        ..Default::default()
    }))
    .is_err());
    assert!(save(pack(PackFilter {
        tags: vec!["Imp".into(), " imp".into()],
        ..Default::default()
    }))
    .is_err());
    let mut two_ways = pack(PackFilter::default());
    two_ways.set_id = Some(fire.clone());
    assert!(save(two_ways).is_err());
    // A pack without a filter is written as before.
    let plain = CardPack {
        id: PACK.into(),
        name: "Plain".into(),
        ..CardPack::default()
    };
    assert!(serde_json::to_value(&plain)
        .unwrap()
        .get("filter")
        .is_none());

    save(pack(PackFilter {
        element_ids: vec![fire.clone()],
        ..Default::default()
    }))
    .unwrap();
    // The element cannot be deleted from under the pack.
    let users = setup::usages(p.db(), SetupKind::Element, &fire).unwrap();
    assert!(users.iter().any(|u| u.detail.contains("Filtered")));
}

#[test]
fn a_published_game_opens_filtered_packs() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = project(dir.path());
    let fire = id(&p, SetupKind::Element, "Fire");
    let left_out = state(&p)
        .cards
        .into_iter()
        .find(|c| c.name == "Ember Scout")
        .unwrap();
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.enabled = true;
    rules.packs.packs = vec![pack(PackFilter {
        element_ids: vec![fire.clone()],
        tags: vec!["Imp".into()],
        exclude: vec![left_out.id.clone()],
        ..Default::default()
    })];
    setup::save_rules(&p, &rules).unwrap();
    let expected = names(&p, |c| {
        has(c, "element", &fire) && has(c, "subtypes", "Imp") && c.id != left_out.id
    });
    assert!(!expected.is_empty());

    let sandbox = || Sandbox::new(Limits::default()).unwrap();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let mut req = publish::defaults(&p).unwrap().request;
    req.version = "1.0.0".into();
    req.deck_mode = DeckMode::Builder;
    let reg = extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    );
    publish::player_terms::save(&p, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut p, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;
    let data = tempfile::tempdir().unwrap();
    let lib = Library::new(data.path());
    let g = lib.install(&file, &sandbox()).unwrap();
    let game = lib.open(&g.id).unwrap();
    let s = state(&game);
    // Ids are new in the installed game, and the filter follows them.
    let inside: BTreeSet<String> = packs::pool_ids(&s, &s.rules.packs.packs[0])
        .into_iter()
        .map(|id| s.cards.iter().find(|c| c.id == id).unwrap().name.clone())
        .collect();
    assert_eq!(inside, expected);
    let opened = lib.open_pack(&g.id, &game, PACK).unwrap();
    assert_eq!(opened.cards.len(), 3);
}
