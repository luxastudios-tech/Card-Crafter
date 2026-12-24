//! Draw rules (automatic or manual draw, the draw limit) and face-down
//! rules (per card type, per keyword, turned off, revealing).

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};
use std::sync::Arc;

struct World {
    _dir: tempfile::TempDir,
    p: Project,
    unit: String,
    trap: String,
    hidden: String,
}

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

impl World {
    /// `rules` is merged into a small two-phase game.
    fn new(rules: Value) -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Draws", "").unwrap();
        let mut base = json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"}
            ],
            "phases": [{"id": "draw", "name": "Draw"}, {"id": "main", "name": "Main"}],
            "setup": {"startingHand": 2, "firstTurnDraw": true}
        });
        let (b, r) = (base.as_object_mut().unwrap(), rules.as_object().unwrap());
        for (k, v) in r {
            if let (Some(Value::Object(old)), Value::Object(new)) = (b.get_mut(k), v) {
                for (k2, v2) in new {
                    old.insert(k2.clone(), v2.clone());
                }
            } else {
                b.insert(k.clone(), v.clone());
            }
        }
        let rules: GameRules = serde_json::from_value(base).unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let fields = json!([{"id": "kw", "label": "Keywords", "kind": "keywords"}]);
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({"fields": fields, "restrictions": {"playZones": ["field"]}}),
        );
        let trap = item(
            &p,
            SetupKind::CardType,
            "Trap",
            json!({"fields": fields, "restrictions": {"playZones": ["field"]}, "playFace": "down"}),
        );
        let hidden = item(
            &p,
            SetupKind::Keyword,
            "Hidden",
            json!({"description": "Played face down.", "playFace": "down"}),
        );
        World {
            _dir: dir,
            p,
            unit,
            trap,
            hidden,
        }
    }

    fn card(&self, ty: &str, name: &str, values: Value) -> String {
        let values = values.as_object().cloned().unwrap_or_default();
        cards::save(
            &self.p,
            CardInput::values_only(None, ty.to_string(), name.into(), values),
        )
        .unwrap()
        .id
    }

    fn game(&self, deck: &[&String], developer: bool) -> Game {
        let deck: Vec<String> = deck.iter().map(|s| s.to_string()).collect();
        let state = State::load(&self.p.db().conn()).unwrap();
        Game::new(
            Arc::new(GameDef::from_state(&state).unwrap()),
            MatchSetup {
                board: None,
                format: None,
                secondary: vec![],
                seed: 1,
                decks: vec![deck.clone(), deck],
                first_player: Some(0),
                developer_mode: developer,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                background: Default::default(),
            },
        )
        .unwrap()
    }
}

fn hand(g: &Game, p: usize) -> usize {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == "hand" && z.owner == Some(p))
        .unwrap()
        .cards
        .len()
}

fn err(r: Result<Vec<Event>, EngineError>) -> String {
    match r {
        Err(e) => e.to_string(),
        Ok(_) => panic!("expected the command to be refused"),
    }
}

#[test]
fn automatic_draw_is_unchanged_and_players_cannot_draw_more() {
    let w = World::new(json!({}));
    let c = w.card(&w.unit, "Grunt", json!({}));
    let mut g = w.game(&[&c; 10], false);
    assert_eq!(hand(&g, 0), 3, "starting hand plus the automatic draw");
    let v = g.view(Viewer::Player(0)).unwrap();
    assert_eq!(v.draw.mode, DrawMode::Automatic);
    assert!(!v.actions.unwrap().draw);
    assert!(err(g.apply(0, Command::DrawCard)).contains("automatically"));
}

#[test]
fn manual_draw_respects_the_limit_and_the_draw_phase() {
    let w = World::new(json!({"turn": {"drawMode": "manual", "drawPerTurn": 2}}));
    let c = w.card(&w.unit, "Grunt", json!({}));
    let mut g = w.game(&[&c; 10], false);
    assert_eq!(hand(&g, 0), 2, "nothing is drawn on its own");
    let v = g.view(Viewer::Player(0)).unwrap();
    assert_eq!((v.draw.limit, v.draw.left), (2, 2));
    assert!(v.actions.unwrap().draw);
    assert!(!g.view(Viewer::Player(1)).unwrap().actions.unwrap().draw);
    assert!(g.apply(1, Command::DrawCard).is_err(), "not their turn");

    g.apply(0, Command::DrawCard).unwrap();
    g.apply(0, Command::DrawCard).unwrap();
    assert_eq!(hand(&g, 0), 4);
    assert!(err(g.apply(0, Command::DrawCard)).contains("draw limit is 2"));
    assert_eq!(g.view(Viewer::Player(0)).unwrap().draw.left, 0);

    // Next turn the count starts over; outside the draw phase it is refused.
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::NextPhase).unwrap();
    assert!(err(g.apply(1, Command::DrawCard)).contains("Draw phase"));
}

#[test]
fn manual_draw_draws_the_rest_when_required_or_skips_it() {
    let w = World::new(json!({"turn": {"drawMode": "manual", "drawPerTurn": 2}}));
    let c = w.card(&w.unit, "Grunt", json!({}));
    let mut g = w.game(&[&c; 10], false);
    g.apply(0, Command::DrawCard).unwrap();
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(hand(&g, 0), 4, "the card left is drawn when the phase ends");
    let log = g.view(Viewer::Player(0)).unwrap().log;
    assert!(log.iter().any(|l| l.text.contains("draws the 1 card left")));

    let w = World::new(
        json!({"turn": {"drawMode": "manual", "drawPerTurn": 2, "drawRequired": false}}),
    );
    let c = w.card(&w.unit, "Grunt", json!({}));
    let mut g = w.game(&[&c; 10], false);
    g.apply(0, Command::DrawCard).unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(hand(&g, 0), 3, "a draw up to the limit is optional");
}

#[test]
fn first_turn_skip_applies_to_manual_draw() {
    let w = World::new(json!({"turn": {"drawMode": "manual"}, "setup": {"firstTurnDraw": false}}));
    let c = w.card(&w.unit, "Grunt", json!({}));
    let mut g = w.game(&[&c; 10], false);
    assert!(err(g.apply(0, Command::DrawCard)).contains("draw limit is 0"));
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(hand(&g, 0), 2);
    g.apply(1, Command::DrawCard).unwrap();
    assert_eq!(hand(&g, 1), 3);
}

#[test]
fn manual_draw_replays_the_same() {
    let w = World::new(json!({"turn": {"drawMode": "manual"}}));
    let c = w.card(&w.unit, "Grunt", json!({}));
    let mut g = w.game(&[&c; 10], false);
    g.apply(0, Command::DrawCard).unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    let state = State::load(&w.p.db().conn()).unwrap();
    let def = Arc::new(GameDef::from_state(&state).unwrap());
    let again = Game::replay(def, g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn card_types_decide_how_cards_are_played() {
    let w = World::new(json!({}));
    let unit = w.card(&w.unit, "Grunt", json!({}));
    let trap = w.card(&w.trap, "Pit", json!({}));
    let mut g = w.game(&[&unit, &trap, &unit, &trap], false);
    let mine = |g: &Game, card: &str| {
        let hand = g
            .state()
            .zones
            .iter()
            .position(|z| z.zone_id == "hand" && z.owner == Some(0))
            .unwrap();
        *g.state().zones[hand]
            .cards
            .iter()
            .find(|i| g.state().instances[i].card_id == card)
            .unwrap()
    };
    let v = g.view(Viewer::Player(0)).unwrap();
    let acts = v.actions.unwrap();
    let face = |id| acts.play.iter().find(|p| p.instance == id).unwrap().face;
    assert_eq!(face(mine(&g, &unit)), PlayFace::Up);
    assert_eq!(face(mine(&g, &trap)), PlayFace::Down);

    let u = mine(&g, &unit);
    let mut down = Command::play(u, None);
    if let Command::PlayCard { face_down, .. } = &mut down {
        *face_down = true;
    }
    assert!(err(g.apply(0, down)).contains("Unit cards are played face up"));
    g.apply(0, Command::play(u, None)).unwrap();
    assert!(!g.state().instances[&u].face_down);

    let t = mine(&g, &trap);
    g.apply(0, Command::play(t, None)).unwrap();
    assert!(
        g.state().instances[&t].face_down,
        "a Trap always goes face down"
    );
    let them = g.view(Viewer::Player(1)).unwrap();
    let seen = them
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|c| c.instance == t)
        .unwrap();
    assert!(seen.hidden, "the opponent cannot see it");
}

#[test]
fn a_keyword_overrides_the_card_type() {
    let w = World::new(json!({}));
    let sneaky = w.card(&w.unit, "Sneaky", json!({"kw": [w.hidden]}));
    let mut g = w.game(&[&sneaky; 4], false);
    let id = g.view(Viewer::Player(0)).unwrap().actions.unwrap().play[0].instance;
    g.apply(0, Command::play(id, None)).unwrap();
    assert!(g.state().instances[&id].face_down);
}

#[test]
fn face_down_can_be_turned_off() {
    let w = World::new(json!({"faceDown": {"enabled": false}}));
    let trap = w.card(&w.trap, "Pit", json!({}));
    let mut g = w.game(&[&trap; 4], false);
    let v = g.view(Viewer::Player(0)).unwrap();
    assert!(!v.reveal);
    let p = &v.actions.unwrap().play[0];
    assert_eq!(p.face, PlayFace::Up);
    g.apply(0, Command::play(p.instance, None)).unwrap();
    assert!(!g.state().instances[&p.instance].face_down);
}

#[test]
fn players_reveal_their_own_face_down_cards() {
    let w = World::new(json!({}));
    let trap = w.card(&w.trap, "Pit", json!({}));
    let mut g = w.game(&[&trap; 6], false);
    let id = g.view(Viewer::Player(0)).unwrap().actions.unwrap().play[0].instance;
    g.apply(0, Command::play(id, None)).unwrap();
    let acts = g.view(Viewer::Player(0)).unwrap().actions.unwrap();
    assert_eq!(acts.reveal, vec![id]);
    g.apply(0, Command::EndTurn).unwrap();
    assert!(
        g.apply(1, Command::Reveal { instance: id }).is_err(),
        "only its controller may reveal it"
    );
    assert!(
        g.apply(0, Command::Reveal { instance: id }).is_err(),
        "only on their own turn"
    );
    g.apply(1, Command::EndTurn).unwrap();
    g.apply(0, Command::Reveal { instance: id }).unwrap();
    assert!(!g.state().instances[&id].face_down);
    let log = g.view(Viewer::Player(1)).unwrap().log;
    assert!(log
        .iter()
        .any(|l| l.text.contains("Pit") && l.text.contains("face up")));
    assert!(g.apply(0, Command::Reveal { instance: id }).is_err());
}

#[test]
fn revealing_can_be_left_to_abilities() {
    let w = World::new(json!({"faceDown": {"reveal": false}}));
    let trap = w.card(&w.trap, "Pit", json!({}));
    let mut g = w.game(&[&trap; 6], false);
    let id = g.view(Viewer::Player(0)).unwrap().actions.unwrap().play[0].instance;
    g.apply(0, Command::play(id, None)).unwrap();
    assert!(g
        .view(Viewer::Player(0))
        .unwrap()
        .actions
        .unwrap()
        .reveal
        .is_empty());
    assert!(err(g.apply(0, Command::Reveal { instance: id }))
        .contains("only be turned face up by abilities"));
}
