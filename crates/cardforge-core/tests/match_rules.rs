//! Match setup and ending options from the rules: mulligans, a bonus for
//! players going later, opening deals, phases skipped on the first turn,
//! win conditions built from conditions, turn limits and the game's own
//! words for card states. Runs on the demo game.

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use std::sync::Arc;

const ENERGY: &str = "cf0de002-0000-4000-8000-000000000001";
const HEALTH: &str = "cf0de002-0000-4000-8000-000000000002";
const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";
const TIDE_WARDEN: &str = "cf0de007-0000-4000-8000-000000000003";

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "Match Rules", "").unwrap();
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

    fn try_rules(&self, f: impl FnOnce(&mut GameRules)) -> Result<(), String> {
        let mut rules = setup::get_rules(self.project.db()).unwrap();
        f(&mut rules);
        setup::save_rules(&self.project, &rules)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn start(&self) -> Game {
        Game::new(
            self.def(),
            MatchSetup {
                board: None,
                format: None,
                secondary: vec![],
                seed: 11,
                decks: vec![
                    vec![EMBER_SCOUT.to_string(); 30],
                    vec![TIDE_WARDEN.to_string(); 30],
                ],
                first_player: Some(0),
                developer_mode: false,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                background: Default::default(),
            },
        )
        .unwrap()
    }
}

fn zone<'a>(g: &'a Game, id: &str, owner: usize) -> &'a ZoneState {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner == Some(owner))
        .unwrap()
}

fn log_text(g: &Game) -> String {
    g.view(Viewer::Developer)
        .or_else(|_| g.view(Viewer::Spectator))
        .unwrap()
        .log
        .iter()
        .map(|l| l.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn mulligans_redraw_with_fewer_cards_in_turn_order() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.setup.mulligan = Some(MulliganRules {
            max: 2,
            fewer_each_time: 1,
            free_first: true,
            ..Default::default()
        })
    });
    let mut g = f.start();
    // Nothing starts until everyone has decided.
    assert_eq!(g.state().turn, 0);
    let c = g.state().choice.clone().expect("player 1 is asked");
    assert_eq!(c.player, 0);
    assert_eq!(c.labels[0], "Keep");
    assert_eq!(g.view(Viewer::Player(1)).unwrap().mulligan, Some(0));
    // Other commands wait.
    assert!(g.apply(0, Command::NextPhase).is_err());
    // Only the deciding player may answer.
    assert!(g.apply(1, Command::Choose { options: vec![0] }).is_err());

    // First mulligan is free: still 7 cards; the second draws 6.
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 7);
    assert_eq!(zone(&g, "deck", 0).cards.len(), 23);
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 6);
    assert_eq!(zone(&g, "deck", 0).cards.len(), 24);
    // No mulligans left: player 2 is asked next.
    let c = g.state().choice.clone().unwrap();
    assert_eq!(c.player, 1);
    g.apply(1, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(g.state().turn, 1);
    assert!(g.state().mulligan.is_none());
    assert!(g.state().choice.is_none());
    assert_eq!(zone(&g, "hand", 1).cards.len(), 7);
    let log = log_text(&g);
    assert!(
        log.contains("Player 1 takes a mulligan and draws 6 cards."),
        "{log}"
    );
    assert!(log.contains("Player 2 keeps their hand."), "{log}");

    // A replay reaches the same state.
    let again = Game::replay(f.def(), g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn later_players_get_cards_and_resources() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.setup.later_player_cards = 1;
        r.setup.later_player_resources.insert(HEALTH.into(), 3);
    });
    let g = f.start();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 7);
    assert_eq!(zone(&g, "hand", 1).cards.len(), 8);
    let health = |p: usize| g.state().players[p].resources[HEALTH];
    assert_eq!(health(1), health(0) + 3);
}

#[test]
fn opening_deals_move_cards_from_the_deck() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.zones.push(Zone {
            id: "prizes".into(),
            name: "Prizes".into(),
            role: ZoneRole::Other,
            visibility: Visibility::Public,
            ordered: true,
            shared: false,
            max_cards: None,
        });
        r.setup.opening_deals.push(OpeningDeal {
            zone: "prizes".into(),
            count: 3,
            face_down: true,
        });
    });
    let g = f.start();
    for p in 0..2 {
        assert_eq!(zone(&g, "prizes", p).cards.len(), 3);
        assert!(zone(&g, "prizes", p)
            .cards
            .iter()
            .all(|i| g.state().instances[i].face_down));
    }
    assert_eq!(zone(&g, "deck", 1).cards.len(), 30 - 7 - 3);
    // Face-down prizes are hidden from the other player.
    let v = g.view(Viewer::Player(1)).unwrap();
    let prizes = v
        .zones
        .iter()
        .find(|z| z.zone == "prizes" && z.owner == Some(0))
        .unwrap();
    let json = serde_json::to_string(prizes).unwrap();
    assert!(!json.contains(EMBER_SCOUT), "{json}");

    // The deck and the hand cannot be dealt to, and deals need a real zone.
    let e = f
        .try_rules(|r| r.setup.opening_deals[0].zone = "hand".into())
        .unwrap_err();
    assert!(e.contains("deck or the hand"), "{e}");
    let e = f
        .try_rules(|r| r.setup.opening_deals[0].zone = "nowhere".into())
        .unwrap_err();
    assert!(e.contains("nowhere"), "{e}");
}

#[test]
fn phases_skipped_on_the_first_turn() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        let main = r.phases.iter_mut().find(|p| p.id == "main").unwrap();
        main.skip_first_turn = Some(FirstTurnSkip::FirstPlayer);
    });
    let mut g = f.start();
    g.apply(0, Command::NextPhase).unwrap(); // draw
    g.apply(0, Command::NextPhase).unwrap(); // main is skipped: end
    assert_eq!(g.view(Viewer::Player(0)).unwrap().phase.id, "end");
    assert!(log_text(&g).contains("The Main phase is skipped on the first turn."));
    g.apply(0, Command::EndTurn).unwrap();
    // The second player's turn has its Main phase.
    g.apply(1, Command::NextPhase).unwrap();
    g.apply(1, Command::NextPhase).unwrap();
    assert_eq!(g.view(Viewer::Player(1)).unwrap().phase.id, "main");

    // Every player's first turn.
    f.edit_rules(|r| {
        let main = r.phases.iter_mut().find(|p| p.id == "main").unwrap();
        main.skip_first_turn = Some(FirstTurnSkip::EveryPlayer);
    });
    let mut g = f.start();
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::NextPhase).unwrap();
    g.apply(1, Command::NextPhase).unwrap();
    assert_eq!(g.view(Viewer::Player(1)).unwrap().phase.id, "end");

    // Not every phase can be skipped.
    let e = f
        .try_rules(|r| {
            for p in &mut r.phases {
                p.skip_first_turn = Some(FirstTurnSkip::FirstPlayer);
            }
        })
        .unwrap_err();
    assert!(e.contains("at least one phase"), "{e}");
}

#[test]
fn condition_win_rules() {
    let f = Fixture::new();
    // A player with 8 or more cards in hand wins.
    f.edit_rules(|r| {
        r.win_conditions.push(WinCondition::Condition {
            condition: Condition::CardCount {
                zone: "hand".into(),
                owner: Owner::Mine,
                card_type_id: None,
                element_id: None,
                keyword_id: None,
                comparison: Comparison::AtLeast,
                count: 8,
            },
            result: WinResult::Win,
            description: "holds eight cards".into(),
        })
    });
    let mut g = f.start();
    assert_eq!(g.state().status, Status::Playing);
    g.apply(0, Command::EndTurn).unwrap(); // player 2 draws to 8
    match &g.state().status {
        Status::Finished { winners, .. } => assert_eq!(winners, &vec![1]),
        s => panic!("{s:?}"),
    }
    assert!(log_text(&g).contains("Player 2 won: holds eight cards."));

    // "Lose" with no description uses the condition's own words.
    f.edit_rules(|r| {
        r.win_conditions.pop();
        r.win_conditions.push(WinCondition::Condition {
            condition: Condition::ResourceAtLeast {
                resource_id: ENERGY.into(),
                amount: 0,
            },
            result: WinResult::Lose,
            description: String::new(),
        })
    });
    let g = f.start();
    assert!(matches!(g.state().status, Status::Finished { .. }));

    // Paying is not a check, and conditions cannot name "this" card.
    let e = f
        .try_rules(|r| {
            r.win_conditions.push(WinCondition::Condition {
                condition: Condition::ResourceCost {
                    resource_id: ENERGY.into(),
                    amount: Some(1),
                },
                result: WinResult::Win,
                description: String::new(),
            })
        })
        .unwrap_err();
    assert!(e.contains("have at least"), "{e}");
}

#[test]
fn turn_limit_picks_the_most_of_a_resource() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.win_conditions.push(WinCondition::TurnLimit {
            turns: 2,
            resource_id: Some(HEALTH.into()),
        });
        r.setup.later_player_resources.insert(HEALTH.into(), 1);
    });
    let mut g = f.start();
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().status, Status::Playing);
    g.apply(1, Command::EndTurn).unwrap();
    match &g.state().status {
        Status::Finished { winners, reason } => {
            assert_eq!(winners, &vec![1]);
            assert!(reason.contains("turn limit"), "{reason}");
        }
        s => panic!("{s:?}"),
    }

    // A tie: nobody wins.
    f.edit_rules(|r| r.setup.later_player_resources.clear());
    let mut g = f.start();
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    match &g.state().status {
        Status::Finished { winners, .. } => assert!(winners.is_empty()),
        s => panic!("{s:?}"),
    }
    // A resource the turn limit names cannot be deleted.
    let usages = setup::refs::usages_of(
        &State::load(&f.project.db().conn()).unwrap(),
        &setup::refs::Target::Item(SetupKind::Resource, HEALTH.into()),
    );
    assert!(usages.iter().any(|u| u.detail == "turn limit"));
}

#[test]
fn game_terms_name_card_states_in_the_log() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.terms.tapped = "Exhausted".into();
        r.terms.untapped = "Ready".into();
    });
    let def = f.def();
    let mut g = Game::new(
        def,
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed: 3,
            decks: vec![
                vec![EMBER_SCOUT.to_string(); 20],
                vec![TIDE_WARDEN.to_string(); 20],
            ],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    let card = zone(&g, "hand", 0).cards[0];
    g.apply(
        0,
        Command::SetCardState {
            instance: card,
            state: CardStateKind::Tapped,
            value: true,
        },
    )
    .unwrap();
    assert!(log_text(&g).contains("Ember Scout is now Exhausted."));
    let v = g.view(Viewer::Player(0)).unwrap();
    assert_eq!(v.terms.tapped(), "Exhausted");
    assert_eq!(v.terms.face_down(), "Face down");
    let e = f
        .try_rules(|r| r.terms.face_down = "x".repeat(30))
        .unwrap_err();
    assert!(e.contains("24"), "{e}");
}

#[test]
fn bottom_mulligans_draw_a_full_hand_then_put_cards_on_the_bottom() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.setup.mulligan = Some(MulliganRules {
            max: 2,
            style: MulliganStyle::Bottom,
            ..Default::default()
        })
    });
    let mut g = f.start();
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 7, "always a full hand");
    // Out of mulligans: they keep, and put 2 cards on the bottom.
    let c = g.state().choice.clone().unwrap();
    assert_eq!(c.player, 0);
    assert_eq!(c.labels.len(), 7);
    let first = zone(&g, "hand", 0).cards[3];
    g.apply(0, Command::Choose { options: vec![3] }).unwrap();
    assert_eq!(*zone(&g, "deck", 0).cards.last().unwrap(), first);
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 5);
    // Player 2 keeps at once: nothing to put back.
    g.apply(1, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(g.state().turn, 1);
    assert_eq!(zone(&g, "hand", 1).cards.len(), 7);
    let again = Game::replay(f.def(), g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn running_out_of_time_puts_random_cards_on_the_bottom_without_naming_them() {
    let f = Fixture::new();
    f.edit_rules(|r| {
        r.setup.mulligan = Some(MulliganRules {
            max: 1,
            style: MulliganStyle::Bottom,
            ..Default::default()
        })
    });
    let mut g = f.start();
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert_eq!(g.state().choice.as_ref().unwrap().labels.len(), 7);
    g.apply(0, Command::TimeOut).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 6);
    let log = g.view(Viewer::Player(1)).unwrap().log;
    let line = log
        .iter()
        .map(|l| l.text.as_str())
        .find(|t| t.contains("ran out of time"))
        .expect("the time-out is in the log");
    assert!(line.contains("a random choice was made"), "{line}");
    assert!(!line.contains("Ember Scout"), "{line}");
}
