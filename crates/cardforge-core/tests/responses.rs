//! Responding to the opponent's actions: priority and passing, Response
//! speed for card types and activated abilities, traps used from face down,
//! "negate", response windows at the end of a phase, both resolving styles,
//! auto-pass, replays, and that games with responses off are unchanged.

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
    spell: String,
    instant: String,
    trap: String,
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

fn fields() -> Value {
    json!([
        {"id": "health", "label": "Health", "kind": "number"},
        {"id": "abilities", "label": "Abilities", "kind": "abilities"}
    ])
}

impl World {
    /// `responses`: the rules' `turn.responses` object (or null for off).
    fn new(responses: Value) -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Responses", "").unwrap();
        let mut rules = json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"}
            ],
            "phases": [
                {"id": "main", "name": "Main"},
                {"id": "end", "name": "End", "responseWindow": true}
            ],
            "setup": {"startingHand": 0},
            "stateChecks": [{"field": "health", "atOrBelow": 0, "moveTo": "grave"}]
        });
        if !responses.is_null() {
            rules["turn"] = json!({ "responses": responses });
        }
        let rules: GameRules = serde_json::from_value(rules).unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}}),
        );
        let spell = item(
            &p,
            SetupKind::CardType,
            "Spell",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}, "afterPlay": "grave"}),
        );
        let instant = item(
            &p,
            SetupKind::CardType,
            "Instant",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}, "afterPlay": "grave", "speed": "response"}),
        );
        let trap = item(
            &p,
            SetupKind::CardType,
            "Trap",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}, "playFace": "down"}),
        );
        World {
            _dir: dir,
            p,
            unit,
            spell,
            instant,
            trap,
        }
    }

    fn card(&self, ty: &str, name: &str, values: Value) -> String {
        let values = values.as_object().cloned().unwrap_or_default();
        cards::save(
            &self.p,
            CardInput::values_only(None, ty.to_string(), name.into(), values),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .id
    }

    fn def(&self) -> Arc<GameDef> {
        let state = State::load(&self.p.db().conn()).unwrap();
        Arc::new(GameDef::from_state(&state).unwrap())
    }

    fn game(&self, a: &[(&str, usize)], b: &[(&str, usize)]) -> Game {
        let list = |d: &[(&str, usize)]| {
            d.iter()
                .flat_map(|(c, n)| vec![c.to_string(); *n])
                .collect::<Vec<_>>()
        };
        Game::new(
            self.def(),
            MatchSetup {
                board: None,
                format: None,
                secondary: vec![],
                seed: 5,
                decks: vec![list(a), list(b)],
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

    /// Zap: a Spell that deals 3 damage to an enemy Unit.
    fn zap(&self) -> String {
        self.card(
            &self.spell,
            "Zap",
            json!({"abilities": [{
                "id": "zap", "name": "Zap",
                "trigger": {"event": "played"},
                "targets": [{"key": "victim", "filter": {"owner": "opponent", "cardTypeId": self.unit}}],
                "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 3, "field": "health"}, "target": "victim"}]
            }]}),
        )
    }

    /// Cancel: an Instant that negates an opponent's ability and puts its
    /// card in the grave.
    fn cancel(&self) -> String {
        self.card(
            &self.instant,
            "Cancel",
            json!({"abilities": [{
                "id": "cancel", "name": "Cancel",
                "trigger": {"event": "played"},
                "steps": [{"do": "effect", "effect": "cardforge.negate", "params": {"moveTo": "grave"}}]
            }]}),
        )
    }

    /// Grunt: a Unit with 2 health and no abilities.
    fn grunt(&self) -> String {
        self.card(&self.unit, "Grunt", json!({"health": 2}))
    }
}

fn zone<'a>(g: &'a Game, id: &str, owner: usize) -> &'a ZoneState {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner == Some(owner))
        .unwrap()
}

fn fetch(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
    let id = *zone(g, "deck", p)
        .cards
        .iter()
        .find(|i| g.state().instances[i].card_id == card)
        .expect("card in deck");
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

fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

fn health(g: &Game, id: InstanceId) -> i64 {
    values::number_value(g.def(), &g.state().instances[&id], "health").unwrap()
}

fn priority(g: &Game) -> Option<usize> {
    g.state().priority.as_ref().map(|p| p.player)
}

fn log(g: &Game) -> Vec<String> {
    g.view(Viewer::Developer)
        .unwrap()
        .log
        .into_iter()
        .map(|l| l.text)
        .collect()
}

fn on() -> Value {
    json!({"enabled": true})
}

#[test]
fn responses_off_resolves_on_its_own() {
    let w = World::new(Value::Null);
    let zap = w.zap();
    let cancel = w.cancel();
    let grunt = w.grunt();
    let mut g = w.game(&[(&zap, 1)], &[(&grunt, 1), (&cancel, 1)]);
    let target = fetch(&mut g, 1, &grunt, "field");
    fetch(&mut g, 1, &cancel, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(priority(&g), None, "nobody is asked to respond");
    assert!(g.state().stack.is_empty());
    assert_eq!(zone_of(&g, target), "grave", "Zap resolved straight away");
    let err = g.apply(1, Command::Pass).unwrap_err().to_string();
    assert!(err.contains("nothing to respond to"), "{err}");
    let view = g.view(Viewer::Player(0)).unwrap();
    assert!(!view.responses && view.priority.is_none());
}

#[test]
fn an_instant_negates_a_spell() {
    let w = World::new(on());
    let zap = w.zap();
    let cancel = w.cancel();
    let grunt = w.grunt();
    let mut g = w.game(&[(&zap, 1), (&grunt, 1)], &[(&grunt, 1), (&cancel, 1)]);
    let target = fetch(&mut g, 1, &grunt, "field");
    let c = fetch(&mut g, 1, &cancel, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    let mine = fetch(&mut g, 0, &grunt, "hand");
    g.apply(0, Command::play(z, None)).unwrap();

    // Zap waits on the stack and Player 2, who holds an Instant, may respond.
    assert_eq!(priority(&g), Some(1));
    assert_eq!(g.state().stack.last().unwrap().ability.id, "zap");
    assert_eq!(health(&g, target), 2);
    let view = g.view(Viewer::Player(0)).unwrap();
    assert!(view.responses);
    assert_eq!(view.priority.as_ref().map(|p| p.player), Some(1));

    // Meanwhile nothing else may happen.
    let err = g.apply(0, Command::NextPhase).unwrap_err().to_string();
    assert!(
        err.contains("waiting for Player 2 to respond or pass"),
        "{err}"
    );
    let err = g
        .apply(0, Command::play(mine, None))
        .unwrap_err()
        .to_string();
    assert!(err.contains("Player 2 may respond now"), "{err}");
    let err = g.apply(0, Command::Pass).unwrap_err().to_string();
    assert!(err.contains("Player 2 may respond now, not you"), "{err}");

    // Player 2 responds. Player 1 has nothing to respond with and is
    // skipped, then Player 2 has nothing left: Cancel resolves first.
    g.apply(1, Command::play(c, None)).unwrap();
    assert_eq!(priority(&g), None);
    assert!(g.state().stack.is_empty());
    assert_eq!(health(&g, target), 2, "Zap did nothing");
    assert_eq!(zone_of(&g, z), "grave");
    assert_eq!(zone_of(&g, c), "grave");
    assert!(
        log(&g)
            .iter()
            .any(|l| l == "Zap did nothing: it was negated."),
        "{:?}",
        log(&g)
    );
}

#[test]
fn passing_lets_the_ability_resolve() {
    let w = World::new(on());
    let zap = w.zap();
    let cancel = w.cancel();
    let grunt = w.grunt();
    let mut g = w.game(&[(&zap, 1)], &[(&grunt, 1), (&cancel, 1)]);
    let target = fetch(&mut g, 1, &grunt, "field");
    let c = fetch(&mut g, 1, &cancel, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(priority(&g), Some(1));
    g.apply(1, Command::Pass).unwrap();
    assert_eq!(zone_of(&g, target), "grave", "Zap resolved");
    assert_eq!(zone_of(&g, c), "hand");
    assert!(log(&g).iter().any(|l| l == "Player 2 passed."));
}

#[test]
fn normal_speed_cards_cannot_respond() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let zap = w.zap();
    let grunt = w.grunt();
    let mut g = w.game(&[(&zap, 1)], &[(&grunt, 2), (&zap, 1)]);
    fetch(&mut g, 1, &grunt, "field");
    let theirs = fetch(&mut g, 1, &zap, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(priority(&g), Some(1), "without auto-pass everyone is asked");
    let err = g
        .apply(1, Command::play(theirs, None))
        .unwrap_err()
        .to_string();
    assert!(err.contains("only Response-speed"), "{err}");
    // Without auto-pass Player 1 is asked too, after Player 2 passes.
    g.apply(1, Command::Pass).unwrap();
    assert_eq!(priority(&g), Some(0));
    g.apply(0, Command::Pass).unwrap();
    assert_eq!(priority(&g), None);
    assert!(g.state().stack.is_empty());
}

#[test]
fn a_quick_ability_answers_damage() {
    let w = World::new(on());
    let zap = w.zap();
    let bulwark = w.card(
        &w.unit,
        "Bulwark",
        json!({"health": 2, "abilities": [{
            "id": "brace", "name": "Brace",
            "trigger": {"event": "activated", "speed": "response"},
            "cost": {"tap": true},
            "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "health", "amount": 2}}]
        }]}),
    );
    let mut g = w.game(&[(&zap, 1)], &[(&bulwark, 1)]);
    let b = fetch(&mut g, 1, &bulwark, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(priority(&g), Some(1), "Bulwark can still Brace");
    let card = g
        .view(Viewer::Player(1))
        .unwrap()
        .zones
        .into_iter()
        .flat_map(|z| z.cards.into_iter().flatten())
        .find(|c| c.instance == b)
        .unwrap();
    assert_eq!(card.activated[0].speed, Speed::Response);
    g.apply(
        1,
        Command::Activate {
            instance: b,
            ability: "brace".into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        },
    )
    .unwrap();
    // Brace resolved first (+2), then Zap (-3): 2 + 2 - 3 = 1.
    assert!(g.state().stack.is_empty());
    assert_eq!(health(&g, b), 1);
    assert_eq!(zone_of(&g, b), "field");
}

#[test]
fn normal_abilities_wait_for_their_turn() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let zap = w.zap();
    let slow = w.card(
        &w.unit,
        "Slowpoke",
        json!({"health": 2, "abilities": [{
            "id": "grow", "name": "Grow",
            "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "health", "amount": 2}}]
        }]}),
    );
    let mut g = w.game(&[(&zap, 1)], &[(&slow, 1)]);
    let s = fetch(&mut g, 1, &slow, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    let err = g
        .apply(
            1,
            Command::Activate {
                instance: s,
                ability: "grow".into(),
                payment: vec![],
                pool_payment: Default::default(),
                x: None,
            },
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("only Response-speed"), "{err}");
}

#[test]
fn a_trap_springs_from_face_down() {
    let w = World::new(on());
    let zap = w.zap();
    let grunt = w.grunt();
    let pit = w.card(
        &w.trap,
        "Pitfall",
        json!({"abilities": [{
            "id": "spring", "name": "Spring",
            "trigger": {"event": "activated", "speed": "response", "fromFaceDown": true},
            "targets": [{"key": "victim", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [
                {"do": "effect", "effect": "cardforge.destroy", "target": "victim"},
                {"do": "effect", "effect": "cardforge.destroy", "target": "this"}
            ]
        }]}),
    );
    let mut g = w.game(&[(&grunt, 1), (&zap, 1)], &[(&pit, 1), (&grunt, 1)]);
    // Player 2 sets the trap face down (a developer match lets them act now).
    let t = fetch(&mut g, 1, &pit, "hand");
    g.apply(
        1,
        Command::PlayCard {
            materials: vec![],
            space: None,
            instance: t,
            zone: None,
            onto: None,
            payment: vec![],
            pool_payment: Default::default(),
            face_down: true,
            x: None,
        },
    )
    .unwrap();
    assert!(g.state().instances[&t].face_down);
    // Player 1 sees no ability on the face-down card, Player 2 sees Spring.
    let card_of = |g: &Game, viewer: usize| {
        g.view(Viewer::Player(viewer))
            .unwrap()
            .zones
            .into_iter()
            .flat_map(|z| z.cards.into_iter().flatten())
            .find(|c| c.instance == t)
            .unwrap()
    };
    assert!(card_of(&g, 0).activated.is_empty());
    assert_eq!(card_of(&g, 1).activated[0].id, "spring");
    assert!(card_of(&g, 1).activated[0].from_face_down);

    let mine = fetch(&mut g, 0, &grunt, "field");
    fetch(&mut g, 1, &grunt, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(priority(&g), Some(1), "the trap can be sprung");
    g.apply(
        1,
        Command::Activate {
            instance: t,
            ability: "spring".into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        },
    )
    .unwrap();
    assert!(!g.state().instances[&t].face_down, "springing reveals it");
    // Face up, Spring could be used again, so Player 2 is asked once more.
    assert_eq!(priority(&g), Some(1));
    g.apply(1, Command::Pass).unwrap();
    assert_eq!(
        zone_of(&g, mine),
        "grave",
        "the trap destroyed Player 1's unit"
    );
    assert_eq!(zone_of(&g, t), "grave", "and itself");
}

#[test]
fn whole_chain_resolves_after_one_round_of_passing() {
    let both = |mode: &str| {
        let w = World::new(json!({"enabled": true, "resolve": mode, "autoPass": false}));
        let zap = w.zap();
        let cancel = w.cancel();
        let grunt = w.grunt();
        let mut g = w.game(&[(&zap, 1)], &[(&grunt, 1), (&cancel, 1)]);
        fetch(&mut g, 1, &grunt, "field");
        let c = fetch(&mut g, 1, &cancel, "hand");
        let z = fetch(&mut g, 0, &zap, "hand");
        g.apply(0, Command::play(z, None)).unwrap();
        g.apply(1, Command::play(c, None)).unwrap();
        // Cancel's ability is on top; Player 1 is asked first.
        assert_eq!(priority(&g), Some(0));
        g.apply(0, Command::Pass).unwrap();
        g.apply(1, Command::Pass).unwrap();
        g
    };
    let g = both("wholeChain");
    assert!(g.state().stack.is_empty(), "everything resolved");
    assert_eq!(priority(&g), None);

    let g = both("oneAtATime");
    // Cancel resolved and negated Zap; Zap's "after it is played" entry
    // needs no answer, so the stack empties as well, but with Zap still
    // waiting it would have asked again.
    assert!(g.state().stack.is_empty());
}

#[test]
fn one_at_a_time_asks_again_before_the_next_item() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let zap = w.zap();
    let grunt = w.grunt();
    let bulwark = w.card(
        &w.unit,
        "Bulwark",
        json!({"health": 2, "abilities": [{
            "id": "brace", "name": "Brace",
            "trigger": {"event": "activated", "speed": "response"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "health", "amount": 2}}]
        }]}),
    );
    let mut g = w.game(&[(&zap, 1)], &[(&bulwark, 1), (&grunt, 1)]);
    let b = fetch(&mut g, 1, &bulwark, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    let brace = || Command::Activate {
        instance: b,
        ability: "brace".into(),
        payment: vec![],
        pool_payment: Default::default(),
        x: None,
    };
    g.apply(1, brace()).unwrap();
    g.apply(0, Command::Pass).unwrap();
    g.apply(1, Command::Pass).unwrap();
    // Brace resolved; Zap is still waiting and everyone is asked again.
    assert_eq!(health(&g, b), 4);
    assert_eq!(g.state().stack.last().unwrap().ability.id, "zap");
    assert_eq!(priority(&g), Some(1));
    g.apply(1, Command::Pass).unwrap();
    g.apply(0, Command::Pass).unwrap();
    assert!(g.state().stack.is_empty());
    assert_eq!(health(&g, b), 1);
}

#[test]
fn end_of_phase_window() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let grunt = w.grunt();
    let mut g = w.game(&[(&grunt, 3)], &[(&grunt, 3)]);
    // Main has no window: moving on is immediate.
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(g.state().phase, 1);
    assert_eq!(priority(&g), None);
    // End has a window: Player 2, then Player 1, may act before it ends.
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().turn, 1);
    assert_eq!(priority(&g), Some(1));
    g.apply(1, Command::Pass).unwrap();
    assert_eq!(priority(&g), Some(0));
    g.apply(0, Command::Pass).unwrap();
    assert_eq!(priority(&g), None);
    assert_eq!(g.state().turn, 2, "the turn ended once both passed");
    assert_eq!(g.state().active_player, 1);
}

#[test]
fn end_of_phase_window_with_auto_pass_and_a_response() {
    let w = World::new(on());
    let grunt = w.grunt();
    let cancel = w.cancel();
    let zap = w.zap();
    let mut g = w.game(&[(&grunt, 3)], &[(&cancel, 1), (&grunt, 2), (&zap, 1)]);
    // Nobody can respond: End turn runs straight through.
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().turn, 2);
    g.apply(1, Command::EndTurn).unwrap();
    assert_eq!(g.state().turn, 3);

    // Player 2 holds an Instant: the end-of-turn window waits for them.
    let c = fetch(&mut g, 1, &cancel, "hand");
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!((g.state().turn, priority(&g)), (3, Some(1)));
    // They play it (it negates nothing) and the turn then carries on.
    g.apply(1, Command::play(c, None)).unwrap();
    assert_eq!(zone_of(&g, c), "grave");
    assert!(log(&g).iter().any(|l| l == "There was nothing to negate."));
    assert_eq!(g.state().turn, 4, "End turn continued after the response");
}

#[test]
fn response_matches_replay() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let zap = w.zap();
    let cancel = w.cancel();
    let grunt = w.grunt();
    let mut g = w.game(&[(&zap, 1)], &[(&grunt, 1), (&cancel, 1)]);
    fetch(&mut g, 1, &grunt, "field");
    let c = fetch(&mut g, 1, &cancel, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    g.apply(1, Command::play(c, None)).unwrap();
    g.apply(0, Command::Pass).unwrap();
    g.apply(1, Command::Pass).unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    let json = serde_json::to_string(g.record()).unwrap();
    let record: MatchRecord = serde_json::from_str(&json).unwrap();
    let again = Game::replay(w.def(), &record).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn negate_respects_whose_and_card_type() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let grunt = w.grunt();
    // Player 1's own Instant that only negates an opponent's Spell.
    let picky = w.card(
        &w.instant,
        "Picky",
        json!({"abilities": [{
            "id": "picky", "name": "Picky",
            "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.negate", "params": {"cardType": w.spell}}]
        }]}),
    );
    let zap = w.zap();
    let mut g = w.game(&[(&zap, 1), (&picky, 1)], &[(&grunt, 1)]);
    let target = fetch(&mut g, 1, &grunt, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    let p = fetch(&mut g, 0, &picky, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    g.apply(1, Command::Pass).unwrap();
    assert_eq!(priority(&g), Some(0));
    // Player 1 answers their own Zap: "opponent" (the default) refuses.
    g.apply(0, Command::play(p, None)).unwrap();
    g.apply(1, Command::Pass).unwrap();
    g.apply(0, Command::Pass).unwrap();
    assert!(
        log(&g)
            .iter()
            .any(|l| l == "Zap is not an opponent's, so it was not negated."),
        "{:?}",
        log(&g)
    );
    // Zap is still waiting, and resolves once both pass.
    g.apply(1, Command::Pass).unwrap();
    g.apply(0, Command::Pass).unwrap();
    assert_eq!(zone_of(&g, target), "grave");
}

#[test]
fn the_opponents_view_hides_what_could_respond() {
    let w = World::new(on());
    let zap = w.zap();
    let cancel = w.cancel();
    let grunt = w.grunt();
    let mut g = w.game(&[(&zap, 1)], &[(&grunt, 1), (&cancel, 1)]);
    fetch(&mut g, 1, &grunt, "field");
    let c = fetch(&mut g, 1, &cancel, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    let view = serde_json::to_string(&g.view(Viewer::Player(0)).unwrap()).unwrap();
    assert!(
        !view.contains(&cancel),
        "Player 1 cannot see Cancel's identity"
    );
    assert!(!view.contains(&format!("\"instance\":{c}")));
}

#[test]
fn abilities_that_trigger_together_do_not_respond_to_each_other() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let twin = w.card(
        &w.unit,
        "Twin",
        json!({"health": 1, "abilities": [
            {"id": "a", "name": "First", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "health", "amount": 1}}]},
            {"id": "b", "name": "Second", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "health", "amount": 1}}]}
        ]}),
    );
    let zap = w.zap();
    let cancel = w.cancel();
    let mut g = w.game(&[(&twin, 1)], &[(&cancel, 1), (&zap, 1)]);
    let t = fetch(&mut g, 0, &twin, "hand");
    let c = fetch(&mut g, 1, &cancel, "hand");
    g.apply(0, Command::play(t, None)).unwrap();
    assert_eq!(g.state().stack.len(), 2);
    assert!(g.state().stack.iter().all(|e| e.responds_to.is_none()));
    // A real response does record what it answers.
    g.apply(1, Command::play(c, None)).unwrap();
    let top = g.state().stack.last().unwrap();
    assert_eq!(top.ability.id, "cancel");
    assert_eq!(top.responds_to, Some(g.state().stack[1].id));
}

#[test]
fn always_ask_turns_auto_pass_off_for_one_match() {
    let w = World::new(on());
    let grunt = w.grunt();
    let mut g = w.game(&[(&grunt, 3)], &[(&grunt, 3)]);
    // With auto-pass, nobody holding a response is skipped.
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().turn, 2);

    let mut setup = g.record().setup.clone();
    setup.always_ask = true;
    let mut g = Game::new(w.def(), setup).unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(
        (g.state().turn, priority(&g)),
        (1, Some(1)),
        "Player 2 is asked even with nothing to play"
    );
    g.apply(1, Command::Pass).unwrap();
    g.apply(0, Command::Pass).unwrap();
    assert_eq!(g.state().turn, 2);
}

#[test]
fn the_computer_answers_a_spell_that_would_destroy_its_unit() {
    use cardforge_core::engine::ai::{AiLevel, AiPlayer};
    let w = World::new(on());
    let zap = w.zap();
    let cancel = w.cancel();
    let grunt = w.grunt();
    let mut g = w.game(&[(&zap, 1), (&grunt, 1)], &[(&grunt, 1), (&cancel, 1)]);
    fetch(&mut g, 1, &grunt, "field");
    let c = fetch(&mut g, 1, &cancel, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    if g.state().choice.is_some() {
        g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    }
    assert_eq!(priority(&g), Some(1));
    let mut full = cardforge_core::setup::opponents::AiOpponentData::default();
    full.thinking.reply = Some(cardforge_core::setup::opponents::ReplyThinking::Full);
    let full = cardforge_core::setup::opponents::OpponentSnapshot {
        id: "p".into(),
        name: "Professor".into(),
        data: full,
    };
    for level in ["Normal", "full reply thinking"] {
        let decks = &g.record().setup.decks;
        let ai = AiPlayer {
            time_limit: false,
            ..if level == "Normal" {
                AiPlayer::new(g.def(), 1, AiLevel::Normal, decks)
            } else {
                AiPlayer::with_opponent(g.def(), 1, &full, decks)
            }
        };
        let mv = ai.choose(&g).expect("Player 2 may respond");
        assert!(
            matches!(mv.command, Command::PlayCard { instance, .. } if instance == c),
            "{level:?} should play Cancel, chose {:?}",
            mv.command
        );
    }
}

#[test]
fn a_response_in_the_end_of_phase_window_can_be_answered() {
    let w = World::new(json!({"enabled": true, "autoPass": false}));
    let grunt = w.grunt();
    let cancel = w.cancel();
    let mut g = w.game(&[(&grunt, 3)], &[(&cancel, 1), (&grunt, 2)]);
    let c = fetch(&mut g, 1, &cancel, "hand");
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(priority(&g), Some(1));
    g.apply(1, Command::play(c, None)).unwrap();
    // Player 1 may answer it, then it resolves.
    assert_eq!(priority(&g), Some(0));
    g.apply(0, Command::Pass).unwrap();
    g.apply(1, Command::Pass).unwrap();
    assert!(g.state().stack.is_empty());
    // The window opens again before the phase ends.
    assert_eq!(g.state().turn, 1);
    assert_eq!(priority(&g), Some(1));
    g.apply(1, Command::Pass).unwrap();
    g.apply(0, Command::Pass).unwrap();
    assert_eq!(g.state().turn, 2);
}
