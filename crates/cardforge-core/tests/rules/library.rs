//! The editor's ability library. The screen tests write every entry, filled
//! in for the demo game, to a fixture; here each one is saved on a card and
//! played, so no entry can be offered that the engine refuses.

use crate::world::{activate, check_replay, item, zone};
use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo, linked};
use serde_json::{json, Value};
use std::sync::Arc;

#[test]
fn every_library_ability_saves_and_plays() {
    let list: Vec<Value> =
        serde_json::from_str(include_str!("../fixtures/ability_library.json")).unwrap();
    assert!(list.len() > 30);
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Library", "").unwrap();
    demo::add(&p).unwrap();
    let field = "abilities";
    let ty = item(
        &p,
        SetupKind::CardType,
        "Tester",
        json!({"fields": [
            {"id": "health", "label": "Health", "kind": "number"},
            {"id": "attack", "label": "Attack", "kind": "number"},
            {"id": field, "label": "Abilities", "kind": "abilities"}
        ]}),
    );
    let save = |name: &str, abilities: Value| {
        cards::save(
            &p,
            CardInput {
                id: None,
                card_type_id: ty.clone(),
                name: name.into(),
                values: json!({"health": 9, "attack": 1, field: abilities})
                    .as_object()
                    .cloned()
                    .unwrap(),
                parked: None,
                template_id: None,
                layout: None,
            },
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .id
    };
    let names: Vec<String> = list
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_string())
        .collect();
    let ids: Vec<String> = list
        .iter()
        .map(|a| save(a["id"].as_str().unwrap(), json!([a])))
        .collect();
    let plain = save("Plain", json!([]));
    // Every entry can also be shared.
    let mut shared: Ability = serde_json::from_value(list[0].clone()).unwrap();
    shared.id = "shared".into();
    linked::save(&p, &shared).unwrap();

    // Some entries are for games with a board.
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.board = serde_json::from_value(
        json!({"layout": "lanes", "zone": "field", "columns": 7, "rows": 4}),
    )
    .unwrap();
    setup::save_rules(&p, &rules).unwrap();

    let state = State::load(&p.db().conn()).unwrap();
    assert!(setup::check(&state).is_empty());
    let def = Arc::new(GameDef::from_state(&state).unwrap());
    let mut deck: Vec<String> = ids.iter().cycle().take(60).cloned().collect();
    deck.extend(vec![plain.clone(); 5]);

    for (n, (card, name)) in ids.iter().zip(&names).enumerate() {
        let mut g = Game::new(
            def.clone(),
            MatchSetup {
                secondary: vec![],
                format: None,
                seed: n as u64 + 1,
                decks: vec![deck.clone(), deck.clone()],
                first_player: Some(0),
                developer_mode: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                board: None,
                background: Default::default(),
            },
        )
        .unwrap();
        settle(&mut g, name);
        // Something of each player to choose from, in play and discarded.
        for (p, to) in [(0, "field"), (1, "field"), (0, "discard"), (0, "hand")] {
            bring(&mut g, p, &plain, to);
            settle(&mut g, name);
        }
        let me = bring(&mut g, 0, card, "hand");
        for _ in 0..10 {
            if g.def()
                .phase_name(&g.def().rules.phases[g.state().phase].id)
                == "Main"
            {
                break;
            }
            g.apply(0, Command::NextPhase).unwrap();
            settle(&mut g, name);
        }
        g.apply(
            0,
            Command::PlayCard {
                instance: me,
                zone: None,
                onto: None,
                payment: vec![],
                pool_payment: Default::default(),
                face_down: false,
                materials: vec![],
                space: None,
                x: None,
            },
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        settle(&mut g, name);
        if list[n]["trigger"]["event"] == "activated" {
            activate(&mut g, 0, me, name);
            settle(&mut g, name);
        }
        for _ in 0..6 {
            if g.state().status != Status::Playing {
                break;
            }
            let p = g.state().active_player;
            while zone(&g, "hand", p).cards.len() > 10 {
                let instance = zone(&g, "hand", p).cards[0];
                g.apply(p, Command::Discard { instance }).unwrap();
                settle(&mut g, name);
            }
            g.apply(p, Command::EndTurn)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            settle(&mut g, name);
        }
        let did = format!("{} resolved", list[n]["name"].as_str().unwrap());
        let quiet = ["ongoing", "destroyed", "damaged"];
        if !quiet.contains(&list[n]["trigger"]["event"].as_str().unwrap()) {
            let view = g.view(Viewer::Developer).unwrap();
            let log: Vec<&str> = view.log.iter().map(|l| l.text.as_str()).collect();
            let log = log.join("\n");
            assert!(
                log.contains(&did),
                "{name}: \"{did}\" is not in the log:\n{log}"
            );
        }
        check_replay(&g);
    }
}

/// Answer every open question with the first options.
fn settle(g: &mut Game, name: &str) {
    for _ in 0..50 {
        let Some(c) = g.state().choice.clone() else {
            return;
        };
        let n = c.min.max(1).min(c.max) as usize;
        g.apply(
            c.player,
            Command::Choose {
                options: (0..n).collect(),
            },
        )
        .unwrap_or_else(|e| panic!("{name}, answering \"{}\": {e}", c.prompt));
    }
    panic!("{name}: asks forever");
}

/// Move a copy of a card from the player's deck or hand to a zone.
fn bring(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
    let id = ["deck", "hand"]
        .iter()
        .flat_map(|z| zone(g, z, p).cards.clone())
        .find(|i| g.state().instances[i].card_id == card)
        .expect("a copy left");
    g.apply(
        p,
        Command::MoveCard {
            instance: id,
            zone: to.into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    id
}
