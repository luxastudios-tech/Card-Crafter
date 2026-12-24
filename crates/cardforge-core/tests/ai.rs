//! The computer opponent: it plays whole matches of the demo game on every
//! level using only legal commands, reads the game's goals from its rules,
//! never sees hidden cards, and stronger levels beat weaker ones.

use cardforge_core::engine::ai::{AiLevel, AiPlayer, AiProfile};
use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::opponents::{AiOpponentData, OpponentSnapshot, ReplyThinking};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use std::sync::Arc;

struct Fixture {
    _dir: tempfile::TempDir,
    project: Project,
}

impl Fixture {
    fn demo() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "AI Test", "").unwrap();
        demo::add(&project).unwrap();
        Fixture { _dir: dir, project }
    }

    fn def(&self) -> Arc<GameDef> {
        let state = State::load(&self.project.db().conn()).unwrap();
        Arc::new(GameDef::from_state(&state).unwrap())
    }
}

fn demo_setup(seed: u64, a: usize, b: usize) -> MatchSetup {
    let decks = demo::decks();
    MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed,
        decks: vec![decks[a].card_ids(), decks[b].card_ids()],
        first_player: Some((seed % 2) as usize),
        developer_mode: false,
        seats: vec![],
        always_ask: false,
        leaders: vec![decks[a].leader_id.clone(), decks[b].leader_id.clone()],
        background: Default::default(),
    }
}

/// Who plays a seat in these tests: a built-in level, or Normal thinking
/// about the reply in full (what used to be Hard).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Who {
    Easy,
    Normal,
    Full,
}

fn computer(def: &GameDef, p: usize, who: Who, decks: &[Vec<String>]) -> AiPlayer {
    let ai = match who {
        Who::Easy => AiPlayer::new(def, p, AiLevel::Easy, decks),
        Who::Normal => AiPlayer::new(def, p, AiLevel::Normal, decks),
        Who::Full => {
            let mut data = AiOpponentData::default();
            data.thinking.reply = Some(ReplyThinking::Full);
            let o = OpponentSnapshot {
                id: "professor".into(),
                name: "The Professor".into(),
                data,
            };
            AiPlayer::with_opponent(def, p, &o, decks)
        }
    };
    AiPlayer {
        time_limit: false,
        ..ai
    }
}

/// Play a match between two AI players; returns the game and the commands
/// each side sent.
fn play(def: Arc<GameDef>, setup: MatchSetup, levels: [Who; 2], max_commands: usize) -> Game {
    let ais: Vec<AiPlayer> = (0..2)
        .map(|p| computer(&def, p, levels[p], &setup.decks))
        .collect();
    play_with(def, setup, ais, max_commands)
}

/// Play a match between the given computer players.
fn play_with(
    def: Arc<GameDef>,
    setup: MatchSetup,
    ais: Vec<AiPlayer>,
    max_commands: usize,
) -> Game {
    let mut g = Game::new(def.clone(), setup.clone()).unwrap();
    let mut per_turn = 0;
    let mut last_turn = 0;
    for _ in 0..max_commands {
        if g.state().status != Status::Playing {
            break;
        }
        let s = g.state();
        if s.turn != last_turn {
            last_turn = s.turn;
            per_turn = 0;
        }
        let ai = ais.iter().find(|a| a.to_act(s)).expect("someone must act");
        let mv = ai.choose(&g).expect("the AI has a move");
        per_turn += 1;
        assert!(
            per_turn < 150,
            "the AI keeps acting in one turn: {:?}",
            mv.command
        );
        g.apply(ai.player, mv.command.clone())
            .unwrap_or_else(|e| panic!("AI move {:?} refused: {e}", mv.command));
    }
    g
}

#[test]
fn reads_goals_and_stats_from_the_rules() {
    let f = Fixture::demo();
    let def = f.def();
    let p = AiProfile::study(&def, &demo_setup(1, 0, 1).decks);
    let text = p.summary.join("\n");
    assert!(text.contains("Health"), "{text}");
    assert!(text.contains("health"), "{text}");
    assert!(text.contains("attack"), "{text}");
    // A card splashed into a deck with no source of its element is noted
    // as one it can never pay for (and the plain demo decks have none).
    assert!(!text.contains("no mana source"), "{text}");
    let decks = demo_setup(1, 0, 1).decks;
    let foreign = decks[1]
        .iter()
        .find(|id| {
            let card = &def.cards[*id];
            let need = def.element_cost(card, 0);
            !need.is_empty()
                && need.iter().all(|(e, _)| e != "any")
                && !decks[0].iter().any(|o| {
                    def.elements_of(&def.cards[o])
                        .iter()
                        .any(|x| need.iter().any(|(e, _)| e == x))
                })
        })
        .expect("a card of an element deck 1 has and deck 0 lacks")
        .clone();
    let mut splashed = decks.clone();
    splashed[0].push(foreign.clone());
    let p = AiProfile::study(&def, &splashed);
    let line = p
        .summary
        .iter()
        .find(|l| l.contains("no mana source"))
        .expect("no-source line");
    assert!(
        line.starts_with("Player 1") && line.contains(&def.cards[&foreign].name),
        "{line}"
    );
    // Rockslide (1 damage to each enemy Unit) is spotted as a sweeper.
    let all: Vec<Vec<String>> = demo::decks().iter().map(|d| d.card_ids()).collect();
    let p = AiProfile::study(&def, &all);
    assert!(
        !p.summary.iter().any(|l| l.contains("no mana source")),
        "{:?}",
        p.summary
    );
    let line = p
        .summary
        .iter()
        .find(|l| l.contains("over-committing"))
        .expect("sweeper line");
    assert!(line.contains("Rockslide"), "{line}");
}

#[test]
fn easy_players_finish_a_match_with_legal_moves() {
    let f = Fixture::demo();
    let g = play(f.def(), demo_setup(3, 0, 1), [Who::Easy, Who::Easy], 3000);
    assert!(
        matches!(g.state().status, Status::Finished { .. }),
        "match did not end by turn {}",
        g.state().turn
    );
    // The match replays from its record: every move was an ordinary command.
    let again = Game::replay(f.def(), g.record()).unwrap();
    assert_eq!(again.state_hash(), g.state_hash());
}

#[test]
fn the_same_match_gives_the_same_moves() {
    let f = Fixture::demo();
    let a = play(f.def(), demo_setup(5, 0, 1), [Who::Normal, Who::Easy], 30);
    let b = play(f.def(), demo_setup(5, 0, 1), [Who::Normal, Who::Easy], 30);
    assert_eq!(a.record().commands, b.record().commands);
}

#[test]
fn the_ai_does_not_use_cards_it_cannot_see() {
    // Two matches that differ only in the order of the opponent's hidden
    // deck: the AI's first decision is the same, because it never looks.
    let f = Fixture::demo();
    let def = f.def();
    let setup = demo_setup(9, 0, 1);
    let g = Game::new(def.clone(), setup.clone()).unwrap();
    let ai = AiPlayer {
        time_limit: false,
        ..AiPlayer::new(&def, 0, AiLevel::Normal, &setup.decks)
    };
    let first = ai.choose(&g);
    // Same state, but player 2's deck and hand swapped around.
    let mut s = g.state().clone();
    let hidden: Vec<InstanceId> = s
        .zones
        .iter()
        .filter(|z| z.owner == Some(1) && (z.zone_id == "deck" || z.zone_id == "hand"))
        .flat_map(|z| z.cards.clone())
        .collect();
    let mut cards: Vec<String> = hidden
        .iter()
        .map(|i| s.instances[i].card_id.clone())
        .collect();
    cards.reverse();
    for (i, c) in hidden.iter().zip(cards) {
        s.instances.get_mut(i).unwrap().card_id = c;
    }
    assert_ne!(&s, g.state());
    assert_eq!(first, ai.choose_in(&def, &s));
}

#[test]
fn medium_beats_easy_more_often_than_not() {
    let f = Fixture::demo();
    let def = f.def();
    // A full comparison over many matches runs with `profile_levels`
    // (release build); two matches keep the test suite quick.
    let mut wins = 0;
    let games = 2;
    for seed in 0..games {
        let (a, b) = (seed as usize % 2, 1 - seed as usize % 2);
        let mut levels = [Who::Easy, Who::Easy];
        levels[0] = Who::Normal;
        let g = play(def.clone(), demo_setup(100 + seed, a, b), levels, 4000);
        if let Status::Finished { winners, .. } = &g.state().status {
            if winners == &vec![0] {
                wins += 1;
            }
        }
    }
    assert_eq!(wins, games, "Medium won {wins} of {games}");
}

#[test]
fn the_ai_answers_choices_mulligans_and_response_windows() {
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.setup.mulligan = Some(Default::default());
    // Responding on: both players get windows to answer each other.
    rules.turn.responses.enabled = true;
    rules.turn.responses.auto_pass = false;
    setup::save_rules(&f.project, &rules).unwrap();
    let g = play(f.def(), demo_setup(11, 0, 1), [Who::Normal, Who::Easy], 60);
    let passes = g
        .record()
        .commands
        .iter()
        .filter(|c| c.command == Command::Pass)
        .count();
    assert!(passes > 0, "response windows were answered");
    assert!(g.state().mulligan.is_none(), "mulligans were settled");
    assert!(g.state().turn >= 2);
}

#[test]
fn the_table_lets_a_computer_seat_play_and_resumes_it() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::demo();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let decks = demo::decks();
    let setup: BenchSetup = serde_json::from_value(serde_json::json!({
        "decks": [decks[0].card_ids(), decks[1].card_ids()],
        "leaders": [decks[0].leader_id, decks[1].leader_id],
        "seed": 21,
        "firstPlayer": 1,
        "developer": false,
        "seats": [{"name": "Ana"}, {"name": "Computer", "ai": "easy"}]
    }))
    .unwrap();
    let mut b = Bench::start(&f.project, &reg, setup).unwrap();
    let me = Viewer::Player(0);
    let v = b.view(me, None).unwrap();
    assert_eq!(v.ai.len(), 1);
    assert_eq!(v.ai[0].player, 1);
    assert!(v.ai[0].study.iter().any(|l| l.contains("Health")));
    // Player 2 goes first: the computer plays until Player 1 must act.
    assert!(v.ai_to_act);
    let mut steps = 0;
    let mut v = v;
    while v.ai_to_act && steps < 200 {
        v = b.ai_step(me).unwrap();
        steps += 1;
    }
    assert!(!v.ai_to_act, "the computer handed over");
    assert_eq!(v.to_act, 0);
    assert!(v.ai_note.is_some());
    // What else it weighed can name cards in its hand: not for players.
    assert!(v.ai_weighed.is_empty());
    // Player 1's view never shows the computer's hand.
    let hand = v
        .view
        .zones
        .iter()
        .find(|z| z.zone == "hand" && z.owner == Some(1))
        .unwrap();
    assert!(hand.cards.is_none());
    // Nothing happens when it is not the computer's move.
    let before = b.game().state_hash();
    b.ai_step(me).unwrap();
    assert_eq!(b.game().state_hash(), before);
    // When Player 1 ends the turn, the computer takes a moment to plan its
    // turn before its first move, longer than after a quick mana tap.
    let ended = b.apply(0, Command::EndTurn, me).unwrap();
    assert!(
        ended.ai_to_act && ended.error.is_none(),
        "{:?}",
        ended.error
    );
    assert_eq!(ended.ai_pause_ms, Some(1_300));
    // Saved and resumed, the computer still plays Player 2.
    b.save_record(&f.project).unwrap();
    let resumed = Bench::resume(&f.project, &reg).unwrap();
    let v = resumed.view(me, None).unwrap();
    assert_eq!(v.ai.len(), 1);
    assert_eq!(resumed.game().state_hash(), b.game().state_hash());
}

/// In a developer test match the bench shows the other moves the computer
/// weighed, with how much worse each looked.
#[test]
fn the_developer_sees_what_else_the_computer_weighed() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::demo();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let decks = demo::decks();
    let setup: BenchSetup = serde_json::from_value(serde_json::json!({
        "decks": [decks[0].card_ids(), decks[1].card_ids()],
        "leaders": [decks[0].leader_id, decks[1].leader_id],
        "seed": 21,
        "firstPlayer": 0,
        "developer": true,
        "seats": [{"name": "Computer", "ai": "medium"}, {"name": "Ana"}]
    }))
    .unwrap();
    let mut b = Bench::start(&f.project, &reg, setup).unwrap();
    let mut lists = vec![];
    for _ in 0..30 {
        let v = b.ai_step(Viewer::Developer).unwrap();
        if !v.ai_to_act {
            break;
        }
        lists.push(v.ai_weighed);
    }
    assert!(lists.iter().any(|l| !l.is_empty()), "{lists:?}");
    for l in &lists {
        assert!(l.len() <= 3);
        // Each says how it compared, never better than the move it made
        // by more than the human touch allows.
        assert!(
            l.iter().all(|w| w.ends_with(')') && w.contains('(')),
            "{l:?}"
        );
    }
}

/// With "always ask" on (every response window opens, even with nothing
/// to answer), the computer still answers each one and the match ends.
#[test]
fn it_plays_when_every_window_asks() {
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.turn.responses.enabled = true;
    setup::save_rules(&f.project, &rules).unwrap();
    let mut s = demo_setup(5, 0, 1);
    s.always_ask = true;
    let g = play(f.def(), s, [Who::Easy, Who::Normal], 4000);
    assert!(
        matches!(g.state().status, Status::Finished { .. }),
        "turn {}",
        g.state().turn
    );
}

#[test]
fn it_plays_for_a_different_win_condition() {
    // Change the demo's goal from "bring Health to 0" to "control five
    // lands": the same AI, with no other change, races for lands instead.
    use cardforge_core::setup::model::{Comparison, Condition, Owner, WinCondition, WinResult};
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.win_conditions = vec![WinCondition::Condition {
        condition: Condition::CardCount {
            zone: "lands".into(),
            owner: Owner::Mine,
            card_type_id: None,
            element_id: None,
            keyword_id: None,
            comparison: Comparison::AtLeast,
            count: 5,
        },
        result: WinResult::Win,
        description: "controls five lands".into(),
    }];
    setup::save_rules(&f.project, &rules).unwrap();
    let def = f.def();
    let p = AiProfile::study(&def, &demo_setup(1, 0, 1).decks);
    assert!(
        p.summary.iter().any(|l| l.contains("win condition")),
        "{:?}",
        p.summary
    );
    let g = play(def, demo_setup(13, 0, 1), [Who::Normal, Who::Easy], 600);
    match &g.state().status {
        Status::Finished { winners, .. } => {
            assert_eq!(winners.len(), 1);
            let won_by_lands = g.state().log.iter().any(|l| {
                matches!(&l.event, Event::PlayerWon { reason, .. } if reason.contains("five lands"))
            });
            assert!(won_by_lands, "the match was won another way");
        }
        s => panic!("no winner by turn {}: {s:?}", g.state().turn),
    }
    // One land a turn: five lands take five of a player's turns at best.
    assert!(g.state().turn <= 12, "took until turn {}", g.state().turn);
}

/// A tiny game that is nothing like the demo: no combat, no lands, no
/// life. Whoever first has 6 Points wins; you may play one card a turn.
/// "Gem" gives you 2 Points, "Thief" takes 1 from your opponent, "Dud" does
/// nothing.
fn points_race(players: u32) -> (tempfile::TempDir, Arc<GameDef>, [String; 4]) {
    let (dir, def, ids, _) = points_race_with(players, &[]);
    (dir, def, ids)
}

/// Extra cards for `points_race_with`: a name and its abilities, built from
/// the Points resource id.
type ExtraCard<'a> = (&'a str, &'a dyn Fn(&str) -> serde_json::Value);

fn points_race_with(
    players: u32,
    extra: &[ExtraCard],
) -> (tempfile::TempDir, Arc<GameDef>, [String; 4], Vec<String>) {
    use cardforge_core::setup::model::SetupKind;
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Points race", "").unwrap();
    let points = setup::save_item(
        &p,
        SetupKind::Resource,
        setup::ItemInput {
            id: None,
            name: "Points".into(),
            data: json!({"startingValue": 0, "minValue": 0}),
        },
    )
    .unwrap();
    let rules = serde_json::from_value(json!({
        "players": players,
        "zones": [
            {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
            {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
            {"id": "table", "name": "Table", "role": "play"},
            {"id": "discard", "name": "Discard", "role": "discard"}
        ],
        "setup": {"startingHand": 3},
        "turn": {"drawPerTurn": 1},
        "winConditions": [{"type": "resourceAtOrAbove", "resourceId": points.id, "value": 6}]
    }))
    .unwrap();
    setup::save_rules(&p, &rules).unwrap();
    let t = setup::save_item(
        &p,
        SetupKind::CardType,
        setup::ItemInput {
            id: None,
            name: "Thing".into(),
            data: json!({
                "fields": [{"id": "abilities", "label": "Abilities", "kind": "abilities"}],
                "restrictions": {"maxPlaysPerTurn": 1},
                "afterPlay": "discard"
            }),
        },
    )
    .unwrap();
    let ability = |id: &str, target: &str, mode: &str, amount: i64| {
        json!([{
            "abilityVersion": 1, "id": id, "name": "Score",
            "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": target,
                        "params": {"resource": points.id, "amount": amount, "mode": mode}}]
        }])
    };
    let card = |name: &str, abilities: Option<serde_json::Value>| {
        let mut values = serde_json::Map::new();
        if let Some(a) = abilities {
            values.insert("abilities".into(), a);
        }
        cardforge_core::setup::cards::save(
            &p,
            cardforge_core::setup::cards::CardInput::values_only(
                None,
                t.id.clone(),
                name.into(),
                values,
            ),
        )
        .unwrap()
        .id
    };
    let gem = card(
        "Gem",
        Some(ability(
            "a0000000-0000-4000-8000-000000000001",
            "controller",
            "add",
            2,
        )),
    );
    let thief = card(
        "Thief",
        Some(ability(
            "a0000000-0000-4000-8000-000000000002",
            "opponent",
            "subtract",
            1,
        )),
    );
    let dud = card("Dud", None);
    // Takes 2 Points from one opponent the player picks.
    let pickpocket = card(
        "Pickpocket",
        Some(json!([{
            "abilityVersion": 1, "id": "a0000000-0000-4000-8000-000000000004", "name": "Pick a pocket",
            "trigger": {"event": "played"},
            "targets": [{"key": "victim", "kind": "player", "player": "opponent"}],
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": "victim",
                        "params": {"resource": points.id, "amount": 2, "mode": "subtract"}}]
        }])),
    );
    // Never dealt in a deck: only here to see that the AI reads drawbacks.
    card(
        "Leech",
        Some(json!([{
            "abilityVersion": 1, "id": "a0000000-0000-4000-8000-000000000003", "name": "Drain",
            "trigger": {"event": "turnStarts"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": "controller",
                        "params": {"resource": points.id, "amount": 3, "mode": "subtract"}}]
        }])),
    );
    let extra_ids: Vec<String> = extra
        .iter()
        .map(|(name, abilities)| card(name, Some(abilities(&points.id))))
        .collect();
    let state = State::load(&p.db().conn()).unwrap();
    let def = Arc::new(GameDef::from_state(&state).unwrap());
    drop(p);
    (dir, def, [gem, thief, dud, pickpocket], extra_ids)
}

/// A coin-flip card that is worse on average than a sure one: it takes the
/// sure one, rather than betting on one guessed flip.
#[test]
fn it_judges_a_gamble_on_its_average() {
    use serde_json::json;
    let score = |id: &str, steps: serde_json::Value| json!([{"abilityVersion": 1, "id": id, "name": "Play", "trigger": {"event": "played"}, "steps": steps}]);
    let points_step = |r: &str, amount: i64, mode: &str| {
        json!({"do": "effect", "effect": "cardforge.modify-resource", "target": "controller",
               "params": {"resource": r, "amount": amount, "mode": mode}})
    };
    // Heads +2, tails -3; the sure card gives +1.
    let gamble = |r: &str| {
        score(
            "a0000000-0000-4000-8000-000000000010",
            json!([{"do": "coinFlip", "heads": [points_step(r, 2, "add")], "tails": [points_step(r, 3, "subtract")]}]),
        )
    };
    let sure = |r: &str| {
        score(
            "a0000000-0000-4000-8000-000000000011",
            json!([points_step(r, 1, "add")]),
        )
    };
    let (_dir, def, _, ids) = points_race_with(2, &[("Gamble", &gamble), ("Sure thing", &sure)]);
    let (gamble, sure) = (ids[0].clone(), ids[1].clone());
    let p = AiProfile::study(&def, &[vec![gamble.clone()], vec![]]);
    assert!(
        p.summary.iter().any(|l| l.contains("luck")),
        "{:?}",
        p.summary
    );
    let points = def.resources[0].id.clone();
    let (mut sure_picks, mut deals) = (0, 0);
    for seed in 0..8 {
        let deck: Vec<String> = (0..8)
            .map(|i| {
                if i % 2 == 0 {
                    gamble.clone()
                } else {
                    sure.clone()
                }
            })
            .collect();
        let setup = MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed,
            decks: vec![deck.clone(), deck],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        };
        let mut g = Game::new(def.clone(), setup.clone()).unwrap();
        g.apply(
            0,
            Command::AdjustResource {
                player: 0,
                resource: points.clone(),
                amount: 3,
            },
        )
        .unwrap();
        let hand: Vec<String> = g
            .state()
            .zones
            .iter()
            .find(|z| z.zone_id == "hand" && z.owner == Some(0))
            .unwrap()
            .cards
            .iter()
            .map(|i| g.state().instances[i].card_id.clone())
            .collect();
        if !(hand.contains(&gamble) && hand.contains(&sure)) {
            continue;
        }
        deals += 1;
        let ai = AiPlayer {
            time_limit: false,
            ..AiPlayer::new(&def, 0, AiLevel::Normal, &setup.decks)
        };
        let mv = ai.choose(&g).unwrap();
        if let Command::PlayCard { instance, .. } = mv.command {
            if g.state().instances[&instance].card_id == sure {
                sure_picks += 1;
            }
        }
    }
    assert!(deals >= 4, "only {deals} deals had both cards in hand");
    assert_eq!(
        sure_picks, deals,
        "took the sure thing in {sure_picks} of {deals} deals"
    );
}

#[test]
fn it_learns_a_game_unlike_the_demo() {
    let (_dir, def, [gem, thief, dud, _]) = points_race(2);
    let p = AiProfile::study(&def, &[vec![gem.clone()], vec![]]);
    assert!(
        p.summary.iter().any(|l| l.contains("Reach 6 Points")),
        "{:?}",
        p.summary
    );
    // Losing your own points every turn is a drawback; taking the
    // opponent's is not.
    let drawbacks = p
        .summary
        .iter()
        .find(|l| l.contains("drawbacks"))
        .expect("drawbacks line");
    assert!(
        drawbacks.contains("Leech") && !drawbacks.contains("Thief"),
        "{drawbacks}"
    );
    let mut deck = vec![];
    for _ in 0..6 {
        deck.extend([gem.clone(), thief.clone(), dud.clone()]);
    }
    let setup = MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 4,
        decks: vec![deck.clone(), deck],
        first_player: Some(0),
        developer_mode: false,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        background: Default::default(),
    };
    // With one play a turn and a Gem in hand, it plays the Gem.
    let g = Game::new(def.clone(), setup.clone()).unwrap();
    let hand: Vec<String> = g
        .state()
        .zones
        .iter()
        .find(|z| z.zone_id == "hand" && z.owner == Some(0))
        .unwrap()
        .cards
        .iter()
        .map(|i| g.state().instances[i].card_id.clone())
        .collect();
    let ai = AiPlayer {
        time_limit: false,
        ..AiPlayer::new(&def, 0, AiLevel::Normal, &setup.decks)
    };
    assert!(
        hand.contains(&gem) && hand.iter().any(|c| c != &gem),
        "seed deals a Gem and another card: {hand:?}"
    );
    match ai.choose(&g).unwrap().command {
        Command::PlayCard { instance, .. } => {
            assert_eq!(g.state().instances[&instance].card_id, gem)
        }
        c => panic!("expected the Gem to be played, got {c:?}"),
    }
    // A whole match ends with someone reaching 6 Points.
    let g = play(def.clone(), setup, [Who::Normal, Who::Easy], 400);
    match &g.state().status {
        Status::Finished { winners, .. } => {
            assert_eq!(winners.len(), 1);
            assert!(g.state().players[winners[0]]
                .resources
                .values()
                .any(|&v| v >= 6));
        }
        s => panic!("no winner by turn {}: {s:?}", g.state().turn),
    }
}

/// Three players at one table: every computer seat moves legally, and the
/// race ends with one winner.
#[test]
fn three_computer_players_finish_a_points_race() {
    let (_dir, def, [gem, thief, dud, _]) = points_race(3);
    // A Thief takes a point from every opponent here, so a deck full of
    // them never lets anyone reach 6: two will do.
    let mut deck = vec![thief.clone(), thief.clone()];
    for _ in 0..6 {
        deck.extend([gem.clone(), dud.clone()]);
    }
    let setup = MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 9,
        decks: vec![deck.clone(), deck.clone(), deck],
        first_player: Some(0),
        developer_mode: false,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        background: Default::default(),
    };
    let levels = [Who::Normal, Who::Easy, Who::Full];
    let mut g = Game::new(def.clone(), setup.clone()).unwrap();
    let ais: Vec<AiPlayer> = (0..3)
        .map(|p| computer(&def, p, levels[p], &setup.decks))
        .collect();
    for _ in 0..600 {
        if g.state().status != Status::Playing {
            break;
        }
        let ai = ais
            .iter()
            .find(|a| a.to_act(g.state()))
            .expect("someone to act");
        let mv = ai.choose(&g).expect("a move");
        let before = g.state().log.len();
        g.apply(ai.player, mv.command.clone())
            .unwrap_or_else(|e| panic!("player {} {:?}: {e}", ai.player + 1, mv.command));
        if std::env::var_os("AI_TRACE").is_some() {
            println!(
                "T{} P{} {:?} ({})",
                g.state().turn,
                ai.player + 1,
                mv.command,
                mv.reason
            );
            for l in &g.state().log[before..] {
                let t = view::describe(&def, &l.event);
                if !t.is_empty() {
                    println!("      {t}");
                }
            }
        }
    }
    match &g.state().status {
        Status::Finished { winners, .. } => assert_eq!(winners.len(), 1, "{winners:?}"),
        s => panic!("no winner by turn {}: {s:?}", g.state().turn),
    }
}

/// With several opponents it holds back the one closest to winning: a
/// card that takes Points from one opponent goes to the leader.
#[test]
fn it_targets_the_leading_opponent() {
    let (_dir, def, [gem, _, dud, pickpocket]) = points_race(3);
    let deck = |first: &str| {
        let mut d = vec![first.to_string()];
        d.extend(std::iter::repeat_n(dud.clone(), 10));
        d
    };
    let setup = MatchSetup {
        board: None,
        format: None,
        secondary: vec![],
        seed: 3,
        decks: vec![vec![pickpocket.clone(); 8], deck(&gem), deck(&gem)],
        first_player: Some(0),
        developer_mode: true,
        seats: vec![],
        always_ask: false,
        leaders: vec![],
        background: Default::default(),
    };
    for (leader, other) in [(1usize, 2usize), (2, 1)] {
        let mut g = Game::new(def.clone(), setup.clone()).unwrap();
        let points = def.resources[0].id.clone();
        g.apply(
            0,
            Command::AdjustResource {
                player: leader,
                resource: points.clone(),
                amount: 5,
            },
        )
        .unwrap();
        g.apply(
            0,
            Command::AdjustResource {
                player: other,
                resource: points.clone(),
                amount: 2,
            },
        )
        .unwrap();
        let ai = AiPlayer {
            time_limit: false,
            ..AiPlayer::new(&def, 0, AiLevel::Normal, &setup.decks)
        };
        for _ in 0..6 {
            if !ai.to_act(g.state()) {
                break;
            }
            let mv = ai.choose(&g).unwrap();
            if mv.command == Command::EndTurn {
                break;
            }
            g.apply(0, mv.command).unwrap();
        }
        let p = |q: usize| g.state().players[q].resources[&points];
        assert_eq!(
            (p(leader), p(other)),
            (3, 2),
            "took from the leader, Player {}",
            leader + 1
        );
    }
}

#[test]
#[ignore]
fn profile_levels() {
    let f = Fixture::demo();
    let def = f.def();
    let which = std::env::var("AI_MATCHUP").unwrap_or("HM".into());
    let lv = |c: char| match c {
        'E' => Who::Easy,
        'M' => Who::Normal,
        _ => Who::Full,
    };
    let levels = [
        lv(which.chars().next().unwrap()),
        lv(which.chars().nth(1).unwrap()),
    ];
    let seeds: u64 = std::env::var("AI_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);
    let results: Vec<String> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..seeds).map(|seed| {
            let def = def.clone();
            sc.spawn(move || {
                // Each deal is played twice with the levels swapped (same
                // shuffle, decks and seats), so a deal that decides the game
                // by itself shows up as one win each, and only real skill
                // differences add up.
                let swap = seed % 2 == 1;
                let lv2 = if swap { [levels[1], levels[0]] } else { levels };
                let deal = seed / 2;
                let setup = demo_setup(1000 + deal, (deal % 2) as usize, 1 - (deal % 2) as usize);
                let mut g = Game::new(def.clone(), setup.clone()).unwrap();
                // No time limit: many matches share the processor, and only
                // the thinking budget should differ between levels.
                let ais: Vec<AiPlayer> = (0..2)
                    .map(|p| computer(&def, p, lv2[p], &setup.decks))
                    .collect();
                let mut times = [std::time::Duration::ZERO; 2];
                let mut maxt = [std::time::Duration::ZERO; 2];
                let mut counts = [0u32; 2];
                for _ in 0..3000 {
                    if g.state().status != Status::Playing { break; }
                    let ai = ais.iter().find(|a| a.to_act(g.state())).unwrap();
                    let t = std::time::Instant::now();
                    let mv = ai.choose(&g).unwrap();
                    let e = t.elapsed();
                    times[ai.player] += e; maxt[ai.player] = maxt[ai.player].max(e); counts[ai.player] += 1;
                    g.apply(ai.player, mv.command).unwrap();
                }
                let winner = match &g.state().status { Status::Finished { winners, .. } if winners.len() == 1 => Some(lv2[winners[0]]), _ => None };
                format!("seed {seed}: winner {:?} turn {} | {:?} avg {:?} max {:?} | {:?} avg {:?} max {:?}", winner, g.state().turn,
                    lv2[0], times[0] / counts[0].max(1), maxt[0], lv2[1], times[1] / counts[1].max(1), maxt[1])
            })
        }).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in results {
        println!("{r}");
    }
}

#[test]
#[ignore]
fn print_match() {
    let f = Fixture::demo();
    let def = f.def();
    let seed: u64 = std::env::var("AI_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(6);
    let lv = |c: char| match c {
        'E' => Who::Easy,
        'M' => Who::Normal,
        _ => Who::Full,
    };
    let m = std::env::var("AI_MATCHUP").unwrap_or("HM".into());
    let levels = [lv(m.chars().next().unwrap()), lv(m.chars().nth(1).unwrap())];
    let setup = demo_setup(
        1000 + seed,
        (seed / 2 % 2) as usize,
        1 - (seed / 2 % 2) as usize,
    );
    let mut g = Game::new(def.clone(), setup.clone()).unwrap();
    let ais: Vec<AiPlayer> = (0..2)
        .map(|p| AiPlayer {
            time_limit: true,
            ..computer(&def, p, levels[p], &setup.decks)
        })
        .collect();
    for _ in 0..3000 {
        if g.state().status != Status::Playing {
            break;
        }
        let ai = ais.iter().find(|a| a.to_act(g.state())).unwrap();
        let mv = ai.choose(&g).unwrap();
        let before = g.state().log.len();
        g.apply(ai.player, mv.command.clone()).unwrap();
        let s = g.state();
        let hp: Vec<i64> = s
            .players
            .iter()
            .map(|p| *p.resources.values().last().unwrap())
            .collect();
        println!(
            "T{} P{} {:?} [{}] hp {:?}",
            s.turn,
            ai.player + 1,
            levels[ai.player],
            mv.reason,
            hp
        );
        for l in &s.log[before..] {
            let t = view::describe(&def, &l.event);
            if !t.is_empty() {
                println!("      {t}");
            }
        }
    }
    println!("{:?}", g.state().status);
}

/// Many quick matches with every rule switch the demo can turn on: none may
/// get stuck, refuse a computer move or run past the turn guard.
#[test]
#[ignore]
fn stress_many_matches() {
    let n: u64 = std::env::var("AI_STRESS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(12);
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.setup.mulligan = Some(Default::default());
    rules.turn.responses.enabled = true;
    setup::save_rules(&f.project, &rules).unwrap();
    let def = f.def();
    let done: Vec<(u64, u32, bool)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..n)
            .map(|seed| {
                let def = def.clone();
                sc.spawn(move || {
                    let levels = [
                        [Who::Easy, Who::Easy],
                        [Who::Normal, Who::Easy],
                        [Who::Easy, Who::Normal],
                    ][seed as usize % 3];
                    let g = play(
                        def,
                        demo_setup(5000 + seed, (seed % 2) as usize, 1 - (seed % 2) as usize),
                        levels,
                        4000,
                    );
                    (
                        seed,
                        g.state().turn,
                        matches!(g.state().status, Status::Finished { .. }),
                    )
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (seed, turn, finished) in &done {
        println!("seed {seed}: turn {turn} finished {finished}");
    }
    assert!(done.iter().all(|d| d.2), "every match ends");
}

/// Full reply thinking (what used to be Hard) with responding on (it then
/// expects the opponent's answers too), against Normal.
#[test]
#[ignore]
fn hard_with_responses() {
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.turn.responses.enabled = std::env::var("AI_RESPONSES").as_deref() != Ok("0");
    setup::save_rules(&f.project, &rules).unwrap();
    let seeds: u64 = std::env::var("AI_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let mut hard = 0;
    for seed in 0..seeds {
        // Swap seats every other game so going first doesn't decide it.
        let (levels, hard_seat) = if seed % 2 == 0 {
            ([Who::Full, Who::Normal], 0)
        } else {
            ([Who::Normal, Who::Full], 1)
        };
        let g = play(f.def(), demo_setup(17 + seed, 0, 1), levels, 4000);
        println!(
            "seed {} {:?} turn {}",
            seed,
            g.state().status,
            g.state().turn
        );
        if let Status::Finished { winners, .. } = &g.state().status {
            if winners == &vec![hard_seat] {
                hard += 1;
            }
        }
        assert!(matches!(g.state().status, Status::Finished { .. }));
    }
    println!("hard won {hard} of {seeds}");
}

fn bench_with(
    seats: serde_json::Value,
    seed: u64,
) -> (Fixture, cardforge_core::engine::bench::Bench) {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::demo();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let decks = demo::decks();
    let setup: BenchSetup = serde_json::from_value(serde_json::json!({
        "decks": [decks[0].card_ids(), decks[1].card_ids()],
        "leaders": [decks[0].leader_id, decks[1].leader_id],
        "seed": seed,
        "firstPlayer": 0,
        "developer": true,
        "seats": seats
    }))
    .unwrap();
    let b = Bench::start(&f.project, &reg, setup).unwrap();
    (f, b)
}

/// After a developer match, the computer that lost says how it lost,
/// where it fell behind and its standing turn by turn; undo takes the
/// report back.
#[test]
fn the_losing_computer_explains_why() {
    let (_f, mut b) = bench_with(
        serde_json::json!([{"name": "Lefty", "ai": "easy"}, {"name": "Righty", "ai": "easy"}]),
        5,
    );
    let mut v = b.view(Viewer::Developer, None).unwrap();
    let mut steps = 0;
    while v.ai_to_act && steps < 3_000 {
        v = b.ai_step(Viewer::Developer).unwrap();
        steps += 1;
    }
    assert!(
        b.game().state().status != Status::Playing,
        "the match ended"
    );
    let r = v.ai_report.clone().expect("a report");
    assert!(r.name == "Lefty" || r.name == "Righty");
    assert!(r.how.starts_with("It lost on turn"), "{}", r.how);
    assert!(!r.verdict.is_empty());
    assert!(!r.on_purpose);
    assert!(r.standing.len() >= 3, "{:?}", r.standing);
    println!("{r:#?}");
    // Undo the last move: the match is on again and the report is gone.
    b.undo(1).unwrap();
    let v = b.view(Viewer::Developer, None).unwrap();
    assert!(v.ai_report.is_none());
}

/// A computer that concedes says so; one set to avoid winning says it
/// lost on purpose. Matches that are not developer matches get no report.
#[test]
fn a_computer_that_avoids_winning_lost_on_purpose() {
    let (_f, mut b) = bench_with(
        serde_json::json!([{"name": "Ana"}, {"name": "Bot", "ai": "easy"}]),
        3,
    );
    let v = b.apply(1, Command::Concede, Viewer::Developer).unwrap();
    let r = v.ai_report.expect("a report");
    assert_eq!(r.player, 1);
    assert_eq!(r.verdict, "It conceded.");
    assert!(r.how.contains("Conceded"), "{}", r.how);

    let shy = serde_json::json!({"id": "shy", "name": "Shy Bot", "data": {"win": "avoidWin"}});
    let (_f, mut b) = bench_with(
        serde_json::json!([{"name": "Ana"}, {"name": "Shy Bot", "ai": "easy", "opponent": shy}]),
        3,
    );
    let v = b.apply(1, Command::Concede, Viewer::Developer).unwrap();
    let r = v.ai_report.expect("a report");
    assert!(r.on_purpose);
    assert_eq!(
        r.verdict,
        "It lost on purpose: it was set to avoid winning."
    );
    assert!(
        r.points.iter().any(|p| p.contains("avoid winning")),
        "{:?}",
        r.points
    );
}

/// Prints the loser's report for a few matches (run by hand, release:
/// `cargo test --release --test ai print_loss_reports -- --ignored --nocapture`).
#[test]
#[ignore]
fn print_loss_reports() {
    use cardforge_core::engine::bench::{Bench, BenchSetup};
    use cardforge_core::extensions::Registry;
    let f = Fixture::demo();
    let reg = Registry {
        effects: vec![],
        conflicts: vec![],
    };
    let decks = demo::decks();
    for (seed, a, b) in [
        (1u64, 0usize, 1usize),
        (2, 0, 2),
        (3, 1, 2),
        (4, 2, 0),
        (5, 1, 0),
        (6, 0, 1),
    ] {
        let setup: BenchSetup = serde_json::from_value(serde_json::json!({
            "decks": [decks[a].card_ids(), decks[b].card_ids()],
            "leaders": [decks[a].leader_id, decks[b].leader_id],
            "seed": seed,
            "developer": true,
            "seats": [{"name": decks[a].name, "ai": "easy"}, {"name": decks[b].name, "ai": "normal"}]
        }))
        .unwrap();
        let mut bench = Bench::start(&f.project, &reg, setup).unwrap();
        let mut v = bench.view(Viewer::Developer, None).unwrap();
        let mut n = 0;
        while v.ai_to_act && n < 3_000 {
            if bench.game().state().status != Status::Playing {
                break;
            }
            let t = std::time::Instant::now();
            v = bench.ai_step(Viewer::Developer).unwrap();
            if v.ai_report.is_some() {
                println!("(report and last move took {:?})", t.elapsed());
            }
            n += 1;
        }
        println!("seed {seed}: {:#?}", v.ai_report);
    }
}

#[test]
fn the_ai_puts_its_least_useful_card_on_the_bottom_after_a_bottom_mulligan() {
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.setup.mulligan = Some(setup::model::MulliganRules {
        max: 1,
        style: setup::model::MulliganStyle::Bottom,
        ..Default::default()
    });
    setup::save_rules(&f.project, &rules).unwrap();
    let def = f.def();
    let mut s = demo_setup(4, 0, 1);
    s.first_player = Some(0);
    let mut g = Game::new(def.clone(), s.clone()).unwrap();
    // Player 1 takes their one mulligan, so they keep and owe one card.
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    let c = g
        .state()
        .choice
        .clone()
        .expect("asked for a card to put back");
    assert_eq!(c.player, 0);
    let ai = AiPlayer {
        time_limit: false,
        ..AiPlayer::new(&def, 0, AiLevel::Normal, &s.decks)
    };
    let mv = ai.choose(&g).unwrap();
    let Command::Choose { options } = mv.command else {
        panic!("expected a choice, got {:?}", mv.command);
    };
    assert_eq!(options.len(), 1);
    assert!(options[0] < c.labels.len());
    assert!(mv.reason.contains("bottom"), "{}", mv.reason);
    g.apply(0, Command::Choose { options }).unwrap();
    assert!(g
        .state()
        .mulligan
        .as_ref()
        .is_none_or(|m| m.player != 0 || m.bottom_left == 0));
}

#[test]
fn the_ai_discards_instead_of_giving_up_when_its_hand_is_too_big() {
    let f = Fixture::demo();
    let mut rules = setup::get_rules(f.project.db()).unwrap();
    rules.turn.max_hand_size = Some(1);
    setup::save_rules(&f.project, &rules).unwrap();
    let def = f.def();
    let mut s = demo_setup(4, 0, 1);
    s.first_player = Some(0);
    let mut g = Game::new(def.clone(), s.clone()).unwrap();
    let ai = computer(&def, 0, Who::Normal, &s.decks);
    let mut discards = 0;
    for _ in 0..60 {
        if g.state().active_player != 0 || g.state().status != Status::Playing {
            break;
        }
        assert!(ai.to_act(g.state()));
        let mv = ai.choose(&g).expect("the AI has a move");
        assert!(!matches!(mv.command, Command::Concede));
        discards += matches!(mv.command, Command::Discard { .. }) as usize;
        g.apply(0, mv.command.clone())
            .unwrap_or_else(|e| panic!("{:?} was refused: {e}", mv.command));
    }
    assert!(discards > 0, "it had to discard");
    assert_eq!(g.state().status, Status::Playing);
    assert_ne!(g.state().active_player, 0, "its turn ended");
}
