//! Tutorials: recording steps, leading the player through them, the
//! opponent's script, and the Player's side. Runs on the demo game.

use cardforge_core::decks;
use cardforge_core::engine::bench::{Bench, BenchView};
use cardforge_core::engine::tutorial::{self, Spot, TutorialState, TutorialView};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::{self, key::KeyStore};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards;
use cardforge_core::setup::demo;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::scenario::{PuzzleData, ScenarioCard, ScenarioData, ScenarioPlayer};
use cardforge_core::setup::tutorial::*;
use cardforge_core::setup::{self, ItemInput};

const ME: Viewer = Viewer::Player(0);

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
    registry: Registry,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path(), "Tutorials", "").unwrap();
    demo::add(&project).unwrap();
    Fixture {
        _dir: dir,
        project,
        registry: Registry {
            effects: vec![],
            conflicts: vec![],
        },
    }
}

impl Fixture {
    fn card(&self, name: &str) -> String {
        cards::list(self.project.db(), &Default::default())
            .unwrap()
            .into_iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no card {name}"))
            .id
    }

    fn place(&self, name: &str, player: usize, zone: &str, copies: u32) -> ScenarioCard {
        serde_json::from_value(serde_json::json!({
            "cardId": self.card(name), "player": player, "zone": zone, "copies": copies,
        }))
        .unwrap()
    }

    /// Player 1 to act in the main phase with two lands and two bolts.
    fn board(&self) -> ScenarioData {
        ScenarioData {
            phase: Some("main".into()),
            players: vec![ScenarioPlayer::default(); 2],
            cards: vec![
                self.place("Ember Crag", 0, "lands", 2),
                self.place("Ember Crag", 0, "hand", 1),
                self.place("Searing Bolt", 0, "hand", 2),
                self.place("Ember Crag", 0, "deck", 10),
                self.place("Mossy Hollow", 1, "hand", 2),
                self.place("Mossy Hollow", 1, "deck", 10),
            ],
            tutorial: Some(TutorialData::default()),
            ..Default::default()
        }
    }

    fn save(&self, id: Option<&str>, name: &str, d: &ScenarioData) -> String {
        setup::save_item(
            &self.project,
            SetupKind::Scenario,
            ItemInput {
                id: id.map(String::from),
                name: name.into(),
                data: serde_json::to_value(d).unwrap(),
            },
        )
        .unwrap()
        .id
    }

    fn read(&self, id: &str) -> ScenarioData {
        let i = setup::get_item(&self.project.db().conn(), SetupKind::Scenario, id)
            .unwrap()
            .unwrap();
        serde_json::from_value(i.data).unwrap()
    }

    fn tutorial(&self, id: &str) -> TutorialData {
        self.read(id).tutorial.unwrap()
    }

    fn play(&self, id: &str) -> Bench {
        let s = tutorial::setup(&self.project, id, "Kim").unwrap();
        Bench::start(&self.project, &self.registry, s).unwrap()
    }

    fn check(&self, id: &str) -> tutorial::TutorialCheck {
        tutorial::prepare(&self.project, &self.registry, id)
            .unwrap()
            .run(true)
    }

    fn play_card(&self, name: &str) -> TutorialMove {
        serde_json::from_value(serde_json::json!({"type": "play", "cardId": self.card(name)}))
            .unwrap()
    }
}

fn step(text: &str, wait: Option<TutorialMove>) -> TutorialStep {
    TutorialStep {
        text: text.into(),
        wait,
        ..Default::default()
    }
}

fn go(b: &mut Bench, player: usize, c: Command) -> BenchView {
    let v = b.apply(player, c, ME).unwrap();
    assert!(v.error.is_none(), "{:?}", v.error);
    v
}

fn in_hand(b: &Bench, f: &Fixture, player: usize, name: &str) -> InstanceId {
    let id = f.card(name);
    let s = b.game().state();
    s.instances
        .values()
        .find(|i| i.owner == player && i.card_id == id && s.zones[i.zone].zone_id == "hand")
        .unwrap_or_else(|| panic!("no {name} in hand"))
        .id
}

fn put(id: InstanceId) -> Command {
    Command::PlayCard {
        instance: id,
        zone: None,
        onto: None,
        payment: vec![],
        pool_payment: Default::default(),
        face_down: false,
        x: None,
        materials: vec![],
        space: None,
    }
}

fn shown(b: &Bench) -> TutorialView {
    b.view(ME, None).unwrap().tutorial.unwrap()
}

/// Let the opponent act until it is the player's turn to do something.
fn opponent(b: &mut Bench) {
    for _ in 0..200 {
        if !b.view(ME, None).unwrap().ai_to_act {
            return;
        }
        b.ai_step(ME).unwrap();
    }
    panic!("the opponent never finished");
}

/// Record: play a land, end the turn; the opponent plays a land and ends
/// theirs; draw through to the next turn and end it.
fn recorded(f: &Fixture) -> String {
    let id = f.save(None, "First steps", &f.board());
    let s = tutorial::recording(&f.project, &id, false).unwrap();
    let mut b = Bench::start(&f.project, &f.registry, s).unwrap();
    let v = b.view(Viewer::Developer, None).unwrap();
    assert!(v.records_tutorial.as_deref() == Some(id.as_str()) && v.tutorial.is_none());
    let land = in_hand(&b, f, 0, "Ember Crag");
    go(&mut b, 0, put(land));
    go(&mut b, 0, Command::EndTurn);
    let theirs = in_hand(&b, f, 1, "Mossy Hollow");
    while b.game().state().phase != 0
        && b.game().def().phase_ids()[b.game().state().phase] != "main"
    {
        go(&mut b, 1, Command::NextPhase);
    }
    if b.apply(1, put(theirs), ME).unwrap().error.is_some() {
        go(&mut b, 1, Command::NextPhase);
        go(&mut b, 1, put(theirs));
    }
    go(&mut b, 1, Command::EndTurn);
    go(&mut b, 0, Command::EndTurn);
    assert_eq!(tutorial::keep_recording(&f.project, &b).unwrap(), 3);
    id
}

/// Sell Searing Bolts for 1 Energy each, straight to the buyer's hand.
fn add_shop(f: &Fixture) {
    let snap = setup::snapshot(f.project.db()).unwrap();
    let energy = &snap
        .resources
        .iter()
        .find(|r| r.name == "Energy")
        .unwrap()
        .id;
    let mut rules = snap.rules.clone();
    for z in [
        serde_json::json!({"id": "row", "name": "Row", "shared": true}),
        serde_json::json!({"id": "supply", "name": "Supply", "shared": true, "visibility": "hidden", "ordered": true}),
    ] {
        rules.zones.push(serde_json::from_value(z).unwrap());
    }
    rules.markets = serde_json::from_value(serde_json::json!([{
        "id": "shop", "name": "Shop", "row": "row", "deck": "supply", "size": 1, "refill": "turnStarts",
        "resource": energy, "price": {"kind": "fixed", "amount": 1}, "to": "hand",
        "cards": [{"cardId": f.card("Searing Bolt"), "count": 3}],
    }]))
    .unwrap();
    setup::save_rules(&f.project, &rules).unwrap();
}

#[test]
fn a_recorded_match_becomes_steps_that_lead_the_player() {
    let f = fixture();
    let id = recorded(&f);
    let t = f.tutorial(&id);
    let texts: Vec<_> = t.steps.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(
        texts,
        ["Play Ember Crag.", "End your turn.", "End your turn."]
    );
    assert!(t
        .script
        .iter()
        .any(|m| matches!(&m.action, TutorialMove::Play { card_id, .. } if *card_id == f.card("Mossy Hollow"))));
    let c = f.check(&id);
    assert!(c.problem.is_none(), "{c:?}");

    // The player: only the land may be played, and it is pointed at.
    let mut b = f.play(&id);
    let v = b.view(ME, None).unwrap();
    let land = in_hand(&b, &f, 0, "Ember Crag");
    let a = v.view.actions.as_ref().unwrap();
    assert_eq!(
        a.play.iter().map(|p| p.instance).collect::<Vec<_>>(),
        [land]
    );
    assert!(!a.end_turn && !a.next_phase && !a.concede && a.activate.is_empty());
    let t = v.tutorial.unwrap();
    assert_eq!((t.step, t.steps, t.state), (0, 3, TutorialState::Move));
    assert_eq!(t.point, Some(Spot::Card { instance: land }));
    assert!(matches!(t.to, Some(Spot::Zone { .. })));

    let bolt = in_hand(&b, &f, 0, "Searing Bolt");
    let refused = b.apply(0, put(bolt), ME).unwrap();
    assert!(refused.error.unwrap().contains("something else"));
    assert!(b.apply(0, Command::EndTurn, ME).unwrap().error.is_some());
    assert!(b.game().record().commands.is_empty());

    go(&mut b, 0, put(land));
    assert_eq!(
        shown(&b).point,
        Some(Spot::Button {
            button: TutorialButton::EndTurn
        })
    );
    go(&mut b, 0, Command::EndTurn);
    assert_eq!(shown(&b).state, TutorialState::Waiting);
    opponent(&mut b);
    // The opponent did what the script says, not what it would choose.
    let hollow = f.card("Mossy Hollow");
    let s = b.game().state();
    let lands = s
        .instances
        .values()
        .filter(|i| i.card_id == hollow && s.zones[i.zone].zone_id == "lands");
    assert_eq!(lands.count(), 1);
    assert!(b.finished_tutorial().is_none());
    go(&mut b, 0, Command::EndTurn);
    assert_eq!(b.finished_tutorial(), Some(id));
    // The match can go on normally after the last step.
    opponent(&mut b);
    let v = b.view(ME, None).unwrap();
    assert_eq!(v.tutorial.unwrap().state, TutorialState::Done);
    assert!(v.view.actions.unwrap().end_turn);
}

#[test]
fn recording_again_keeps_the_messages() {
    let f = fixture();
    let id = recorded(&f);
    let mut d = f.read(&id);
    let t = d.tutorial.as_mut().unwrap();
    t.steps[0].text = "Lands pay for your cards.".into();
    t.steps.insert(0, step("Welcome!", None));
    t.steps.push(step("Well done.", None));
    t.ending = "Now play a real match.".into();
    f.save(Some(&id), "First steps", &d);

    // A different second move: what comes after it is new.
    let s = tutorial::recording(&f.project, &id, false).unwrap();
    let mut b = Bench::start(&f.project, &f.registry, s).unwrap();
    assert!(tutorial::keep_recording(&f.project, &b).is_err());
    let land = in_hand(&b, &f, 0, "Ember Crag");
    go(&mut b, 0, put(land));
    go(&mut b, 0, Command::NextPhase);
    tutorial::keep_recording(&f.project, &b).unwrap();
    let t = f.tutorial(&id);
    let texts: Vec<_> = t.steps.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Welcome!",
            "Lands pay for your cards.",
            "Go to the next phase."
        ]
    );
    assert_eq!(t.ending, "Now play a real match.");

    // Testing tools have no place in a tutorial.
    go(
        &mut b,
        0,
        Command::Draw {
            player: 0,
            count: 1,
        },
    );
    let e = tutorial::keep_recording(&f.project, &b).unwrap_err();
    assert!(e.to_string().contains("testing tools"), "{e}");
}

#[test]
fn messages_hold_the_match_and_free_steps_do_not() {
    let f = fixture();
    let mut d = f.board();
    d.tutorial = Some(TutorialData {
        steps: vec![
            TutorialStep {
                point: Some(TutorialPoint::Player { player: 1 }),
                ..step("This is your rival.", None)
            },
            TutorialStep {
                free: true,
                ..step(
                    "Play a land when you like.",
                    Some(f.play_card("Ember Crag")),
                )
            },
            step("Now end your turn.", Some(TutorialMove::EndTurn)),
            TutorialStep {
                early: true,
                ..step("Watch what they do.", None)
            },
            step("Your turn again.", None),
        ],
        ..Default::default()
    });
    let id = f.save(None, "Messages", &d);
    assert!(f.check(&id).problem.is_none());
    let mut b = f.play(&id);
    let v = b.view(ME, None).unwrap();
    let t = v.tutorial.unwrap();
    assert_eq!(t.state, TutorialState::Read);
    assert_eq!(t.point, Some(Spot::Player { player: 1 }));
    assert!(v.view.actions.unwrap().play.is_empty());
    let bolt = in_hand(&b, &f, 0, "Searing Bolt");
    let e = b.apply(0, put(bolt), ME).unwrap().error.unwrap();
    assert!(e.contains("read the message"), "{e}");
    // Next does nothing on a step that waits for a move.
    b.tutorial_next();
    b.tutorial_next();
    assert_eq!(shown(&b).step, 1);

    // Free: another card first, then the one asked for.
    let v = b.view(ME, None).unwrap();
    let a = v.view.actions.unwrap();
    assert!(a.end_turn);
    let tap = a.activate[0].clone();
    go(
        &mut b,
        0,
        Command::Activate {
            instance: tap.instance,
            ability: tap.ability,
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        },
    );
    go(&mut b, 0, put(bolt));
    while let Some(c) = b.game().state().choice.clone() {
        let options = (0..c.min.max(1) as usize).collect();
        go(&mut b, c.player, Command::Choose { options });
    }
    assert_eq!(shown(&b).step, 1);
    let land = in_hand(&b, &f, 0, "Ember Crag");
    go(&mut b, 0, put(land));
    assert_eq!(shown(&b).step, 2);
    go(&mut b, 0, Command::EndTurn);
    // The opponent waits until the message is read.
    let v = b.view(ME, None).unwrap();
    assert_eq!(v.tutorial.as_ref().unwrap().text, "Watch what they do.");
    assert!(!v.ai_to_act);

    // A saved match goes on at the same step.
    b.save_record(&f.project).unwrap();
    let r = Bench::resume(&f.project, &f.registry).unwrap();
    assert_eq!(shown(&r), v.tutorial.unwrap());

    b.tutorial_next();
    assert!(b.view(ME, None).unwrap().ai_to_act);
    opponent(&mut b);
    assert_eq!(shown(&b).text, "Your turn again.");
    b.tutorial_next();
    assert_eq!(shown(&b).state, TutorialState::Done);
    // Starting over starts the steps over.
    b.restart(&f.project, &f.registry).unwrap();
    assert_eq!(shown(&b).step, 0);
}

#[test]
fn a_step_that_cannot_be_done_is_found_and_never_traps_the_player() {
    let f = fixture();
    let mut d = f.board();
    d.tutorial = Some(TutorialData {
        steps: vec![
            step("Hello.", None),
            step("Play a troll.", Some(f.play_card("Mossy Hollow"))),
            step("End.", Some(TutorialMove::EndTurn)),
        ],
        ..Default::default()
    });
    let id = f.save(None, "Broken", &d);
    let p = f.check(&id).problem.unwrap();
    assert_eq!(p.step, 1);
    assert!(p.why.contains("Mossy Hollow cannot be played"), "{}", p.why);
    let mut b = f.play(&id);
    b.tutorial_next();
    assert_eq!(shown(&b).state, TutorialState::Stuck);
    assert!(b.view(ME, None).unwrap().view.actions.unwrap().end_turn);
    b.tutorial_next();
    assert_eq!(shown(&b).step, 2);

    d.tutorial = Some(TutorialData::default());
    f.save(Some(&id), "Broken", &d);
    assert!(f.check(&id).problem.unwrap().why.contains("no steps"));
}

#[test]
fn tutorials_are_checked_when_saved() {
    let f = fixture();
    decks::add_demo(&f.project).unwrap();
    let fails = |d: &ScenarioData| {
        setup::save_item(
            &f.project,
            SetupKind::Scenario,
            ItemInput {
                id: None,
                name: "X".into(),
                data: serde_json::to_value(d).unwrap(),
            },
        )
        .unwrap_err()
        .to_string()
    };
    let mut d = f.board();
    d.puzzle = Some(PuzzleData::default());
    assert!(fails(&d).contains("not both"));
    let mut d = f.board();
    d.players[0].deck_id = Some(decks::list(f.project.db()).unwrap()[0].id.clone());
    assert!(fails(&d).contains("fixed order"));
    let mut d = f.board();
    d.tutorial.as_mut().unwrap().script = vec![ScriptedMove {
        turn: 1,
        player: 0,
        action: TutorialMove::EndTurn,
    }];
    assert!(fails(&d).contains("opponents"));
}

#[test]
fn players_are_offered_the_tutorials_of_a_published_game_once() {
    let mut f = fixture();
    decks::add_demo(&f.project).unwrap();
    let id = recorded(&f);
    let mut broken = f.board();
    broken.tutorial.as_mut().unwrap().steps =
        vec![step("Nope.", Some(f.play_card("Mossy Hollow")))];
    let second = f.save(None, "Second", &broken);

    let dir = tempfile::tempdir().unwrap();
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    let key = KeyStore::new(&dir.path().join("keys"))
        .create("Maker")
        .unwrap();
    let mut req = publish::defaults(&f.project).unwrap().request;
    req.decks = decks::list(f.project.db())
        .unwrap()
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    let c = publish::check(&f.project, &f.registry, Some(&key), &req).unwrap();
    assert!(
        c.warnings
            .iter()
            .any(|w| w.contains("\"Second\" cannot be followed (step 1:")),
        "{:?}",
        c.warnings
    );
    assert!(!c.warnings.iter().any(|w| w.contains("First steps")));
    publish::player_terms::save(&f.project, "Be kind to each other.").unwrap();
    let file = publish::publish(&mut f.project, &f.registry, &sandbox, &key, &req, None)
        .unwrap()
        .path;

    let library = Library::new(&dir.path().join("player"));
    let game_id = library.install(&file, &sandbox).unwrap().id;
    let game = library.open(&game_id).unwrap();
    let t = library.tutorials(&game_id, &game).unwrap();
    assert!(t.offer);
    let names: Vec<_> = t
        .tutorials
        .iter()
        .map(|t| (t.name.as_str(), t.done))
        .collect();
    assert_eq!(names, [("First steps", false), ("Second", false)]);
    library.tutorial_offered(&game_id).unwrap();
    assert!(!library.tutorials(&game_id, &game).unwrap().offer);

    // The steps name the published game's own cards.
    let s = library
        .tutorial_setup(&game, &t.tutorials[0].id, "Kim")
        .unwrap();
    let mut b = Bench::start(&game, &f.registry, s).unwrap();
    assert!(!library.tutorial_done(&game_id, &game, &b).unwrap());
    while b.finished_tutorial().is_none() {
        let v = b.view(ME, None).unwrap();
        let c = match v.tutorial.unwrap().point {
            Some(Spot::Card { instance }) => put(instance),
            Some(Spot::Button { .. }) => Command::EndTurn,
            _ => {
                opponent(&mut b);
                continue;
            }
        };
        go(&mut b, 0, c);
    }
    assert!(library.tutorial_done(&game_id, &game, &b).unwrap());
    assert!(library.tutorials(&game_id, &game).unwrap().tutorials[0].done);
    assert!(library
        .reward_match(&game_id, &game, b.game())
        .unwrap()
        .is_none());
    let _ = (id, second);
}

#[test]
fn a_step_can_ask_the_player_to_buy_a_card() {
    let f = fixture();
    add_shop(&f);
    let energy = setup::snapshot(f.project.db())
        .unwrap()
        .resources
        .into_iter()
        .find(|r| r.name == "Energy")
        .unwrap()
        .id;
    let mut d = f.board();
    d.players[0].resources.insert(energy, 5);
    let id = f.save(None, "Shopping", &d);
    let s = tutorial::recording(&f.project, &id, false).unwrap();
    let mut b = Bench::start(&f.project, &f.registry, s).unwrap();
    let for_sale = b.view(ME, None).unwrap().view.actions.unwrap().buy;
    assert_eq!(for_sale.len(), 1);
    go(
        &mut b,
        0,
        Command::Buy {
            instance: for_sale[0],
        },
    );
    go(&mut b, 0, Command::EndTurn);
    tutorial::keep_recording(&f.project, &b).unwrap();
    let texts: Vec<_> = f.tutorial(&id).steps.into_iter().map(|s| s.text).collect();
    assert_eq!(texts, ["Buy Searing Bolt.", "End your turn."]);
    let c = f.check(&id);
    assert!(c.problem.is_none(), "{c:?}");

    // Only buying is allowed, then only ending the turn.
    let mut b = f.play(&id);
    let a = b.view(ME, None).unwrap().view.actions.unwrap();
    assert!(a.play.is_empty() && a.buy.len() == 1 && !a.end_turn);
    let instance = a.buy[0];
    assert_eq!(shown(&b).point, Some(Spot::Card { instance }));
    go(&mut b, 0, Command::Buy { instance });
    let a = b.view(ME, None).unwrap().view.actions.unwrap();
    assert!(a.buy.is_empty() && a.end_turn);
}

#[test]
fn a_secret_phase_can_be_recorded_and_never_traps_the_player() {
    let f = fixture();
    let mut rules = setup::snapshot(f.project.db()).unwrap().rules;
    let main = rules.phases.iter_mut().find(|p| p.id == "main").unwrap();
    main.secret = Some(serde_json::from_value(serde_json::json!({"cards": 1})).unwrap());
    setup::save_rules(&f.project, &rules).unwrap();
    let id = f.save(None, "Face down", &f.board());

    // Placing a card and taking it back again is no step of its own.
    let s = tutorial::recording(&f.project, &id, false).unwrap();
    let mut b = Bench::start(&f.project, &f.registry, s).unwrap();
    let land = in_hand(&b, &f, 0, "Ember Crag");
    let theirs = in_hand(&b, &f, 1, "Mossy Hollow");
    go(&mut b, 0, put(land));
    go(&mut b, 0, Command::TakeBack { instance: land });
    go(&mut b, 0, put(land));
    go(&mut b, 0, Command::Pass);
    go(&mut b, 1, put(theirs));
    go(&mut b, 1, Command::Pass);
    assert_eq!(tutorial::keep_recording(&f.project, &b).unwrap(), 2);
    let t = f.tutorial(&id);
    assert_eq!(t.steps[1].wait, Some(TutorialMove::Pass));
    assert_eq!(t.script.len(), 2);
    let c = f.check(&id);
    assert!(c.problem.is_none(), "{c:?}");

    // A step for later: placing cards until then is up to the player.
    let mut d = f.read(&id);
    d.tutorial = Some(TutorialData {
        steps: vec![step("End your turn.", Some(TutorialMove::EndTurn))],
        ..Default::default()
    });
    f.save(Some(&id), "Face down", &d);
    let b = f.play(&id);
    assert_eq!(shown(&b).state, TutorialState::Aside);
    let c = f.check(&id);
    assert!(c.problem.is_none() && c.asides == vec![0], "{c:?}");
}

#[test]
fn letting_a_teammate_act_can_be_recorded() {
    let f = fixture();
    let mut rules = setup::snapshot(f.project.db()).unwrap().rules;
    rules.players = 4;
    rules.teams =
        serde_json::from_value(serde_json::json!({"seats": [0, 1, 0, 1], "turns": "together"}))
            .unwrap();
    setup::save_rules(&f.project, &rules).unwrap();
    let mut d = f.board();
    d.players = vec![ScenarioPlayer::default(); 4];
    let id = f.save(None, "Side by side", &d);

    let s = tutorial::recording(&f.project, &id, false).unwrap();
    let mut b = Bench::start(&f.project, &f.registry, s).unwrap();
    let land = in_hand(&b, &f, 0, "Ember Crag");
    go(&mut b, 0, put(land));
    go(&mut b, 0, Command::HandOver { player: 2 });
    go(&mut b, 2, Command::EndTurn);
    go(&mut b, 0, Command::EndTurn);
    assert_eq!(tutorial::keep_recording(&f.project, &b).unwrap(), 3);
    assert_eq!(
        f.tutorial(&id).steps[1].wait,
        Some(TutorialMove::HandOver { player: 2 })
    );
    let c = f.check(&id);
    assert!(c.problem.is_none(), "{c:?}");
}
