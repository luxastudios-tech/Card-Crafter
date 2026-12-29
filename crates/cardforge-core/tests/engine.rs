//! Game engine: match setup, turns and phases, drawing, resource generation,
//! playing cards with summoning requirements and costs, state checks, win
//! conditions, hidden information and replays. Runs on the demo game.

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use serde_json::json;
use std::sync::Arc;

const ENERGY: &str = "cf0de002-0000-4000-8000-000000000001";
const HEALTH: &str = "cf0de002-0000-4000-8000-000000000002";
const PAY_ENERGY: &str = "cf0de005-0000-4000-8000-000000000001";
const FIRE: &str = "cf0de003-0000-4000-8000-000000000001";
const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";
const TIDE_WARDEN: &str = "cf0de007-0000-4000-8000-000000000003";
const STONE_BRUTE: &str = "cf0de007-0000-4000-8000-000000000005";
const FIREBALL: &str = "cf0de007-0000-4000-8000-000000000006";

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
}

impl Fixture {
    /// The demo turned back into an Energy game (cards cost Energy, a
    /// starting hand of 5), so the engine tests below keep testing summoning
    /// requirements and resource costs. See `Fixture::demo` for the demo as
    /// it ships, with lands.
    fn new() -> Fixture {
        let f = Fixture::demo();
        f.edit_rules(|r| r.setup.starting_hand = 5);
        let conn = f.project.db().conn();
        let state = State::load(&conn).unwrap();
        drop(conn);
        for (item, t) in &state.card_types {
            if !t.fields.iter().any(|x| x.id == "cost") {
                continue;
            }
            let mut t = t.clone();
            for x in &mut t.fields {
                if x.id == "cost" {
                    x.kind = FieldKind::Cost;
                }
            }
            t.requirement_ids.insert(0, PAY_ENERGY.into());
            setup::save_item(
                &f.project,
                SetupKind::CardType,
                setup::ItemInput {
                    id: Some(item.id.clone()),
                    name: item.name.clone(),
                    data: serde_json::to_value(&t).unwrap(),
                },
            )
            .unwrap();
        }
        for c in state.cards.iter().filter(|c| c.values.contains_key("cost")) {
            let total: i64 = c.values["cost"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(|v| v.as_i64())
                .sum();
            let mut values = c.values.clone();
            values.insert("cost".into(), json!({ ENERGY: total }));
            cardforge_core::setup::cards::save(
                &f.project,
                cardforge_core::setup::cards::CardInput::values_only(
                    Some(c.id.clone()),
                    c.card_type_id.clone(),
                    c.name.clone(),
                    values,
                ),
            )
            .unwrap_or_else(|e| panic!("{}: {e}", c.name));
        }
        f
    }

    /// The demo as it ships: lands, element costs, Units that tap to attack.
    fn demo() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "Engine Test", "").unwrap();
        demo::add(&project).unwrap();
        Fixture { _dir: dir, project }
    }

    fn def(&self) -> Arc<GameDef> {
        let state = State::load(&self.project.db().conn()).unwrap();
        Arc::new(GameDef::from_state(&state).unwrap())
    }

    fn edit_rules(&self, f: impl FnOnce(&mut GameRules)) {
        let mut rules = setup::get_rules(self.project.db()).unwrap();
        f(&mut rules);
        setup::save_rules(&self.project, &rules).unwrap();
    }
}

fn deck(card: &str, n: usize) -> Vec<String> {
    vec![card.to_string(); n]
}

fn setup(a: Vec<String>, b: Vec<String>, dev: bool) -> MatchSetup {
    MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 7,
        decks: vec![a, b],
        first_player: Some(0),
        developer_mode: dev,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        background: Default::default(),
    }
}

fn zone<'a>(g: &'a Game, id: &str, owner: usize) -> &'a ZoneState {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner == Some(owner))
        .unwrap()
}

fn res(g: &Game, p: usize, r: &str) -> i64 {
    g.state().players[p].resources[r]
}

fn hand_card(g: &Game, p: usize, card: &str) -> InstanceId {
    *zone(g, "hand", p)
        .cards
        .iter()
        .find(|i| g.state().instances[i].card_id == card)
        .expect("card in hand")
}

#[test]
fn match_starts_from_the_rules() {
    let f = Fixture::new();
    let g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    let s = g.state();
    assert_eq!(s.players.len(), 2);
    assert_eq!(s.turn, 1);
    assert_eq!(s.active_player, 0);
    assert_eq!(s.status, Status::Playing);
    // Starting hand of 5; the first player does not draw on turn 1.
    assert_eq!(zone(&g, "hand", 0).cards.len(), 5);
    assert_eq!(zone(&g, "hand", 1).cards.len(), 5);
    assert_eq!(zone(&g, "deck", 0).cards.len(), 7);
    // Energy: starts at 0 and the first player gains 2 in the Start phase.
    assert_eq!(res(&g, 0, ENERGY), 2);
    assert_eq!(res(&g, 1, ENERGY), 0);
    assert_eq!(res(&g, 0, HEALTH), 20);
    assert_eq!(s.players[0].pools[FIRE], 0);
    // Every instance is where its zone says.
    for (id, inst) in &s.instances {
        assert!(s.zones[inst.zone].cards.contains(id));
    }
    assert_eq!(s.instances.len(), 24);
}

#[test]
fn turns_phases_drawing_and_generation() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    assert_eq!(g.view(Viewer::Player(0)).unwrap().phase.id, "start");
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(g.view(Viewer::Player(0)).unwrap().phase.name, "Draw");
    // Only the active player acts outside developer mode.
    assert_eq!(
        g.apply(1, Command::NextPhase),
        Err(EngineError::NotYourTurn)
    );
    g.apply(0, Command::EndTurn).unwrap();
    let s = g.state();
    assert_eq!((s.turn, s.active_player, s.phase), (2, 1, 0));
    // Player 2 gained Energy and drew in the first phase (the default draw phase).
    assert_eq!(res(&g, 1, ENERGY), 2);
    assert_eq!(zone(&g, "hand", 1).cards.len(), 6);
    g.apply(1, Command::EndTurn).unwrap();
    assert_eq!(res(&g, 0, ENERGY), 4);
    assert_eq!(zone(&g, "hand", 0).cards.len(), 6);
}

#[test]
fn draw_phase_setting_moves_the_draw() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.turn.draw_phase = "draw".into();
        r.setup.first_turn_draw = true;
    });
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 5);
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 6);
}

#[test]
fn playing_a_card_pays_its_cost() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    let scout = hand_card(&g, 0, EMBER_SCOUT);
    let plan = g.check_play(0, scout, None).unwrap();
    assert_eq!(plan.payments.get(ENERGY), Some(&1));
    assert_eq!(
        plan.to,
        ZoneRef {
            zone: "field".into(),
            owner: Some(0)
        }
    );
    let events = g.apply(0, Command::play(scout, None)).unwrap();
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::CardPlayed { player: 0, .. })));
    assert_eq!(res(&g, 0, ENERGY), 1);
    assert!(zone(&g, "field", 0).cards.contains(&scout));
    assert_eq!(zone(&g, "hand", 0).cards.len(), 4);
    // Cards can only go where their type allows.
    let other = hand_card(&g, 0, EMBER_SCOUT);
    let err = g
        .apply(0, Command::play(other, Some("discard".into())))
        .unwrap_err();
    assert!(
        err.to_string().contains("can only be played to Field"),
        "{err}"
    );
    // Only cards in your own hand.
    assert!(g.apply(0, Command::play(scout, None)).is_err());
    let theirs = zone(&g, "hand", 1).cards[0];
    assert!(g
        .apply(0, Command::play(theirs, None))
        .unwrap_err()
        .to_string()
        .contains("control"));
}

#[test]
fn unmet_requirements_explain_themselves_and_change_nothing() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(TIDE_WARDEN, 12), deck(EMBER_SCOUT, 12), false),
    )
    .unwrap();
    let warden = hand_card(&g, 0, TIDE_WARDEN);
    let before = g.state_hash();
    let err = g.apply(0, Command::play(warden, None)).unwrap_err();
    match &err {
        EngineError::PlayRefused(reasons) => {
            assert_eq!(reasons.len(), 1);
            assert!(
                reasons[0].contains("Pay the Energy cost")
                    && reasons[0].contains("needs 3 Energy to pay (has 2)"),
                "{reasons:?}"
            );
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(g.state_hash(), before);
    assert!(g.record().commands.is_empty());
}

#[test]
fn board_state_and_combined_requirements() {
    let f = Fixture::new();
    let mut a = deck(STONE_BRUTE, 5);
    a.extend(deck(EMBER_SCOUT, 5));
    let mut g = Game::new(
        f.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 3,
            decks: vec![a, deck(TIDE_WARDEN, 10)],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    // Make sure both cards are in hand, and give enough Energy.
    for card in [STONE_BRUTE, EMBER_SCOUT] {
        if !zone(&g, "hand", 0)
            .cards
            .iter()
            .any(|i| g.state().instances[i].card_id == card)
        {
            let id = *zone(&g, "deck", 0)
                .cards
                .iter()
                .find(|i| g.state().instances[i].card_id == card)
                .unwrap();
            g.apply(
                0,
                Command::MoveCard {
                    instance: id,
                    zone: "hand".into(),
                    owner: None,
                    position: Position::Top,
                },
            )
            .unwrap();
        }
    }
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: ENERGY.into(),
            amount: 8,
        },
    )
    .unwrap();
    let brute = hand_card(&g, 0, STONE_BRUTE);
    let err = g.apply(0, Command::play(brute, None)).unwrap_err();
    assert!(
        err.to_string()
            .contains("needs at least 1 Unit card in your Field (there are 0)"),
        "{err}"
    );
    let scout = hand_card(&g, 0, EMBER_SCOUT);
    g.apply(0, Command::play(scout, None)).unwrap();
    g.apply(0, Command::play(brute, None)).unwrap();
    // 10 Energy (capped at the resource maximum) minus 1 minus 4.
    assert_eq!(res(&g, 0, ENERGY), 5);
}

#[test]
fn elemental_requirement_counts_elements() {
    let f = Fixture::new();
    let mut a = deck(FIREBALL, 5);
    a.extend(deck(EMBER_SCOUT, 5));
    let mut g = Game::new(
        f.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 1,
            decks: vec![a, deck(TIDE_WARDEN, 10)],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    for card in [FIREBALL, EMBER_SCOUT] {
        if !zone(&g, "hand", 0)
            .cards
            .iter()
            .any(|i| g.state().instances[i].card_id == card)
        {
            let id = *zone(&g, "deck", 0)
                .cards
                .iter()
                .find(|i| g.state().instances[i].card_id == card)
                .unwrap();
            g.apply(
                0,
                Command::MoveCard {
                    instance: id,
                    zone: "hand".into(),
                    owner: None,
                    position: Position::Top,
                },
            )
            .unwrap();
        }
    }
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: ENERGY.into(),
            amount: 1,
        },
    )
    .unwrap();
    let fireball = hand_card(&g, 0, FIREBALL);
    let err = g.check_play(0, fireball, None).unwrap_err().to_string();
    assert!(
        err.contains("Fire attunement") && err.contains("Fire card"),
        "{err}"
    );
    let scout = hand_card(&g, 0, EMBER_SCOUT);
    g.apply(0, Command::play(scout, None)).unwrap();
    // Now a Fire card is in play, but 2 Energy is short of both the
    // attunement's threshold and the cost; both are reported.
    let err = g.check_play(0, fireball, None).unwrap_err().to_string();
    assert!(!err.contains("Fire card"), "{err}");
    assert!(
        err.contains("needs 3 Energy to pay (has 2)")
            && err.contains("needs at least 3 Energy (has 2)"),
        "{err}"
    );
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: ENERGY.into(),
            amount: 1,
        },
    )
    .unwrap();
    assert!(g.check_play(0, fireball, None).is_ok());
}

#[test]
fn zone_limits_are_enforced() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), true),
    )
    .unwrap();
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: ENERGY.into(),
            amount: 10,
        },
    )
    .unwrap();
    g.apply(
        0,
        Command::Draw {
            player: 0,
            count: 1,
        },
    )
    .unwrap();
    for _ in 0..5 {
        let id = hand_card(&g, 0, EMBER_SCOUT);
        g.apply(0, Command::play(id, None)).unwrap();
    }
    let id = hand_card(&g, 0, EMBER_SCOUT);
    let err = g.apply(0, Command::play(id, None)).unwrap_err();
    assert!(err.to_string().contains("Field is full (5 cards)"), "{err}");
}

#[test]
fn state_checks_move_cards() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.state_checks = vec![StateCheck {
            description: "Defeated units".into(),
            field: "health".into(),
            at_or_below: 0,
            move_to: "discard".into(),
        }]
    });
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), true),
    )
    .unwrap();
    let scout = hand_card(&g, 0, EMBER_SCOUT);
    g.apply(0, Command::play(scout, None)).unwrap();
    g.apply(
        0,
        Command::SetValue {
            instance: scout,
            field: "health".into(),
            value: json!(3),
        },
    )
    .unwrap();
    assert!(zone(&g, "field", 0).cards.contains(&scout));
    let events = g
        .apply(
            0,
            Command::SetValue {
                instance: scout,
                field: "health".into(),
                value: json!(0),
            },
        )
        .unwrap();
    assert!(events.iter().any(|e| matches!(
        e,
        Event::CardMoved {
            cause: MoveCause::StateCheck,
            ..
        }
    )));
    assert!(zone(&g, "discard", 0).cards.contains(&scout));
    // Only play zones are checked: a card at 0 in hand stays there.
    let other = hand_card(&g, 0, EMBER_SCOUT);
    g.apply(
        0,
        Command::SetValue {
            instance: other,
            field: "health".into(),
            value: json!(0),
        },
    )
    .unwrap();
    assert!(zone(&g, "hand", 0).cards.contains(&other));
    // null restores the printed value.
    g.apply(
        0,
        Command::SetValue {
            instance: other,
            field: "health".into(),
            value: json!(null),
        },
    )
    .unwrap();
    assert!(g.state().instances[&other].overrides.is_empty());
}

#[test]
fn state_check_rules_are_validated() {
    let f = Fixture::new();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.state_checks = vec![StateCheck {
        description: String::new(),
        field: "health".into(),
        at_or_below: 0,
        move_to: "graveyard".into(),
    }];
    let err = setup::save_rules(&f.project, &rules)
        .unwrap_err()
        .to_string();
    assert!(err.contains("graveyard"), "{err}");
    rules.state_checks[0].move_to = "discard".into();
    rules.turn.draw_phase = "nope".into();
    let err = setup::save_rules(&f.project, &rules)
        .unwrap_err()
        .to_string();
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn resource_win_condition_ends_the_match() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), true),
    )
    .unwrap();
    let events = g
        .apply(
            0,
            Command::AdjustResource {
                player: 1,
                resource: HEALTH.into(),
                amount: -25,
            },
        )
        .unwrap();
    assert_eq!(res(&g, 1, HEALTH), 0, "clamped at the minimum");
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::PlayerLost { player: 1, .. })));
    assert!(matches!(&g.state().status, Status::Finished { winners, .. } if winners == &vec![0]));
    assert_eq!(g.apply(0, Command::EndTurn), Err(EngineError::MatchOver));
}

#[test]
fn drawing_from_an_empty_deck_loses() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 5), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    assert!(zone(&g, "deck", 0).cards.is_empty());
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    assert!(
        matches!(&g.state().players[0].outcome, Some(Outcome::Lost { reason }) if reason.contains("empty Deck"))
    );
    assert!(matches!(&g.state().status, Status::Finished { winners, .. } if winners == &vec![1]));
}

#[test]
fn hand_size_limit_requires_discarding() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 20), deck(TIDE_WARDEN, 20), true),
    )
    .unwrap();
    g.apply(
        0,
        Command::Draw {
            player: 0,
            count: 6,
        },
    )
    .unwrap();
    let err = g.apply(0, Command::EndTurn).unwrap_err();
    assert!(err.to_string().contains("discard down to 10"), "{err}");
    assert_eq!(g.state().turn, 1, "a refused end of turn changes nothing");
    let id = zone(&g, "hand", 0).cards[0];
    g.apply(0, Command::Discard { instance: id }).unwrap();
    assert!(zone(&g, "discard", 0).cards.contains(&id));
    let id = zone(&g, "hand", 0).cards[0];
    assert!(
        g.apply(0, Command::Discard { instance: id }).is_err(),
        "no discarding at the limit"
    );
    g.apply(0, Command::EndTurn).unwrap();
}

#[test]
fn concede_ends_the_match() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    g.apply(1, Command::Concede).unwrap();
    assert!(matches!(&g.state().status, Status::Finished { winners, .. } if winners == &vec![0]));
}

#[test]
fn developer_commands_need_a_developer_match() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    assert_eq!(
        g.apply(
            0,
            Command::Draw {
                player: 0,
                count: 1
            }
        ),
        Err(EngineError::DeveloperOnly)
    );
    assert_eq!(
        g.view(Viewer::Developer).unwrap_err(),
        EngineError::DeveloperOnly
    );
    // In developer mode either player can act at any time.
    let mut d = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(EMBER_SCOUT, 12), true),
    )
    .unwrap();
    d.apply(
        1,
        Command::AdjustResource {
            player: 1,
            resource: ENERGY.into(),
            amount: 1,
        },
    )
    .unwrap();
    let id = hand_card(&d, 1, EMBER_SCOUT);
    d.apply(1, Command::play(id, None)).unwrap();
    d.apply(
        0,
        Command::AdjustPool {
            player: 0,
            element: FIRE.into(),
            amount: 2,
        },
    )
    .unwrap();
    assert_eq!(d.state().players[0].pools[FIRE], 2);
    d.apply(
        0,
        Command::Shuffle {
            zone: "deck".into(),
            owner: Some(0),
        },
    )
    .unwrap();
    let v = d.view(Viewer::Developer).unwrap();
    assert!(v
        .zones
        .iter()
        .all(|z| z.cards.as_ref().map(|c| c.len()) == Some(z.count)));
}

#[test]
fn players_never_see_hidden_cards() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    let v = g.view(Viewer::Player(0)).unwrap();
    let opp_hand = v
        .zones
        .iter()
        .find(|z| z.zone == "hand" && z.owner == Some(1))
        .unwrap();
    assert_eq!((opp_hand.count, opp_hand.cards.is_none()), (6, true));
    let own_hand = v
        .zones
        .iter()
        .find(|z| z.zone == "hand" && z.owner == Some(0))
        .unwrap();
    assert_eq!(own_hand.cards.as_ref().unwrap().len(), 5);
    assert!(v
        .zones
        .iter()
        .filter(|z| z.zone == "deck")
        .all(|z| z.cards.is_none()));

    // No instance id or card id of the opponent's hand or deck appears anywhere.
    let hidden: Vec<InstanceId> = g
        .state()
        .zones
        .iter()
        .filter(|z| z.zone_id != "field" && z.owner == Some(1))
        .flat_map(|z| z.cards.clone())
        .collect();
    let json = serde_json::to_value(&v).unwrap();
    let mut found = vec![];
    walk(&json, &mut |k, val| {
        if k == "instance" {
            if let Some(n) = val.as_u64() {
                found.push(n as InstanceId);
            }
        }
        if k == "cardId" && val.as_str() == Some(TIDE_WARDEN) {
            panic!("an opponent's card identity leaked into the view");
        }
    });
    assert!(
        found.iter().all(|i| !hidden.contains(i)),
        "hidden instance ids leaked"
    );
    assert!(!json.to_string().contains("\"rng\""));
    // Their draws still show up in the log, without the card.
    assert!(v.log.iter().any(|l| l.text == "Player 2 drew a card."));
    assert!(v.log.iter().any(|l| l.text == "Player 1 drew Ember Scout."));
}

fn walk(v: &serde_json::Value, f: &mut impl FnMut(&str, &serde_json::Value)) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, x) in m {
                f(k, x);
                walk(x, f);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, f)),
        _ => {}
    }
}

#[test]
fn played_cards_become_visible_to_everyone() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    let scout = hand_card(&g, 0, EMBER_SCOUT);
    g.apply(0, Command::play(scout, None)).unwrap();
    let v = g.view(Viewer::Player(1)).unwrap();
    let field = v
        .zones
        .iter()
        .find(|z| z.zone == "field" && z.owner == Some(0))
        .unwrap();
    assert_eq!(field.cards.as_ref().unwrap()[0].name, "Ember Scout");
    assert!(v
        .log
        .iter()
        .any(|l| l.text == "Player 1 played Ember Scout to Field."));
}

#[test]
fn same_seed_and_commands_replay_exactly() {
    let f = Fixture::new();
    let def = f.def();
    let mut a = deck(EMBER_SCOUT, 6);
    a.extend(deck(TIDE_WARDEN, 6));
    let s = MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 99,
        decks: vec![a.clone(), a.clone()],
        first_player: None,
        developer_mode: true,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        background: Default::default(),
    };
    let mut g = Game::new(def.clone(), s.clone()).unwrap();
    for _ in 0..4 {
        let p = g.state().active_player;
        if let Some(id) = zone(&g, "hand", p)
            .cards
            .iter()
            .copied()
            .find(|i| g.check_play(p, *i, None).is_ok())
        {
            g.apply(p, Command::play(id, None)).unwrap();
        }
        g.apply(
            p,
            Command::Shuffle {
                zone: "deck".into(),
                owner: Some(p),
            },
        )
        .unwrap();
        g.apply(p, Command::EndTurn).unwrap();
    }
    let replayed = Game::replay(def.clone(), g.record()).unwrap();
    assert_eq!(replayed.state_hash(), g.state_hash());
    assert_eq!(replayed.state(), g.state());
    // A different seed gives a different match.
    let other = Game::new(
        def.clone(),
        MatchSetup {
            board: None,
            seed: 100,
            ..s.clone()
        },
    )
    .unwrap();
    assert_ne!(
        other.state_hash(),
        Game::new(def.clone(), s).unwrap().state_hash()
    );
    // A record survives JSON.
    let json = serde_json::to_string(g.record()).unwrap();
    let back: MatchRecord = serde_json::from_str(&json).unwrap();
    assert_eq!(
        Game::replay(def, &back).unwrap().state_hash(),
        g.state_hash()
    );
}

#[test]
fn match_setup_is_checked() {
    let f = Fixture::new();
    let def = f.def();
    let err = Game::new(
        def.clone(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 1,
            decks: vec![deck(EMBER_SCOUT, 3)],
            first_player: None,
            developer_mode: false,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .err()
    .unwrap();
    assert!(err.to_string().contains("for 2 players"), "{err}");
    let err = Game::new(def.clone(), setup(deck("missing", 1), vec![], false))
        .err()
        .unwrap();
    assert!(err.to_string().contains("does not exist"), "{err}");
    let err = Game::new(
        def,
        MatchSetup {
            board: None,
            first_player: Some(5),
            ..setup(vec![], vec![], false)
        },
    )
    .err()
    .unwrap();
    assert!(err.to_string().contains("no player 6"), "{err}");

    // Rules without a deck zone cannot run a match.
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Empty", "").unwrap();
    let state = State::load(&p.db().conn()).unwrap();
    let err = GameDef::from_state(&state).unwrap_err();
    assert!(err.to_string().contains("Deck role"), "{err}");
}

#[test]
fn games_without_phases_or_resources_still_run() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Bare", "").unwrap();
    let rules: GameRules = serde_json::from_value(json!({
        "players": 1,
        "zones": [
            {"id": "pile", "name": "Pile", "role": "deck", "visibility": "hidden", "ordered": true},
            {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
            {"id": "table", "name": "Table", "role": "play", "shared": true}
        ],
        "setup": {"startingHand": 2}
    }))
    .unwrap();
    setup::save_rules(&p, &rules).unwrap();
    let t = setup::save_item(
        &p,
        SetupKind::CardType,
        setup::ItemInput {
            id: None,
            name: "Thing".into(),
            data: json!({"fields": []}),
        },
    )
    .unwrap();
    let card = cardforge_core::setup::cards::save(
        &p,
        cardforge_core::setup::cards::CardInput::values_only(
            None,
            t.id.clone(),
            "Rock".into(),
            Default::default(),
        ),
    )
    .unwrap();
    let state = State::load(&p.db().conn()).unwrap();
    let def = Arc::new(GameDef::from_state(&state).unwrap());
    let mut g = Game::new(
        def,
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 5,
            decks: vec![deck(&card.id, 4)],
            first_player: None,
            developer_mode: false,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(g.view(Viewer::Player(0)).unwrap().phase.name, "Turn");
    let id = g
        .state()
        .zones
        .iter()
        .find(|z| z.zone_id == "hand")
        .unwrap()
        .cards[0];
    g.apply(0, Command::play(id, None)).unwrap();
    let table = g
        .state()
        .zones
        .iter()
        .find(|z| z.zone_id == "table")
        .unwrap();
    assert_eq!((table.owner, table.cards.len()), (None, 1));
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().turn, 2);
    assert_eq!(g.state().active_player, 0);
}

const MOSS_GOLEM: &str = "cf0de007-0000-4000-8000-000000000004";
const HEALING_RAIN: &str = "cf0de007-0000-4000-8000-000000000007";
const IRON_BLADE: &str = "cf0de007-0000-4000-8000-000000000008";

/// A developer match between two demo decks, with their leaders.
fn demo_match(f: &Fixture, a: usize, b: usize) -> Game {
    let decks = demo::decks();
    let mut s = setup(decks[a].card_ids(), decks[b].card_ids(), true);
    s.leaders = vec![decks[a].leader_id.clone(), decks[b].leader_id.clone()];
    Game::new(f.def(), s).unwrap()
}

fn from_deck(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
    let find = |z: &str| {
        zone(g, z, p)
            .cards
            .iter()
            .copied()
            .find(|i| g.state().instances[i].card_id == card)
    };
    let id = find("deck")
        .or_else(|| find("hand"))
        .or_else(|| find("command"))
        .unwrap_or_else(|| panic!("{card} in deck, hand or leader zone"));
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

fn value(g: &Game, id: InstanceId, field: &str) -> i64 {
    values::number_value(g.def(), &g.state().instances[&id], field).unwrap()
}

#[test]
fn demo_cards_and_keywords_have_real_behaviors() {
    let f = Fixture::new();
    let mut a = deck(EMBER_SCOUT, 2);
    for c in [FIREBALL, HEALING_RAIN, TIDE_WARDEN, IRON_BLADE] {
        a.extend(deck(c, 2));
    }
    let mut g = Game::new(f.def(), setup(a, deck(MOSS_GOLEM, 10), true)).unwrap();
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    let golem = from_deck(&mut g, 1, MOSS_GOLEM, "field");
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: ENERGY.into(),
            amount: 20,
        },
    )
    .unwrap();

    // Fireball: 3 damage to the only enemy Unit; the state check destroys it.
    let fb = from_deck(&mut g, 0, FIREBALL, "hand");
    g.apply(0, Command::play(fb, None)).unwrap();
    assert_eq!(
        g.state().zones[g.state().instances[&golem].zone].zone_id,
        "discard"
    );
    assert_eq!(
        g.state().zones[g.state().instances[&fb].zone].zone_id,
        "discard",
        "spells go to the discard pile after play"
    );

    // Healing Rain: restore 3 Health to yourself.
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: HEALTH.into(),
            amount: -5,
        },
    )
    .unwrap();
    let rain = from_deck(&mut g, 0, HEALING_RAIN, "hand");
    g.apply(0, Command::play(rain, None)).unwrap();
    assert_eq!(res(&g, 0, HEALTH), 18);

    // Tide Warden has Rally 1: your other Units get +1 Attack this turn.
    let warden = from_deck(&mut g, 0, TIDE_WARDEN, "hand");
    g.apply(0, Command::play(warden, None)).unwrap();
    assert_eq!(value(&g, scout, "attack"), 2);
    assert_eq!(
        value(&g, warden, "attack"),
        2,
        "Rally does not boost the card itself"
    );

    // Iron Blade: choose a Unit you control, attach to it, +2 Attack.
    let blade = from_deck(&mut g, 0, IRON_BLADE, "hand");
    g.apply(0, Command::play(blade, None)).unwrap();
    let choice = g
        .view(Viewer::Player(0))
        .unwrap()
        .choice
        .expect("two Units qualify, so the player chooses");
    let pick = choice
        .options
        .iter()
        .position(|o| matches!(o, view::OptionView::Card { instance, .. } if *instance == scout))
        .unwrap();
    g.apply(
        0,
        Command::Choose {
            options: vec![pick],
        },
    )
    .unwrap();
    assert_eq!(g.state().instances[&blade].attached_to, Some(scout));
    assert_eq!(value(&g, scout, "attack"), 4);

    // Rally wears off at the end of the turn; the blade's bonus stays.
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(value(&g, scout, "attack"), 3);
}

#[test]
fn test_bench_runs_restarts_and_reports_refused_commands() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::new();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let setup = BenchSetup {
        scenario: None,
        keep_decks: false,
        format: None,
        secondary: vec![],
        decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
        seed: Some(11),
        first_player: Some(0),
        developer: true,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        opponents: vec![],
        background: Default::default(),
    };
    let mut b = Bench::start(&f.project, &reg, setup).unwrap();
    let v = b.view(Viewer::Developer, None).unwrap();
    assert_eq!((v.seed, v.commands, v.view.developer_mode), (11, 0, true));
    // Developer view sees both hands; a player view does not see the other's.
    assert!(v
        .view
        .zones
        .iter()
        .filter(|z| z.zone == "hand")
        .all(|z| z.cards.is_some()));
    let p0 = b.view(Viewer::Player(0), None).unwrap();
    assert!(p0
        .view
        .zones
        .iter()
        .any(|z| z.zone == "hand" && z.owner == Some(1) && z.cards.is_none()));
    // A refused command is reported and changes nothing.
    let hash = b.game().state_hash();
    let r = b
        .apply(0, Command::play(99_999, None), Viewer::Developer)
        .unwrap();
    assert!(
        r.error.as_deref().unwrap_or_default().contains("no card"),
        "{:?}",
        r.error
    );
    assert_eq!(b.game().state_hash(), hash);
    // Accepted commands are counted; restart replays the same start.
    let start = {
        let mut fresh = Bench::start(
            &f.project,
            &reg,
            BenchSetup {
                scenario: None,
                keep_decks: false,
                format: None,
                secondary: vec![],
                decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
                seed: Some(11),
                first_player: Some(0),
                developer: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                opponents: vec![],
                background: Default::default(),
            },
        )
        .unwrap();
        fresh.restart(&f.project, &reg).unwrap();
        fresh.game().state_hash()
    };
    let r = b.apply(0, Command::EndTurn, Viewer::Developer).unwrap();
    assert!(r.error.is_none() && r.commands == 1);
    b.restart(&f.project, &reg).unwrap();
    assert_eq!(b.game().state_hash(), start);
    assert_eq!(b.view(Viewer::Developer, None).unwrap().commands, 0);
}

#[test]
fn test_bench_undo_redo_look_back_and_replays() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::new();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let setup = BenchSetup {
        scenario: None,
        keep_decks: false,
        format: None,
        secondary: vec![],
        decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
        seed: Some(7),
        first_player: Some(0),
        developer: true,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        opponents: vec![],
        background: Default::default(),
    };
    let mut b = Bench::start(&f.project, &reg, setup).unwrap();
    let mut hashes = vec![b.game().state_hash()];
    for (p, c) in [
        (0, Command::EndTurn),
        (
            1,
            Command::Draw {
                player: 1,
                count: 1,
            },
        ),
        (1, Command::EndTurn),
    ] {
        let r = b.apply(p, c, Viewer::Developer).unwrap();
        assert!(r.error.is_none(), "{:?}", r.error);
        hashes.push(b.game().state_hash());
    }
    // The history names each command and where its log lines end.
    let t = b
        .tools_view(Viewer::Developer, None)
        .unwrap()
        .tools
        .unwrap();
    let kinds: Vec<&str> = t.history.iter().map(|h| h.kind.as_str()).collect();
    assert_eq!(kinds, ["endTurn", "draw", "endTurn"]);
    assert!(t.start_log > 0 && t.history.windows(2).all(|w| w[0].log_end <= w[1].log_end));
    assert_eq!(t.history[2].log_end as usize, b.game().state().log.len());
    assert_eq!(t.redo, 0);

    // Undo two steps returns to exactly the state after the first command.
    b.undo(2).unwrap();
    assert_eq!(b.game().state_hash(), hashes[1]);
    let t = b
        .tools_view(Viewer::Developer, None)
        .unwrap()
        .tools
        .unwrap();
    assert_eq!((t.history.len(), t.redo), (1, 2));
    // Redo plays them again in order, to the same state.
    b.redo().unwrap();
    assert_eq!(b.game().state_hash(), hashes[2]);
    b.redo().unwrap();
    assert_eq!(b.game().state_hash(), hashes[3]);
    b.redo().unwrap(); // nothing left: no change
    assert_eq!(b.game().state_hash(), hashes[3]);
    // A new command after an undo forgets what was undone.
    b.undo(1).unwrap();
    b.apply(1, Command::NextPhase, Viewer::Developer).unwrap();
    assert_eq!(
        b.tools_view(Viewer::Developer, None)
            .unwrap()
            .tools
            .unwrap()
            .redo,
        0
    );
    b.undo(1).unwrap();
    b.apply(1, Command::EndTurn, Viewer::Developer).unwrap();
    assert_eq!(b.game().state_hash(), hashes[3]);
    // Undoing more than there is stops at the start.
    let mut c = Bench::start(
        &f.project,
        &reg,
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
            seed: Some(7),
            first_player: Some(0),
            developer: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    c.apply(0, Command::EndTurn, Viewer::Developer).unwrap();
    c.undo(10).unwrap();
    assert_eq!(c.game().state_hash(), hashes[0]);

    // Looking back shows earlier steps without changing the match.
    let live_turn = b.view(Viewer::Developer, None).unwrap().view.turn;
    let at0 = b.view_at(0, Viewer::Developer).unwrap();
    assert_eq!(
        (at0.commands, at0.tools.as_ref().unwrap().step),
        (0, Some(0))
    );
    assert_eq!(at0.view.turn, 1);
    let at2 = b.view_at(2, Viewer::Developer).unwrap();
    assert_eq!(at2.view.turn, 2);
    let at1 = b.view_at(1, Viewer::Developer).unwrap(); // backwards rebuilds
    assert_eq!(at1.view.turn, 2);
    assert_eq!(
        at1.view.log.len() as u32,
        at1.tools.unwrap().history[0].log_end
    );
    let live = b.view_at(99, Viewer::Developer).unwrap();
    assert_eq!(
        (live.tools.unwrap().step, live.view.turn),
        (None, live_turn)
    );
    assert_eq!(b.game().state_hash(), hashes[3]);
    // A player's view of an earlier step still hides the other hand.
    let p0 = b.view_at(1, Viewer::Player(0)).unwrap();
    assert!(p0
        .view
        .zones
        .iter()
        .any(|z| z.zone == "hand" && z.owner == Some(1) && z.cards.is_none()));

    // Saved replays list, open at the same state, and can be deleted.
    assert!(b.save_replay(&f.project, "  ").is_err());
    let file = b.save_replay(&f.project, "Scouts vs Fireballs").unwrap();
    let list = Bench::list_replays(&f.project);
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].name.as_str(), list[0].commands, list[0].seed),
        ("Scouts vs Fireballs", 3, 7)
    );
    let (opened, stopped) = Bench::open_replay(&f.project, &reg, &file).unwrap();
    assert!(stopped.is_none());
    assert_eq!(opened.game().state_hash(), hashes[3]);
    let t = opened
        .tools_view(Viewer::Developer, None)
        .unwrap()
        .tools
        .unwrap();
    assert_eq!(
        t.history.iter().map(|h| h.log_end).collect::<Vec<_>>(),
        b.tools_view(Viewer::Developer, None)
            .unwrap()
            .tools
            .unwrap()
            .history
            .iter()
            .map(|h| h.log_end)
            .collect::<Vec<_>>()
    );
    // Only plain file names in the replays folder are accepted.
    assert!(Bench::open_replay(&f.project, &reg, "../table.json").is_err());
    assert!(Bench::delete_replay(&f.project, "..\\x.json").is_err());
    Bench::delete_replay(&f.project, &file).unwrap();
    assert!(Bench::list_replays(&f.project).is_empty());
}

#[test]
fn a_replay_of_a_changed_game_stops_where_it_no_longer_fits() {
    use cardforge_core::engine::bench::{Bench, BenchSetup, ReplayFile};
    use cardforge_core::extensions::Registry;
    let f = Fixture::new();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let mut b = Bench::start(
        &f.project,
        &reg,
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
            seed: Some(3),
            first_player: Some(0),
            developer: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    b.apply(0, Command::EndTurn, Viewer::Developer).unwrap();
    b.apply(1, Command::EndTurn, Viewer::Developer).unwrap();
    let file = b.save_replay(&f.project, "two turns").unwrap();
    // Edit the saved file so its second command cannot be played.
    let path = Bench::replays_dir(&f.project).join(&file);
    let mut r: ReplayFile = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    r.record.commands[1].command = Command::play(99_999, None);
    std::fs::write(&path, serde_json::to_string(&r).unwrap()).unwrap();
    let (opened, stopped) = Bench::open_replay(&f.project, &reg, &file).unwrap();
    let msg = stopped.unwrap();
    assert!(msg.contains("after step 1 of 2"), "{msg}");
    assert_eq!(opened.game().record().commands.len(), 1);
}

const LAND_TYPE: &str = "cf0de006-0000-4000-8000-000000000004";
const SWIFT_KW: &str = "cf0de004-0000-4000-8000-000000000001";
const ATTACK_UNIT: &str = "cf0de00a-0000-4000-8000-000000000002";
const ATTACK_PLAYER: &str = "cf0de00a-0000-4000-8000-000000000003";
const TAP_FOR_ELEMENT: &str = "cf0de00a-0000-4000-8000-000000000005";

/// Developer: put plenty of every element in a player's pool (the demo's
/// pools empty at the End phase).
fn fill_pools(g: &mut Game, p: usize) {
    let elements: Vec<String> = g.state().players[p].pools.keys().cloned().collect();
    for e in elements {
        g.apply(
            p,
            Command::AdjustPool {
                player: p,
                element: e,
                amount: 20,
            },
        )
        .unwrap();
    }
}

fn activate(g: &mut Game, p: usize, id: InstanceId, ability: &str) -> Result<(), EngineError> {
    g.apply(
        p,
        Command::Activate {
            instance: id,
            ability: ability.into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        },
    )
    .map(|_| ())
}

fn to_main(g: &mut Game) {
    while g.view(Viewer::Developer).unwrap().phase.id != "main" {
        let p = g.state().active_player;
        g.apply(p, Command::NextPhase).unwrap();
    }
}

fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

#[test]
fn demo_decks_are_complete_and_each_is_led_by_a_legendary() {
    let f = Fixture::demo();
    let state = State::load(&f.project.db().conn()).unwrap();
    let def = GameDef::from_state(&state).unwrap();
    let decks = demo::decks();
    assert_eq!(
        decks.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
        [
            "Fire demo deck",
            "Earth demo deck",
            "Water demo deck",
            "Air demo deck",
            "Shadow demo deck",
            "Dawnstorm Crusade",
            "Veilborn Covenant",
            "Light demo deck",
            "Arcane demo deck",
            "Artifact demo deck"
        ]
    );
    for d in &decks {
        let ids = d.card_ids();
        assert_eq!(ids.len(), 75, "{}", d.name);
        let lands = ids
            .iter()
            .filter(|c| def.cards[*c].card_type_id == LAND_TYPE)
            .count();
        assert_eq!(lands, 30, "{} has 30 lands", d.name);
        assert!(
            ids.iter().all(|c| def.cards.contains_key(c)),
            "{} uses only demo cards",
            d.name
        );
        let leader = d.leader_id.as_ref().expect("every demo deck has a leader");
        let supertype = def.cards[leader]
            .values
            .get("supertype")
            .and_then(|v| v.as_str());
        assert!(
            supertype.is_some_and(|s| s.split(' ').any(|w| w == "Legendary")),
            "{} is led by a Legendary",
            d.name
        );
        assert!(!d.cards.iter().any(|e| &e.card_id == leader), "{}", d.name);
        // A match starts with any pair of them, each leader in the Leader zone.
        let mut s = setup(ids.clone(), decks[0].card_ids(), false);
        s.leaders = vec![Some(leader.clone()), decks[0].leader_id.clone()];
        let g = Game::new(Arc::new(def.clone()), s).unwrap();
        assert_eq!(zone(&g, "command", 0).cards.len(), 1, "{}", d.name);
        // The leader can be played from there: each player's view says so
        // for their own leader only.
        let mine = zone(&g, "command", 0).cards[0];
        let theirs = zone(&g, "command", 1).cards[0];
        assert_eq!(
            g.view(Viewer::Player(0)).unwrap().playable_outside_hand,
            vec![mine]
        );
        assert_eq!(
            g.view(Viewer::Player(1)).unwrap().playable_outside_hand,
            vec![theirs]
        );
    }
}

#[test]
fn demo_units_tap_to_attack_and_legendaries_work() {
    const FLAME_IMP: &str = "cf0de007-0000-4000-8000-000000000009";
    const BLAZING_HOUND: &str = "cf0de007-0000-4000-8000-000000000010";
    const SEARING_BOLT: &str = "cf0de007-0000-4000-8000-000000000011";
    const PYRA: &str = "cf0de007-0000-4000-8000-000000000013";
    const PEBBLE_GOLEM: &str = "cf0de007-0000-4000-8000-000000000020";
    const BOULDER_OX: &str = "cf0de007-0000-4000-8000-000000000021";
    const NERISSA: &str = "cf0de007-0000-4000-8000-000000000019";
    let f = Fixture::demo();
    let mut g = demo_match(&f, 0, 1);
    to_main(&mut g);
    fill_pools(&mut g, 0);

    // A Unit that was just played arrives tapped and cannot attack; with Swift it can.
    let imp = from_deck(&mut g, 0, FLAME_IMP, "hand");
    g.apply(0, Command::play(imp, None)).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 19, "Flame Imp: 1 damage when played");
    assert!(
        activate(&mut g, 0, imp, ATTACK_PLAYER).is_err(),
        "just played"
    );
    assert!(g.state().instances[&imp].tapped, "it arrived tapped");
    let hound = from_deck(&mut g, 0, BLAZING_HOUND, "hand");
    g.apply(0, Command::play(hound, None)).unwrap();
    activate(&mut g, 0, hound, ATTACK_PLAYER).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 16);
    assert!(
        activate(&mut g, 0, hound, ATTACK_PLAYER).is_err(),
        "attacking tapped it"
    );

    // Pyros: Fire Spells also burn the enemy for 1.
    from_deck(&mut g, 0, PYRA, "field");
    let bolt = from_deck(&mut g, 0, SEARING_BOLT, "hand");
    g.apply(0, Command::play(bolt, None)).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 13, "2 from the bolt, 1 from Pyros");

    // Stone Brute leads the Golems: +1/+1 to the other Golems only.
    let golem = from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    let ox = from_deck(&mut g, 1, BOULDER_OX, "field");
    from_deck(&mut g, 1, STONE_BRUTE, "field");
    assert_eq!(
        (value(&g, golem, "attack"), value(&g, golem, "health")),
        (2, 3)
    );
    assert_eq!(value(&g, ox, "health"), 3, "not a Golem");

    // Next turn the Imp attacks a Unit; both take damage equal to the other's Attack.
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    to_main(&mut g);
    assert!(
        !g.state().instances[&imp].tapped,
        "untapped for its next turn"
    );
    assert_eq!(
        value(&g, imp, "attack"),
        3,
        "Pyros gives other Imps +1 Attack"
    );
    activate(&mut g, 0, imp, ATTACK_UNIT).unwrap();
    let choice = g
        .view(Viewer::Player(0))
        .unwrap()
        .choice
        .expect("three enemy Units");
    let pick = choice
        .options
        .iter()
        .position(|o| matches!(o, view::OptionView::Card { instance, .. } if *instance == golem))
        .unwrap();
    g.apply(
        0,
        Command::Choose {
            options: vec![pick],
        },
    )
    .unwrap();
    assert_eq!(
        zone_of(&g, golem),
        "discard",
        "3 damage destroys the 2/3 Golem"
    );
    assert_eq!(
        zone_of(&g, imp),
        "discard",
        "the Golem strikes back for 2 and the Imp is destroyed"
    );

    // Nereus: at the start of your turn, heal 2 and draw.
    let mut g = demo_match(&f, 2, 2);
    from_deck(&mut g, 1, NERISSA, "field");
    g.apply(
        1,
        Command::AdjustResource {
            player: 1,
            resource: HEALTH.into(),
            amount: -5,
        },
    )
    .unwrap();
    let sprite = from_deck(&mut g, 1, "cf0de007-0000-4000-8000-000000000014", "field");
    assert_eq!(
        (value(&g, sprite, "attack"), value(&g, sprite, "health")),
        (2, 3),
        "Nereus gives other Spirits +1/+1"
    );
    let hand = zone(&g, "hand", 1).cards.len();
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 17);
    assert_eq!(
        zone(&g, "hand", 1).cards.len(),
        hand + 2,
        "the turn's draw plus Nereus's"
    );
}

#[test]
fn air_and_shadow_decks_play_differently() {
    const SKY_SPARROW: &str = "cf0de007-0000-4000-8000-000000000024";
    const GALE_HAWK: &str = "cf0de007-0000-4000-8000-000000000025";
    const CLOUD_ROC: &str = "cf0de007-0000-4000-8000-000000000027";
    const ZEPHYRA: &str = "cf0de007-0000-4000-8000-000000000030";
    const GRAVE_RAT: &str = "cf0de007-0000-4000-8000-000000000031";
    const BONE_CALLER: &str = "cf0de007-0000-4000-8000-000000000032";
    const GHOUL: &str = "cf0de007-0000-4000-8000-000000000034";
    const DARK_PACT: &str = "cf0de007-0000-4000-8000-000000000035";
    const SKELETON: &str = "cf0de007-0000-4000-8000-000000000037";
    const MORVANE: &str = "cf0de007-0000-4000-8000-000000000038";
    const DIVE: &str = "cf0de00b-0000-4000-8000-000000000018";
    const FEAST: &str = "cf0de00b-0000-4000-8000-000000000027";
    const AIR: &str = "cf0de003-0000-4000-8000-000000000004";
    let f = Fixture::demo();
    let mut g = demo_match(&f, 3, 4);
    to_main(&mut g);
    fill_pools(&mut g, 0);

    // Air: Zephyr gives other Birds Swift, so a Roc played after her attacks at once.
    from_deck(&mut g, 0, ZEPHYRA, "field");
    let roc = from_deck(&mut g, 0, CLOUD_ROC, "hand");
    g.apply(0, Command::play(roc, None)).unwrap();
    activate(&mut g, 0, roc, ATTACK_PLAYER).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 17);
    // Gale Hawk spends Air on its ability, once per turn.
    let hawk = from_deck(&mut g, 0, GALE_HAWK, "field");
    let air = g.state().players[0].pools[AIR];
    activate(&mut g, 0, hawk, DIVE).unwrap();
    assert_eq!(
        (res(&g, 1, HEALTH), g.state().players[0].pools[AIR]),
        (16, air - 1)
    );
    assert!(activate(&mut g, 0, hawk, DIVE).is_err(), "once per turn");
    let sparrow = from_deck(&mut g, 0, SKY_SPARROW, "field");
    assert!(values::has_keyword(
        g.def(),
        &g.state().instances[&sparrow],
        SWIFT_KW
    ));

    // Shadow: Bone Caller makes a Skeleton; Morvane boosts Undead and replaces the fallen.
    g.apply(0, Command::EndTurn).unwrap();
    to_main(&mut g);
    fill_pools(&mut g, 1);
    let skeletons = |g: &Game| {
        zone(g, "field", 1)
            .cards
            .iter()
            .filter(|i| g.state().instances[i].card_id == SKELETON)
            .count()
    };
    let caller = from_deck(&mut g, 1, BONE_CALLER, "hand");
    g.apply(1, Command::play(caller, None)).unwrap();
    assert_eq!(skeletons(&g), 1);
    let morvane = from_deck(&mut g, 1, MORVANE, "field");
    assert_eq!(
        value(&g, caller, "attack"),
        2,
        "Morvane: other Undead +1 Attack"
    );
    // Grave Rat dies to Dark Pact: it bites the enemy, Morvane makes a Skeleton, the pact draws 2.
    let rat = from_deck(&mut g, 1, GRAVE_RAT, "field");
    let pact = from_deck(&mut g, 1, DARK_PACT, "hand");
    let hand = zone(&g, "hand", 1).cards.len();
    let health = res(&g, 0, HEALTH);
    g.apply(1, Command::play(pact, None)).unwrap();
    let choice = g
        .view(Viewer::Player(1))
        .unwrap()
        .choice
        .expect("choose what to sacrifice");
    let pick = choice
        .options
        .iter()
        .position(|o| matches!(o, view::OptionView::Card { instance, .. } if *instance == rat))
        .unwrap();
    g.apply(
        1,
        Command::Choose {
            options: vec![pick],
        },
    )
    .unwrap();
    assert_eq!(zone_of(&g, rat), "discard");
    assert_eq!(res(&g, 0, HEALTH), health - 1, "Grave Rat's last bite");
    assert_eq!(skeletons(&g), 2, "Morvane replaced it");
    assert_eq!(
        zone(&g, "hand", 1).cards.len(),
        hand - 1 + 2,
        "the pact left the hand and drew 2"
    );
    // The Ghoul eats a Skeleton to grow (and Morvane makes another).
    let ghoul = from_deck(&mut g, 1, GHOUL, "field");
    activate(&mut g, 1, ghoul, FEAST).unwrap();
    if let Some(choice) = g.view(Viewer::Player(1)).unwrap().choice {
        // Eat a Skeleton (not Morvane).
        let skeleton = choice
            .options
            .iter()
            .position(|o| matches!(o, view::OptionView::Card { instance, .. } if g.state().instances[instance].card_id == SKELETON))
            .unwrap();
        g.apply(
            1,
            Command::Choose {
                options: vec![skeleton],
            },
        )
        .unwrap();
    }
    assert_eq!(
        (value(&g, ghoul, "attack"), value(&g, ghoul, "health")),
        (2 + 2 + 1, 5)
    );
    let _ = morvane;
}

#[test]
fn hotseat_table_match_enforces_rules_and_says_who_acts() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::new();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    // A setup from the UI without `developer` is a developer match.
    let dev: BenchSetup = serde_json::from_value(serde_json::json!({"decks": [[], []]})).unwrap();
    assert!(dev.developer);
    let mut b = Bench::start(
        &f.project,
        &reg,
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
            seed: Some(5),
            first_player: Some(1),
            developer: false,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    let v = b.view(Viewer::Player(1), None).unwrap();
    assert!(!v.view.developer_mode);
    assert_eq!(v.to_act, 1);
    // Nobody can look at both hands, and developer commands are refused.
    assert!(b.view(Viewer::Developer, None).is_err());
    let r = b
        .apply(
            1,
            Command::Draw {
                player: 1,
                count: 1,
            },
            Viewer::Player(1),
        )
        .unwrap();
    assert!(r.error.is_some());
    // Player 1 may not act on Player 2's turn.
    let r = b.apply(0, Command::EndTurn, Viewer::Player(0)).unwrap();
    assert!(r.error.is_some());
    let r = b.apply(1, Command::EndTurn, Viewer::Player(1)).unwrap();
    assert!(r.error.is_none(), "{:?}", r.error);
    assert_eq!(r.to_act, 0);
}

#[test]
fn players_get_their_available_actions_and_a_version() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 10), deck(EMBER_SCOUT, 10), false),
    )
    .unwrap();
    let v = g.view(Viewer::Player(0)).unwrap();
    assert_eq!(v.version, 0);
    let a = v.actions.expect("a player's view lists their actions");
    assert!(a.next_phase && a.end_turn && a.concede && !a.pass);
    // Player 2 may not act on Player 1's turn.
    let b = g.view(Viewer::Player(1)).unwrap().actions.unwrap();
    assert!(!b.next_phase && !b.end_turn && b.play.is_empty());
    // The developer view has no action list.
    assert!(g.view(Viewer::Spectator).unwrap().actions.is_none());

    // In the Main phase with energy, the scouts in hand can be played to the Field.
    while g.state().phase != 2 {
        g.apply(0, Command::NextPhase).unwrap();
    }
    let v = g.view(Viewer::Player(0)).unwrap();
    let a = v.actions.unwrap();
    assert!(!a.play.is_empty(), "{a:?}");
    assert!(a.play.iter().all(|p| p.zones == vec!["field".to_string()]));
    // Every listed play really works.
    let first = a.play[0].instance;
    let mut copy = Game::replay(f.def(), g.record()).unwrap();
    copy.apply(0, Command::play(first, Some("field".into())))
        .unwrap();

    // A command chosen on an older view is refused and changes nothing.
    let version = v.version;
    g.apply_at(0, Command::play(first, None), Some(version))
        .unwrap();
    let hash = g.state_hash();
    let err = g.apply_at(0, Command::EndTurn, Some(version)).unwrap_err();
    assert!(matches!(err, EngineError::Stale { .. }), "{err}");
    assert_eq!(g.state_hash(), hash);
    assert_eq!(g.view(Viewer::Player(0)).unwrap().version, version + 1);
}

#[test]
fn spectators_see_public_information_only() {
    let f = Fixture::new();
    let mut g = Game::new(
        f.def(),
        setup(deck(EMBER_SCOUT, 10), deck(FIREBALL, 10), false),
    )
    .unwrap();
    while g.state().phase != 2 {
        g.apply(0, Command::NextPhase).unwrap();
    }
    let scout = zone(&g, "hand", 0).cards[0];
    g.apply(0, Command::play(scout, None)).unwrap();
    let v = g.view(Viewer::Spectator).unwrap();
    for z in &v.zones {
        match z.zone.as_str() {
            "hand" | "deck" => assert!(z.cards.is_none(), "{} is hidden from spectators", z.zone),
            "field" if z.owner == Some(0) => assert_eq!(z.cards.as_ref().unwrap().len(), 1),
            _ => {}
        }
    }
    // Nothing in the view names a card in a hand.
    let json = serde_json::to_string(&v).unwrap();
    for id in &zone(&g, "hand", 1).cards {
        assert!(
            !json.contains(&format!("\"instance\":{id},")),
            "hand card {id} leaked"
        );
    }
    assert!(!json.contains("Fireball"), "Player 2's hand is not named");
}

#[test]
fn seats_name_the_players_and_records_carry_versions() {
    let f = Fixture::new();
    let mut s = setup(deck(EMBER_SCOUT, 10), deck(FIREBALL, 10), false);
    s.seats = vec![
        Seat {
            name: "Ana".into(),
            ..Seat::default()
        },
        Seat::default(),
    ];
    let g = Game::new(f.def(), s).unwrap();
    let v = g.view(Viewer::Player(1)).unwrap();
    assert_eq!(v.players[0].name.as_deref(), Some("Ana"));
    assert_eq!(v.players[1].name, None);
    assert_eq!(g.record().rules_version, ENGINE_RULES_VERSION);
    let json = serde_json::to_value(g.record()).unwrap();
    assert_eq!(json["rulesVersion"], ENGINE_RULES_VERSION);
    // Older records without the new fields still load.
    let old: MatchRecord = serde_json::from_value(serde_json::json!({
        "setup": {"seed": 1, "decks": [[], []]},
        "commands": []
    }))
    .unwrap();
    assert_eq!(old.rules_version, 0);
    assert!(old.setup.seats.is_empty());
}

#[test]
fn the_table_match_is_saved_and_resumes() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::new();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    assert_eq!(Bench::saved(&f.project), None);
    let mut b = Bench::start(
        &f.project,
        &reg,
        BenchSetup {
            scenario: None,
            keep_decks: false,
            format: None,
            secondary: vec![],
            decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
            seed: Some(3),
            first_player: Some(0),
            developer: false,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            opponents: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    b.apply(0, Command::EndTurn, Viewer::Player(0)).unwrap();
    b.save_record(&f.project).unwrap();
    assert_eq!(Bench::saved(&f.project), Some(1));
    let resumed = Bench::resume(&f.project, &reg).unwrap();
    assert_eq!(resumed.game().state_hash(), b.game().state_hash());
    // A campaign's or a cup's fight goes on where it was left. Another match
    // is refused until the player lets go of this one.
    let staged = |seed| BenchSetup {
        seed,
        decks: vec![deck(EMBER_SCOUT, 10), deck(FIREBALL, 10)],
        ..serde_json::from_str(r#"{"decks": [], "developer": false}"#).unwrap()
    };
    let on = Bench::start_or_go_on(&f.project, &reg, staged(Some(3))).unwrap();
    assert_eq!(on.game().state_hash(), b.game().state_hash());
    for other in [Some(4), None] {
        let e = Bench::start_or_go_on(&f.project, &reg, staged(other)).err();
        assert_eq!(e.unwrap().code(), "match_waiting");
    }
    assert_eq!(Bench::saved(&f.project), Some(1));
    Bench::clear_saved(&f.project);
    assert_eq!(Bench::saved(&f.project), None);
    assert!(Bench::resume(&f.project, &reg).is_err());
    let new = Bench::start_or_go_on(&f.project, &reg, staged(Some(4))).unwrap();
    assert!(new.game().record().commands.is_empty());
    // A match that is over is not there to go on with.
    b.save_record(&f.project).unwrap();
    b.apply(0, Command::Concede, Viewer::Player(0)).unwrap();
    b.save_record(&f.project).unwrap();
    assert_eq!(Bench::saved(&f.project), None);
}

#[test]
fn leaders_start_in_their_zone_and_can_be_played_from_it() {
    let f = Fixture::new();
    // The demo rules have a Leader zone; start with a rule that does not
    // let the leader be played from it.
    f.edit_rules(|r| {
        assert!(r.zones.iter().any(|z| z.id == "command"));
        r.deck.leader = Some(LeaderRule {
            label: "Commander".into(),
            start_zone: "command".into(),
            ..Default::default()
        });
    });
    let mut s = setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false);
    s.leaders = vec![Some(EMBER_SCOUT.into()), None];
    let mut g = Game::new(f.def(), s.clone()).unwrap();
    // The leader is not shuffled into the deck.
    assert_eq!(zone(&g, "command", 0).cards.len(), 1);
    assert_eq!(zone(&g, "command", 1).cards.len(), 0);
    assert_eq!(zone(&g, "deck", 0).cards.len(), 7);
    let leader = zone(&g, "command", 0).cards[0];
    assert_eq!(g.state().leaders, vec![Some(leader), None]);
    // Not playable from there unless the rule says so.
    assert!(g.apply(0, Command::play(leader, None)).is_err());

    f.edit_rules(|r| r.deck.leader.as_mut().unwrap().playable_from_start = true);
    let mut g2 = Game::new(f.def(), s.clone()).unwrap();
    let leader = zone(&g2, "command", 0).cards[0];
    let view = g2.view(Viewer::Player(0)).unwrap();
    assert!(view
        .actions
        .as_ref()
        .unwrap()
        .play
        .iter()
        .any(|p| p.instance == leader));
    g2.apply(0, Command::play(leader, None)).unwrap();
    assert!(zone(&g2, "field", 0).cards.contains(&leader));
    // Once it has left its zone it is played like any other card.
    assert!(zone(&g2, "command", 0).cards.is_empty());

    // An unknown leader card is refused; no leader rule: the leader starts in hand.
    let mut bad = s.clone();
    bad.leaders = vec![Some("00000000-0000-4000-8000-000000000000".into()), None];
    assert!(Game::new(f.def(), bad).is_err());
    f.edit_rules(|r| r.deck.leader = None);
    g = Game::new(f.def(), s).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 6);
    assert_eq!(zone(&g, "deck", 0).cards.len(), 7);
}

#[test]
fn demo_lands_pay_for_cards_and_units_can_block() {
    const EMBER_CRAG: &str = "cf0de007-0000-4000-8000-000000000087";
    const STORMLIT_CLIFFS: &str = "cf0de007-0000-4000-8000-000000000094";
    const SPARK_ARCHER: &str = "cf0de007-0000-4000-8000-000000000002";
    const PEBBLE_GOLEM: &str = "cf0de007-0000-4000-8000-000000000020";
    const AIR: &str = "cf0de003-0000-4000-8000-000000000004";
    let f = Fixture::demo();
    let mut g = demo_match(&f, 5, 1);
    to_main(&mut g);
    assert_eq!(
        zone(&g, "hand", 1).cards.len(),
        7,
        "a starting hand of 7 (the first player does not draw on turn 1)"
    );

    // Ember Scout costs 1 Fire: not without a land.
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "hand");
    let err = g.apply(0, Command::play(scout, None)).unwrap_err();
    assert!(err.to_string().contains("Fire pool"), "{err}");

    // One land a turn; it goes to the Lands zone and taps for Fire.
    let crag = from_deck(&mut g, 0, EMBER_CRAG, "hand");
    let cliffs = from_deck(&mut g, 0, STORMLIT_CLIFFS, "hand");
    g.apply(0, Command::play(crag, None)).unwrap();
    assert_eq!(zone_of(&g, crag), "lands");
    let err = g.apply(0, Command::play(cliffs, None)).unwrap_err();
    assert!(err.to_string().contains("1 Land card per turn"), "{err}");
    activate(&mut g, 0, crag, TAP_FOR_ELEMENT).unwrap();
    assert_eq!(g.state().players[0].pools[FIRE], 1);
    assert!(activate(&mut g, 0, crag, TAP_FOR_ELEMENT).is_err());
    g.apply(0, Command::play(scout, None)).unwrap();
    assert_eq!(g.state().players[0].pools[FIRE], 0);
    assert!(
        !g.state().instances[&scout].tapped,
        "Swift: it does not arrive tapped"
    );

    // The pool empties at the End phase; the land untaps next turn.
    activate(&mut g, 0, scout, ATTACK_PLAYER).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 19, "nothing could block");
    g.apply(0, Command::EndTurn).unwrap();

    // Player 2 sets up an untapped Golem; next turn Player 1 plays the dual land.
    let golem = from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    g.apply(1, Command::EndTurn).unwrap();
    to_main(&mut g);
    assert!(!g.state().instances[&crag].tapped);
    g.apply(0, Command::play(cliffs, None)).unwrap();
    activate(&mut g, 0, cliffs, TAP_FOR_ELEMENT).unwrap();
    let choice = g
        .view(Viewer::Player(0))
        .unwrap()
        .choice
        .expect("which element");
    assert_eq!(choice.prompt, "Tap for an element: choose an element");
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(
        g.state().players[0].pools[AIR],
        1,
        "the second element, Air"
    );

    // Attacking the player: Player 2 may block with the untapped Golem.
    let archer = from_deck(&mut g, 0, SPARK_ARCHER, "field");
    activate(&mut g, 0, archer, ATTACK_PLAYER).unwrap();
    let choice = g.state().choice.clone().expect("the defender may block");
    assert_eq!(choice.player, 1);
    assert_eq!((choice.min, choice.max), (0, 1));
    g.apply(1, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 19, "blocked: no damage to the player");
    assert_eq!(zone_of(&g, golem), "discard", "2 Attack beats 2 Health");
    assert_eq!(
        zone_of(&g, archer),
        "field",
        "Ranged: the blocker does not strike back"
    );

    // Choosing no blocker lets the damage through.
    let scout2 = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    activate(&mut g, 0, scout2, ATTACK_PLAYER).unwrap();
    g.apply(1, Command::Choose { options: vec![] }).unwrap();
    assert_eq!(res(&g, 1, HEALTH), 18);
}

#[test]
fn demo_flying_limits_attacks_and_blocks_through_only_if_target_conditions() {
    const SKY_SPARROW: &str = "cf0de007-0000-4000-8000-000000000024";
    const GALE_HAWK: &str = "cf0de007-0000-4000-8000-000000000025";
    const CLOUD_ROC: &str = "cf0de007-0000-4000-8000-000000000027";
    const ASHWING_DRAKE: &str = "cf0de007-0000-4000-8000-000000000057";
    let f = Fixture::demo();
    // Air against Dawnstorm Crusade: both have flyers.
    let mut g = demo_match(&f, 3, 5);
    to_main(&mut g);
    assert_eq!(g.state().active_player, 0);
    let enemy_hawk = from_deck(&mut g, 1, GALE_HAWK, "field");
    let sparrow = from_deck(&mut g, 0, SKY_SPARROW, "field");
    let roc = from_deck(&mut g, 0, CLOUD_ROC, "field");
    let hawk = from_deck(&mut g, 0, GALE_HAWK, "field");

    // The only enemy Unit flies: a Unit without Flying or Ranged cannot attack it.
    let view = g.view(Viewer::Player(0)).unwrap();
    let usable = |id: InstanceId| {
        view.actions
            .as_ref()
            .unwrap()
            .activate
            .iter()
            .any(|a| a.instance == id && a.ability == ATTACK_UNIT)
    };
    assert!(!usable(sparrow), "Sky Sparrow has nothing it may attack");
    assert!(usable(roc), "Cloud Roc has Ranged");
    assert!(activate(&mut g, 0, sparrow, ATTACK_UNIT).is_err());
    assert!(
        !g.state().instances[&sparrow].tapped,
        "nothing was paid for the refused attack"
    );

    // Ranged can: the Roc shoots the Hawk down and takes nothing back.
    activate(&mut g, 0, roc, ATTACK_UNIT).unwrap();
    assert_eq!(zone_of(&g, enemy_hawk), "discard");
    assert_eq!(zone_of(&g, roc), "field");

    // A flying attacker can only be blocked by Units with Flying or Ranged.
    let drake = from_deck(&mut g, 1, ASHWING_DRAKE, "field");
    from_deck(&mut g, 1, SKY_SPARROW, "field");
    let health = res(&g, 1, HEALTH);
    activate(&mut g, 0, hawk, ATTACK_PLAYER).unwrap();
    let choice = g.state().choice.clone().expect("the Drake may block");
    assert_eq!(choice.player, 1);
    assert_eq!(
        choice.options,
        vec![TargetValue::Card { instance: drake }],
        "only the Drake (Flying) is offered, not the Sparrow"
    );
    g.apply(1, Command::Choose { options: vec![] }).unwrap();
    assert_eq!(res(&g, 1, HEALTH), health - 2);
}

fn set_leader_stats(f: &Fixture, card: &str, stats: serde_json::Value) -> Result<(), String> {
    use cardforge_core::setup::cards;
    let c = cards::get(f.project.db(), card).unwrap();
    let mut values = c.values.clone();
    values.insert("$leader".into(), stats);
    cards::save(
        &f.project,
        cards::CardInput::values_only(
            Some(c.id.clone()),
            c.card_type_id.clone(),
            c.name.clone(),
            values,
        ),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[test]
fn leader_cards_can_set_their_players_stats() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.deck.leader = Some(LeaderRule {
            label: "Wizard".into(),
            start_zone: "command".into(),
            ..Default::default()
        });
    });
    set_leader_stats(
        &f,
        EMBER_SCOUT,
        json!({
            "resources": {
                HEALTH: { "starting": 30, "max": 35 },
                ENERGY: { "perTurn": 3 }
            },
            "startingHand": 3,
            "drawPerTurn": 2,
            "startingCards": [{ "cardId": FIREBALL, "count": 2 }]
        }),
    )
    .unwrap();
    let mut s = setup(deck(STONE_BRUTE, 12), deck(TIDE_WARDEN, 12), false);
    s.leaders = vec![Some(EMBER_SCOUT.into()), None];

    // The game-wide switch is off: saved stats are ignored.
    let g = Game::new(f.def(), s.clone()).unwrap();
    assert_eq!(res(&g, 0, HEALTH), 20);
    assert_eq!(zone(&g, "hand", 0).cards.len(), 5);
    assert_eq!(zone(&g, "deck", 0).cards.len(), 7);

    f.edit_rules(|r| r.deck.leader.as_mut().unwrap().leader_stats = true);
    let mut g = Game::new(f.def(), s.clone()).unwrap();
    // Player 1's leader sets their stats; Player 2 keeps the game's.
    assert_eq!(res(&g, 0, HEALTH), 30);
    assert_eq!(res(&g, 1, HEALTH), 20);
    assert_eq!(res(&g, 0, ENERGY), 3, "3 per turn instead of 2");
    assert_eq!(zone(&g, "hand", 0).cards.len(), 3);
    assert_eq!(zone(&g, "hand", 1).cards.len(), 5);
    // Two Fireballs are shuffled into the deck: 12 + 2 - 3 in hand.
    assert_eq!(zone(&g, "deck", 0).cards.len(), 11);
    let fireballs = g
        .state()
        .instances
        .values()
        .filter(|i| i.owner == 0 && i.card_id == FIREBALL)
        .count();
    assert_eq!(fireballs, 2);
    assert!(g.state().log.iter().any(|e| matches!(
        &e.event,
        Event::Note { text } if text.starts_with("Player 1's Wizard sets:") && text.contains("Health 30, at most 35")
    )));

    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(zone(&g, "hand", 1).cards.len(), 6, "Player 2 draws 1");
    g.apply(1, Command::EndTurn).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 5, "Player 1 draws 2");
    assert_eq!(res(&g, 0, ENERGY), 6);

    // The leader's maximum holds: a dev heal cannot go above 35.
    let mut dev = setup(deck(STONE_BRUTE, 12), deck(TIDE_WARDEN, 12), true);
    dev.leaders = vec![Some(EMBER_SCOUT.into()), None];
    let mut g = Game::new(f.def(), dev).unwrap();
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: HEALTH.into(),
            amount: 20,
        },
    )
    .unwrap();
    assert_eq!(res(&g, 0, HEALTH), 35);

    // A starting amount above the leader's maximum is refused.
    let err = set_leader_stats(
        &f,
        EMBER_SCOUT,
        json!({ "resources": { HEALTH: { "starting": 40, "max": 35 } } }),
    )
    .unwrap_err();
    assert!(err.contains("above its maximum"), "{err}");
}

#[test]
fn resource_modes_turn_a_resource_off_or_use_the_demo_settings() {
    // Off: players don't have Energy, and cards that cost Energy are free.
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.resource_modes.insert(ENERGY.into(), ResourceMode::Off);
    });
    let def = f.def();
    assert!(!def.uses_resource(ENERGY));
    let mut g = Game::new(
        def,
        setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
    )
    .unwrap();
    assert!(!g.state().players[0].resources.contains_key(ENERGY));
    assert!(g
        .view(Viewer::Player(0))
        .unwrap()
        .players
        .iter()
        .all(|p| !p.resources.iter().any(|r| r.id == ENERGY)));
    let scout = hand_card(&g, 0, EMBER_SCOUT);
    g.apply(0, Command::play(scout, None)).unwrap();
    assert!(zone(&g, "field", 0).cards.contains(&scout));

    // Demo: the demo's Energy settings (+2 a turn), not the edited ones.
    let f = Fixture::new();
    let state = State::load(&f.project.db().conn()).unwrap();
    let (item, data) = state
        .resources
        .iter()
        .find(|(i, _)| i.id == ENERGY)
        .unwrap()
        .clone();
    let mut edited = data.clone();
    edited.generation.per_turn = 5;
    setup::save_item(
        &f.project,
        SetupKind::Resource,
        setup::ItemInput {
            id: Some(item.id.clone()),
            name: item.name.clone(),
            data: serde_json::to_value(&edited).unwrap(),
        },
    )
    .unwrap();
    let start = |f: &Fixture| {
        Game::new(
            f.def(),
            setup(deck(EMBER_SCOUT, 12), deck(TIDE_WARDEN, 12), false),
        )
        .unwrap()
    };
    assert_eq!(
        res(&start(&f), 0, ENERGY),
        5,
        "on: the resource's own settings"
    );
    f.edit_rules(|r| {
        r.resource_modes.insert(ENERGY.into(), ResourceMode::Demo);
    });
    assert_eq!(res(&start(&f), 0, ENERGY), 2, "demo: the demo's settings");

    // Deleting the resource removes its mode from the rules.
    f.edit_rules(|r| {
        r.resource_modes.insert(ENERGY.into(), ResourceMode::Off);
    });
    let usages = setup::usages(f.project.db(), SetupKind::Resource, ENERGY).unwrap();
    assert!(usages
        .iter()
        .any(|u| u.detail == "resource in matches" && !u.blocking));
}

#[test]
fn combat_rules_allow_attacks_and_blocking() {
    const PEBBLE_GOLEM: &str = "cf0de007-0000-4000-8000-000000000020";
    let f = Fixture::demo();

    // Only the player may be attacked: "Attack a Unit" is not offered.
    f.edit_rules(|r| r.combat.attack_cards = false);
    let mut g = demo_match(&f, 5, 1);
    to_main(&mut g);
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    let offered = |g: &Game, id: InstanceId| -> Vec<String> {
        g.view(Viewer::Developer)
            .unwrap()
            .zones
            .iter()
            .filter_map(|z| z.cards.as_ref())
            .flatten()
            .filter(|c| c.instance == id)
            .flat_map(|c| c.activated.iter().map(|a| a.id.clone()))
            .collect()
    };
    let ids = offered(&g, scout);
    assert!(!ids.contains(&ATTACK_UNIT.to_string()), "{ids:?}");
    assert!(ids.contains(&ATTACK_PLAYER.to_string()), "{ids:?}");
    assert!(activate(&mut g, 0, scout, ATTACK_UNIT).is_err());

    // Blocking off: the untapped Golem is never asked to block.
    f.edit_rules(|r| {
        r.combat.attack_cards = true;
        r.combat.blocking = false;
    });
    let mut g = demo_match(&f, 5, 1);
    to_main(&mut g);
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    let golem = from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    assert!(offered(&g, scout).contains(&ATTACK_UNIT.to_string()));
    activate(&mut g, 0, scout, ATTACK_PLAYER).unwrap();
    assert!(g.state().choice.is_none(), "no blocking choice");
    assert_eq!(res(&g, 1, HEALTH), 19, "the attack went through");
    assert_eq!(zone_of(&g, golem), "field");

    // Attacking players off.
    f.edit_rules(|r| {
        r.combat.blocking = true;
        r.combat.attack_players = false;
    });
    let mut g = demo_match(&f, 5, 1);
    to_main(&mut g);
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    assert!(activate(&mut g, 0, scout, ATTACK_PLAYER).is_err());
}

#[test]
fn attack_and_block_triggers_and_restrictions() {
    use cardforge_core::setup::ability::Ability;
    const PEBBLE_GOLEM: &str = "cf0de007-0000-4000-8000-000000000020";
    let f = Fixture::demo();
    let ability = |v: serde_json::Value| -> Ability { serde_json::from_value(v).unwrap() };
    let count = |name: &str, event: &str| {
        ability(json!({
            "abilityVersion": 1, "id": format!("t-{name}"), "name": name,
            "trigger": {"event": event, "source": {"who": "this"}},
            "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": name, "amount": 1}, "target": "this"}]
        }))
    };
    let mut def = (*f.def()).clone();
    def.card_abilities
        .entry(EMBER_SCOUT.into())
        .or_default()
        .extend([count("attacked", "attacks"), count("wasBlocked", "blocked")]);
    def.card_abilities
        .entry(PEBBLE_GOLEM.into())
        .or_default()
        .push(count("blocking", "blocks"));
    let def = Arc::new(def);
    let start = |def: &Arc<GameDef>| {
        let decks = demo::decks();
        let mut s = setup(decks[5].card_ids(), decks[1].card_ids(), true);
        s.leaders = vec![decks[5].leader_id.clone(), decks[1].leader_id.clone()];
        let mut g = Game::new(def.clone(), s).unwrap();
        to_main(&mut g);
        g
    };
    let counter = |g: &Game, id: InstanceId, name: &str| {
        g.state().instances[&id]
            .counters
            .get(name)
            .copied()
            .unwrap_or(0)
    };

    // Attacking and being blocked trigger on the attacker, blocking on the
    // blocker; the triggers resolve before the attack does.
    let mut g = start(&def);
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    let golem = from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    activate(&mut g, 0, scout, ATTACK_PLAYER).unwrap();
    g.apply(1, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(counter(&g, golem, "blocking"), 1);
    let log: Vec<String> = g
        .view(Viewer::Player(1))
        .unwrap()
        .log
        .iter()
        .map(|l| l.text.clone())
        .collect();
    let at = |line: &str| {
        log.iter()
            .position(|l| l == line)
            .unwrap_or_else(|| panic!("{line}: {log:?}"))
    };
    at("Ember Scout attacks.");
    at("Pebble Golem blocks Ember Scout.");
    // The Scout's counters went on before the blocked attack destroyed it.
    let resolved = at("Attack the player resolved.");
    assert!(at("Ember Scout's attacked counters went from 0 to 1.") < resolved);
    assert!(at("Ember Scout's wasBlocked counters went from 0 to 1.") < resolved);
    assert_eq!(zone_of(&g, scout), "discard");

    // An unblocked attack only triggers "attacks".
    let mut g = start(&def);
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    activate(&mut g, 0, scout, ATTACK_PLAYER).unwrap();
    assert_eq!(counter(&g, scout, "attacked"), 1);
    assert_eq!(counter(&g, scout, "wasBlocked"), 0);

    // "Can't block": the Golem is not offered as a blocker.
    let restrict = |what: &str| {
        ability(json!({
            "abilityVersion": 1, "id": format!("r-{what}"), "name": format!("Can't {what}"),
            "trigger": {"event": "ongoing"},
            "steps": [{"do": "effect", "effect": "cardforge.restrict", "params": {"what": what}, "target": "this"}]
        }))
    };
    let mut d = (*def).clone();
    d.card_abilities
        .entry(PEBBLE_GOLEM.into())
        .or_default()
        .push(restrict("block"));
    let mut g = start(&Arc::new(d));
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    let health = res(&g, 1, HEALTH);
    activate(&mut g, 0, scout, ATTACK_PLAYER).unwrap();
    assert!(g.state().choice.is_none(), "no one may block");
    assert_eq!(res(&g, 1, HEALTH), health - 1);

    // "Can't attack": the Scout's attacks can't be used.
    let mut d = (*def).clone();
    d.card_abilities
        .entry(EMBER_SCOUT.into())
        .or_default()
        .push(restrict("attack"));
    let mut g = start(&Arc::new(d));
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    assert!(activate(&mut g, 0, scout, ATTACK_PLAYER).is_err());
    assert!(activate(&mut g, 0, scout, ATTACK_UNIT).is_err());

    // "Can't be blocked", optionally except by cards with a keyword.
    let evade = |unless: Option<&str>| {
        let mut params = json!({"what": "beBlocked"});
        if let Some(k) = unless {
            params["unlessKeyword"] = json!(k);
        }
        ability(json!({
            "abilityVersion": 1, "id": "evade", "name": "Evade",
            "trigger": {"event": "ongoing"},
            "steps": [{"do": "effect", "effect": "cardforge.restrict", "params": params, "target": "this"}]
        }))
    };
    let some_keyword = def.keywords[0].0.clone();
    let blocker_offered = |a: Ability, give_golem: bool| {
        let mut d = (*def).clone();
        d.card_abilities
            .entry(EMBER_SCOUT.into())
            .or_default()
            .push(a);
        if give_golem {
            let k = some_keyword.clone();
            d.card_abilities
                .entry(PEBBLE_GOLEM.into())
                .or_default()
                .push(ability(json!({
                    "abilityVersion": 1, "id": "kw", "name": "Has it",
                    "trigger": {"event": "ongoing"},
                    "steps": [{"do": "effect", "effect": "cardforge.add-keyword", "params": {"keyword": k}, "target": "this"}]
                })));
        }
        let mut g = start(&Arc::new(d));
        let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
        from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
        activate(&mut g, 0, scout, ATTACK_PLAYER).unwrap();
        g.state().choice.is_some()
    };
    assert!(
        !blocker_offered(evade(None), false),
        "can't be blocked at all"
    );
    assert!(
        !blocker_offered(evade(Some(&some_keyword)), false),
        "only cards with the keyword may block"
    );
    assert!(
        blocker_offered(evade(Some(&some_keyword)), true),
        "a card with the keyword may block"
    );
}

#[test]
fn demo_guard_must_be_attacked_first() {
    const PEBBLE_GOLEM: &str = "cf0de007-0000-4000-8000-000000000020";
    let f = Fixture::demo();
    // Fire against Earth.
    let mut g = demo_match(&f, 0, 1);
    to_main(&mut g);
    assert_eq!(g.state().active_player, 0);
    let pebble = from_deck(&mut g, 1, PEBBLE_GOLEM, "field");
    let scout = from_deck(&mut g, 0, EMBER_SCOUT, "field");
    let usable = |g: &Game, ability: &str| {
        g.view(Viewer::Player(0))
            .unwrap()
            .actions
            .unwrap()
            .activate
            .iter()
            .any(|a| a.instance == scout && a.ability == ability)
    };
    // No Guard: the Scout may attack the Golem or the player.
    assert!(usable(&g, ATTACK_UNIT));
    assert!(usable(&g, ATTACK_PLAYER));

    // With a Guard Unit on the other side, only it can be attacked.
    let moss = from_deck(&mut g, 1, MOSS_GOLEM, "field");
    assert!(!usable(&g, ATTACK_PLAYER), "the player is behind the Guard");
    assert!(activate(&mut g, 0, scout, ATTACK_PLAYER).is_err());
    activate(&mut g, 0, scout, ATTACK_UNIT).unwrap();
    // The Guard is the only Unit offered, so it is picked: it takes 1 damage.
    while let Some(c) = g.state().choice.clone() {
        assert!(
            c.options
                .iter()
                .all(|o| *o != TargetValue::Card { instance: pebble }),
            "the Golem without Guard is not offered"
        );
        g.apply(c.player, Command::Choose { options: vec![0] })
            .unwrap();
    }
    assert_eq!(value(&g, moss, "health"), 2, "1 damage to the 1/3 Guard");
    assert_eq!(
        value(&g, pebble, "health"),
        2,
        "the other Golem is untouched"
    );
}
