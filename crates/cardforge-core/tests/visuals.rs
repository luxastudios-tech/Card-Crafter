//! Visual effects (setup items, card type defaults, card settings), innate
//! keywords on card types, and the `effectApplied` events the table uses to
//! play animations.

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

fn item(p: &Project, kind: SetupKind, name: &str, data: Value) -> String {
    setup::save_item(
        p,
        kind,
        ItemInput {
            id: None,
            name: name.into(),
            data,
        },
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
    .id
}

struct World {
    _dir: tempfile::TempDir,
    p: Project,
    spark: String,
    bolt: String,
    unit: String,
    fire: String,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Visuals", "").unwrap();
        let rules: GameRules = serde_json::from_value(json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"}
            ],
            "phases": [{"id": "main", "name": "Main"}],
            "setup": {"startingHand": 0}
        }))
        .unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let fire = item(
            &p,
            SetupKind::Element,
            "Fire",
            json!({"color": "#ff0000", "pool": {"starting": 0}}),
        );
        // A keyword whose behavior is an activated ability.
        let spark = item(
            &p,
            SetupKind::Keyword,
            "Spark",
            json!({
                "reminderText": "Tap: add 1 Fire.",
                "behavior": [{
                    "id": "zap", "name": "Zap",
                    "trigger": {"event": "activated"},
                    "steps": [{"do": "effect", "effect": "cardforge.modify-pool", "target": "controller",
                               "params": {"element": fire, "amount": 1}}]
                }]
            }),
        );
        let bolt = item(
            &p,
            SetupKind::VisualEffect,
            "Bolt",
            json!({"layers": [{"kind": "projectile", "color": "#ffcc00", "glyph": "⚡", "trail": true}]}),
        );
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({
                "fields": [{"id": "text", "label": "Text", "kind": "longText"}],
                "restrictions": {"playZones": ["field"]},
                "keywords": [spark],
                "visuals": {"played": {"effect": bolt}, "actions": {"cardforge.modify-pool": {"effect": bolt, "speed": 2.0}}}
            }),
        );
        World {
            _dir: dir,
            p,
            spark,
            bolt,
            unit,
            fire,
        }
    }

    fn card(&self, name: &str, values: Value) -> CoreCard {
        let values = values.as_object().cloned().unwrap_or_default();
        cards::save(
            &self.p,
            CardInput::values_only(None, self.unit.clone(), name.into(), values),
        )
    }

    fn game(&self, card: &str) -> Game {
        let state = State::load(&self.p.db().conn()).unwrap();
        let def = Arc::new(GameDef::from_state(&state).unwrap());
        Game::new(
            def,
            MatchSetup {
                board: None,
                format: None,
                secondary: vec![],
                seed: 1,
                decks: vec![vec![card.to_string(); 3], vec![card.to_string(); 3]],
                first_player: Some(0),
                developer_mode: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                background: Default::default(),
            },
        )
        .unwrap()
    }
}

type CoreCard = cardforge_core::error::CoreResult<Card>;

fn to_field(g: &mut Game) -> InstanceId {
    let id = g
        .state()
        .zones
        .iter()
        .find(|z| z.zone_id == "deck" && z.owner == Some(0))
        .unwrap()
        .cards[0];
    g.apply(
        0,
        Command::MoveCard {
            instance: id,
            zone: "field".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    id
}

#[test]
fn innate_keywords_work_without_being_printed() {
    let w = World::new();
    let golem = w.card("Golem", json!({"text": "A plain golem."})).unwrap();
    assert!(
        !golem.values.contains_key("keywords"),
        "the keyword is not part of the card"
    );
    let mut g = w.game(&golem.id);
    let id = to_field(&mut g);
    let inst = g.state().instances[&id].clone();
    let def = g.def().clone();
    assert!(values::has_keyword(&def, &inst, &w.spark));
    // The keyword's behavior works: Zap adds 1 Fire.
    g.apply(
        0,
        Command::Activate {
            instance: id,
            ability: "zap".into(),
            payment: vec![],
            pool_payment: BTreeMap::new(),
            x: None,
        },
    )
    .unwrap();
    assert_eq!(g.state().players[0].pools.get(&w.fire).copied(), Some(1));

    // The keyword cannot be deleted while the card type uses it.
    let err = setup::delete_item(&w.p, SetupKind::Keyword, &w.spark, true)
        .unwrap_err()
        .to_string();
    assert!(err.contains("innate keywords"), "{err}");
}

#[test]
fn resolving_actions_are_reported_for_the_table() {
    let w = World::new();
    let golem = w.card("Golem", json!({})).unwrap();
    let mut g = w.game(&golem.id);
    let id = to_field(&mut g);
    g.apply(
        0,
        Command::Activate {
            instance: id,
            ability: "zap".into(),
            payment: vec![],
            pool_payment: BTreeMap::new(),
            x: None,
        },
    )
    .unwrap();
    let applied: Vec<&Event> = g
        .state()
        .log
        .iter()
        .map(|l| &l.event)
        .filter(|e| matches!(e, Event::EffectApplied { .. }))
        .collect();
    assert_eq!(applied.len(), 1, "{applied:?}");
    match applied[0] {
        Event::EffectApplied {
            source,
            ability,
            effect,
            targets,
            card_id,
            ..
        } => {
            assert_eq!(*source, Some(id));
            assert_eq!(card_id.as_deref(), Some(golem.id.as_str()));
            assert_eq!(ability, "zap");
            assert_eq!(effect, "cardforge.modify-pool");
            assert_eq!(targets, &vec![TargetValue::Player { player: 0 }]);
        }
        _ => unreachable!(),
    }
    // Players see it in their log too, with words.
    let view = g.view(Viewer::Player(1)).unwrap();
    let line = view
        .log
        .iter()
        .find(|l| matches!(l.event, Event::EffectApplied { .. }))
        .expect("in the opponent's log");
    assert!(line.text.contains("Golem"), "{}", line.text);
}

#[test]
fn cards_keep_their_visual_effect_settings() {
    let w = World::new();
    let ok = w
        .card(
            "Golem",
            json!({"$visuals": {"played": {"off": true}, "abilities": {"zap": {"effect": w.bolt, "color": "#00ff00"}}}}),
        )
        .unwrap();
    assert_eq!(
        ok.values["$visuals"]["abilities"]["zap"]["color"],
        json!("#00ff00")
    );
    // Unknown effects and bad settings are refused.
    let err = w
        .card(
            "Bad",
            json!({"$visuals": {"played": {"effect": "00000000-0000-4000-8000-000000000000"}}}),
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("visual effect"), "{err}");
    let err = w
        .card("Bad", json!({"$visuals": {"played": {"speed": 100.0}}}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("speed"), "{err}");
    // Empty settings are not stored.
    let plain = w.card("Plain", json!({"$visuals": {}})).unwrap();
    assert!(!plain.values.contains_key("$visuals"));

    // The visual effect is in use by the card type and the card.
    let usages = setup::usages(w.p.db(), SetupKind::VisualEffect, &w.bolt).unwrap();
    assert!(usages.iter().any(|u| u.source_kind == "cardType"));
    assert!(usages.iter().any(|u| u.source_kind == "card"));
    assert!(setup::delete_item(&w.p, SetupKind::VisualEffect, &w.bolt, true).is_err());

    // Changing the card's type keeps its settings (they are not parked).
    let other = item(&w.p, SetupKind::CardType, "Other", json!({"fields": []}));
    let moved = cards::save(
        &w.p,
        CardInput::values_only(
            Some(ok.id.clone()),
            other,
            "Golem".into(),
            ok.values.clone(),
        ),
    )
    .unwrap();
    assert!(moved.values.contains_key("$visuals"));
    assert!(moved.parked.is_empty(), "{:?}", moved.parked);
}

#[test]
fn visual_effects_are_validated() {
    let w = World::new();
    let bad = |data: Value| {
        setup::save_item(
            &w.p,
            SetupKind::VisualEffect,
            ItemInput {
                id: None,
                name: "Bad".into(),
                data,
            },
        )
        .is_err()
    };
    assert!(bad(json!({"layers": [{"color": "orange"}]})));
    assert!(bad(json!({"layers": [{"durationMs": 10}]})));
    assert!(bad(json!({"layers": [{"kind": "laser"}]})));
    assert!(bad(json!({"layers": [{"count": 1000}]})));
    // Card type defaults are checked too.
    let err = setup::save_item(
        &w.p,
        SetupKind::CardType,
        ItemInput {
            id: None,
            name: "Spell".into(),
            data: json!({"visuals": {"destroyed": {"scale": 0.0}}}),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("size"), "{err}");
}

#[test]
fn demo_content_has_visual_effects() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Demo", "").unwrap();
    setup::demo::add(&p).unwrap();
    let snap = setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.visual_effects.len(), 7);
    let unit = snap.card_types.iter().find(|t| t.name == "Unit").unwrap();
    assert!(unit.data["visuals"]["played"]["effect"].is_string());
    let fireball = cards::list(
        p.db(),
        &cards::CardQuery {
            search: Some("fireball".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let fx = &fireball[0].values["$visuals"]["abilities"];
    let id = fx.as_object().unwrap().values().next().unwrap()["effect"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        snap.visual_effects
            .iter()
            .find(|v| v.id == id)
            .unwrap()
            .name,
        "Fireball"
    );
    // The demo can still be removed completely.
    let r = setup::demo::remove(&p, true).unwrap();
    assert!(r.kept.is_empty(), "{r:?}");
}
