//! Copying computer opponents into another project: what the other game has
//! is found by name, and what it lacks is left out and named.

use cardforge_core::project::Project;
use cardforge_core::setup::opponents::{AiOpponentData, DeckChoice, GoalKind, TalkTrigger};
use cardforge_core::setup::{self, demo, model::SetupKind, opponent_copy, ItemInput};
use serde_json::{json, Value};

fn save(p: &Project, kind: SetupKind, name: &str, data: Value) -> String {
    setup::save_item(
        p,
        kind,
        ItemInput {
            id: None,
            name: name.into(),
            data,
        },
    )
    .unwrap()
    .id
}

fn resource(p: &Project, name: &str) -> String {
    save(p, SetupKind::Resource, name, json!({}))
}

fn read(p: &Project, id: &str) -> AiOpponentData {
    let i = setup::get_item(&p.db().conn(), SetupKind::AiOpponent, id)
        .unwrap()
        .unwrap();
    serde_json::from_value(i.data).unwrap()
}

#[test]
fn what_the_other_game_has_is_found_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let a = Project::create(dir.path(), "One", "").unwrap();
    let b = Project::create(dir.path(), "Two", "").unwrap();
    let (life_a, rage_a) = (resource(&a, "Life"), resource(&a, "Rage"));
    let life_b = resource(&b, " life ".trim());
    let fire_a = save(
        &a,
        SetupKind::Element,
        "Fire",
        json!({ "color": "#a1b2c3" }),
    );
    let ice_a = save(&a, SetupKind::Element, "Ice", json!({ "color": "#a1b2c3" }));
    let fire_b = save(
        &b,
        SetupKind::Element,
        "Fire",
        json!({ "color": "#a1b2c3" }),
    );
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
    let icon = match cardforge_core::assets::import_bytes(
        &a,
        "face.png",
        png,
        cardforge_core::assets::AssetKind::Icons,
        Default::default(),
    )
    .unwrap()
    {
        cardforge_core::assets::ImportOutcome::Imported { asset } => asset.id,
        _ => unreachable!(),
    };
    let id = save(
        &a,
        SetupKind::AiOpponent,
        "Healer",
        json!({
            "description": "Heals.", "iconAssetId": icon, "base": "easy",
            "ruleGoals": [{ "key": format!("keepAbove:{life_a}"), "weight": 2.0 }],
            "goals": [
                { "type": "reach", "resourceId": life_a, "value": 30 },
                { "type": "reach", "resourceId": rage_a, "value": 5 },
            ],
            "staged": [{ "resourceId": life_a, "checkpoints": [{ "round": 5, "value": 30 }] }],
            "handicap": { "start": { life_a.clone(): 5, rage_a.clone(): 1 }, "perTurnPools": { fire_a.clone(): 1 } },
            "cards": { "favorite": { "elementIds": [fire_a, ice_a] }, "avoid": { "elementIds": [ice_a] } },
            "talk": [
                { "when": { "type": "matchStarts" }, "lines": ["Life"] },
                { "when": { "type": "cardPlayed", "cards": { "elementIds": [ice_a] } }, "lines": ["Brr"] },
            ],
            "style": { "aggression": 0.2 },
        }),
    );
    save(&b, SetupKind::AiOpponent, "healer", json!({}));

    let list = opponent_copy::list(a.root()).unwrap();
    assert_eq!(
        (list[0].name.as_str(), list[0].description.as_str()),
        ("Healer", "Heals.")
    );
    let out = opponent_copy::copy(&b, a.root(), &[id]).unwrap();
    assert_eq!(out[0].name, "Healer 2");
    assert_eq!(
        out[0].left_out,
        [
            "Card preferences: this game has no \"Ice\"",
            "Goals: this game has no \"Rage\"",
            "Handicaps: this game has no \"Rage\"",
            "Talk lines: this game has no \"Ice\"",
        ]
    );
    let d = read(&b, &out[0].id);
    assert_eq!(d.rule_goals[0].key, format!("keepAbove:{life_b}"));
    assert_eq!(d.goals.len(), 1);
    assert!(
        matches!(&d.goals[0].kind, GoalKind::Reach { resource_id, .. } if *resource_id == life_b)
    );
    assert_eq!(d.staged[0].resource_id, life_b);
    assert_eq!(d.handicap.start.len(), 1);
    assert_eq!(d.handicap.per_turn_pools[&fire_b], 1);
    assert_eq!(d.cards.favorite.element_ids, [fire_b]);
    // Nothing left to avoid, which must not turn into avoiding everything.
    assert!(d.cards.avoid.is_empty());
    // A line for one kind of card is not said for every card.
    assert_eq!(d.talk.len(), 1);
    assert_eq!(d.talk[0].when, TalkTrigger::MatchStarts);
    assert_eq!(d.talk[0].lines, ["Life"]);
    assert_eq!(d.style.aggression, Some(0.2));
    // The picture came along, as a file of its own.
    let (_, file) = cardforge_core::assets::resolve(&b, &d.icon_asset_id.unwrap()).unwrap();
    assert!(file.starts_with(b.root().canonicalize().unwrap()) || file.starts_with(b.root()));
    assert!(file.exists());
    assert!(setup::check_project(b.db()).unwrap().is_empty());
}

#[test]
fn between_two_projects_of_the_same_game_nothing_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let make = |name: &str| {
        let p = Project::create(dir.path(), name, "").unwrap();
        demo::add(&p).unwrap();
        cardforge_core::decks::add_demo(&p).unwrap();
        p
    };
    let (a, b) = (make("One"), make("Two"));
    let decks = |p: &Project| cardforge_core::decks::list(p.db()).unwrap();
    let deck = decks(&a).remove(0);
    let card = deck.cards[0].card_id.clone();
    let id = save(
        &a,
        SetupKind::AiOpponent,
        "Fan",
        json!({
            "deck": { "type": "always", "deckId": deck.id },
            "opening": { "keepCards": [card] },
            "goals": [{ "type": "control", "zoneId": "field", "count": 3 },
                { "type": "condition", "condition": { "type": "cardCount", "zone": "hand", "count": 2 } }],
        }),
    );
    let out = opponent_copy::copy(&b, a.root(), &[id]).unwrap();
    assert_eq!(out[0].left_out, Vec::<String>::new());
    let d = read(&b, &out[0].id);
    assert_eq!(d.goals.len(), 2);
    assert_eq!(d.opening.keep_cards.len(), 1);
    let same = decks(&b).into_iter().find(|x| x.name == deck.name).unwrap();
    assert_eq!(d.deck, DeckChoice::Always { deck_id: same.id });
    assert!(opponent_copy::list(dir.path()).is_err());
    assert!(opponent_copy::copy(&b, a.root(), &["gone".into()]).is_err());
}
