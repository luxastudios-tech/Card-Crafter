//! Card sets: groups of cards a creator releases together, with their own
//! symbol and packs that draw from every card of a set.

use cardforge_core::packs;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput, CardQuery};
use cardforge_core::setup::model::{CardPack, SetupKind};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo, ItemInput};
use cardforge_core::CoreError;
use serde_json::json;
use std::collections::HashSet;

const PACK: &str = "6f0a4b1e-2f0e-4c39-9f6a-222222222222";

fn message(e: CoreError) -> String {
    match e {
        CoreError::Validation(m) => m,
        other => other.to_string(),
    }
}

fn state(p: &Project) -> State {
    State::load(&p.db().conn()).unwrap()
}

fn card(p: &Project, name: &str) -> cardforge_core::setup::model::Card {
    state(p).cards.into_iter().find(|c| c.name == name).unwrap()
}

fn new_set(p: &Project, name: &str, code: &str) -> String {
    setup::save_item(
        p,
        SetupKind::CardSet,
        ItemInput {
            id: None,
            name: name.into(),
            data: json!({ "code": code, "color": "#c92a2a" }),
        },
    )
    .unwrap()
    .id
}

/// Gives the card type of `card_name` a set field ("set").
fn add_set_field(p: &Project, card_name: &str) {
    let ty = card(p, card_name).card_type_id;
    let item = setup::get_item(&p.db().conn(), SetupKind::CardType, &ty)
        .unwrap()
        .unwrap();
    let mut data = item.data.clone();
    data["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "set", "label": "Set", "kind": "cardSet" }));
    setup::save_item(
        p,
        SetupKind::CardType,
        ItemInput {
            id: Some(ty),
            name: item.name,
            data,
        },
    )
    .unwrap();
}

fn put_in_set(p: &Project, card_name: &str, set: &str) {
    let c = card(p, card_name);
    let mut values = c.values.clone();
    values.insert("set".into(), json!(set));
    cards::save(
        p,
        CardInput::values_only(Some(c.id), c.card_type_id, c.name, values),
    )
    .unwrap();
}

#[test]
fn sets_are_saved_and_validated() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Sets", "").unwrap();
    let id = new_set(&p, "First Light", "FL");
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.card_sets.len(), 1);
    assert_eq!(snap.card_sets[0].id, id);
    assert_eq!(snap.card_sets[0].data["code"], "FL");

    let bad = |data: serde_json::Value| {
        message(
            setup::save_item(
                &p,
                SetupKind::CardSet,
                ItemInput {
                    id: None,
                    name: "Bad".into(),
                    data,
                },
            )
            .unwrap_err(),
        )
    };
    assert!(bad(json!({ "code": "WAYTOOLONG", "color": "#000000" })).contains("8 characters"));
    assert!(bad(json!({ "color": "red" })).contains("color"));
    assert!(bad(json!({ "color": "#000000", "iconAssetId": "missing" })).contains("missing"));
    assert!(bad(json!({ "color": "#000000", "release": true })).contains("unknown field"));

    // The game's word for a set: "Set" unless the rules name it.
    let mut rules = setup::get_rules(p.db()).unwrap();
    assert_eq!(rules.terms.card_set(), "Set");
    rules.terms.card_set = "Expansion".into();
    let saved = setup::save_rules(&p, &rules).unwrap();
    assert_eq!(saved.terms.card_set(), "Expansion");
    rules.terms.card_set = "x".repeat(30);
    assert!(message(setup::save_rules(&p, &rules).unwrap_err()).contains("set"));
}

#[test]
fn a_pack_draws_from_every_card_of_its_set() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Five Realms", "").unwrap();
    demo::add(&p).unwrap();
    let first = new_set(&p, "First Light", "FL");
    let second = new_set(&p, "Second Dawn", "SD");
    add_set_field(&p, "Ember Scout");
    add_set_field(&p, "Fireball");
    put_in_set(&p, "Ember Scout", &first);
    put_in_set(&p, "Fireball", &first);
    put_in_set(&p, "Stone Brute", &second);

    // The card list filters by set.
    let in_first: HashSet<String> = cards::list(
        p.db(),
        &CardQuery {
            set_ids: vec![first.clone()],
            ..CardQuery::default()
        },
    )
    .unwrap()
    .into_iter()
    .map(|c| c.name)
    .collect();
    assert_eq!(
        in_first,
        HashSet::from(["Ember Scout".to_string(), "Fireball".to_string()])
    );

    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.enabled = true;
    rules.packs.packs = vec![CardPack {
        id: PACK.into(),
        name: "First Light booster".into(),
        cards_per_pack: 10,
        // Ignored while the pack draws from a set.
        cards: vec![card(&p, "Stone Brute").id],
        set_id: Some(first.clone()),
        ..CardPack::default()
    }];
    let saved = setup::save_rules(&p, &rules).unwrap();
    assert_eq!(
        serde_json::to_value(&saved).unwrap()["packs"]["packs"][0]["setId"],
        json!(first)
    );

    let pool = |p: &Project| -> HashSet<String> {
        let s = state(p);
        packs::odds(&s, &s.rules.packs.packs[0])
            .into_iter()
            .map(|(id, _)| s.cards.iter().find(|c| c.id == id).unwrap().name.clone())
            .collect()
    };
    assert_eq!(
        pool(&p),
        HashSet::from(["Ember Scout".to_string(), "Fireball".to_string()])
    );
    let s = state(&p);
    for seed in 0..20 {
        for id in packs::open(&s, PACK, seed).unwrap() {
            assert!(packs::in_set(
                &s,
                s.cards.iter().find(|c| c.id == id).unwrap(),
                &first
            ));
        }
    }

    // A card put in the set later is in the pack too; one moved out is not.
    put_in_set(&p, "Stone Brute", &first);
    put_in_set(&p, "Fireball", &second);
    assert_eq!(
        pool(&p),
        HashSet::from(["Ember Scout".to_string(), "Stone Brute".to_string()])
    );

    // A set a pack or a card uses cannot be deleted.
    let err = message(setup::delete_item(&p, SetupKind::CardSet, &first, true).unwrap_err());
    assert!(err.contains("card pack"), "{err}");
    let users = setup::usages(p.db(), SetupKind::CardSet, &second).unwrap();
    assert!(users
        .iter()
        .any(|u| u.source_name == "Fireball" && u.blocking));

    // A pack naming a set that is not an id is refused.
    let mut bad = setup::get_rules(p.db()).unwrap();
    bad.packs.packs[0].set_id = Some("nope".into());
    assert!(setup::save_rules(&p, &bad).is_err());
}

#[test]
fn sets_travel_with_a_published_game() {
    use cardforge_core::decks;
    use cardforge_core::extensions::{self, EffectSource};
    use cardforge_core::player::Library;
    use cardforge_core::publish::game::DeckMode;
    use cardforge_core::publish::key::PublisherKey;
    use cardforge_core::publish::{self, PublishRequest};
    use cardforge_core::scripting::{Limits, Sandbox};

    let dir = tempfile::tempdir().unwrap();
    let mut p = Project::create(dir.path(), "Five Realms", "").unwrap();
    demo::add(&p).unwrap();
    decks::add_demo(&p).unwrap();
    let first = new_set(&p, "First Light", "FL");
    add_set_field(&p, "Ember Scout");
    add_set_field(&p, "Fireball");
    put_in_set(&p, "Ember Scout", &first);
    put_in_set(&p, "Fireball", &first);
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.packs.enabled = true;
    rules.packs.locked_cards = vec![card(&p, "Ember Scout").id, card(&p, "Fireball").id];
    rules.packs.packs = vec![CardPack {
        id: PACK.into(),
        name: "First Light booster".into(),
        cards_per_pack: 3,
        set_id: Some(first.clone()),
        ..CardPack::default()
    }];
    setup::save_rules(&p, &rules).unwrap();

    let sandbox = || Sandbox::new(Limits::default()).unwrap();
    let key = PublisherKey::generate("Test Studio").unwrap();
    let mut req: PublishRequest = publish::defaults(&p).unwrap().request;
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
    let project = lib.open(&g.id).unwrap();
    let s = state(&project);
    assert_eq!(s.card_sets.len(), 1);
    let set = &s.card_sets[0].0;
    assert_eq!(set.name, "First Light");
    assert_eq!(
        s.rules.packs.packs[0].set_id.as_deref(),
        Some(set.id.as_str())
    );
    let names = |ids: Vec<String>| -> HashSet<String> {
        ids.into_iter()
            .map(|id| s.cards.iter().find(|c| c.id == id).unwrap().name.clone())
            .collect()
    };
    let opened = lib.open_pack(&g.id, &project, PACK).unwrap();
    let pulled = names(opened.cards.iter().map(|c| c.card_id.clone()).collect());
    assert!(pulled.is_subset(&HashSet::from([
        "Ember Scout".to_string(),
        "Fireball".to_string()
    ])));
}
