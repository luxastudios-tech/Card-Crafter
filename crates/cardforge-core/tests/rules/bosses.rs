//! Boss battles: what a boss starts with, its phases and its abilities.

use crate::world::*;
use cardforge_core::engine::board::capture;
use cardforge_core::engine::*;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::opponent_copy;
use cardforge_core::setup::opponents::{self, AiOpponentData, OpponentSnapshot};
use cardforge_core::setup::refs;
use cardforge_core::setup::scenario::ScenarioSnapshot;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};

const BOSS: usize = 1;

struct Fight {
    w: World,
    imp: String,
    filler: String,
}

impl Fight {
    fn new() -> Fight {
        let w = World::new();
        // Players cannot have more than 25 Life; the boss may.
        setup::save_item(
            &w.p,
            SetupKind::Resource,
            ItemInput {
                id: Some(w.life.clone()),
                name: "Life".into(),
                data: json!({"color": "#ff3333", "startingValue": 20, "maxValue": 25}),
            },
        )
        .unwrap();
        let mut rules = setup::get_rules(w.p.db()).unwrap();
        rules.win_conditions = serde_json::from_value(
            json!([{"type": "resourceAtOrBelow", "resourceId": w.life, "value": 0}]),
        )
        .unwrap();
        setup::save_rules(&w.p, &rules).unwrap();
        let imp = w.card(&w.unit, "Imp", json!({"power": 2, "health": 2}));
        let filler = w.card(&w.unit, "Filler", json!({"power": 1, "health": 1}));
        Fight { w, imp, filler }
    }

    /// 40 Life; at half it calls an imp and draws; at 10 it burns
    /// everyone else whenever its turn starts.
    fn boss(&self) -> Value {
        json!({
            "resource": self.w.life, "amount": 40,
            "perPlayer": {"amount": 15, "startCards": 1, "cardsPerTurn": 1},
            "phases": [
                {"id": "angry", "name": "Angry", "at": {"kind": "percent", "percent": 50}, "line": "Now I am angry!",
                 "draw": 1, "summon": [{"cardId": self.imp, "count": 2}], "style": {"aggression": 2.0}},
                {"id": "wild", "name": "Wild", "at": {"kind": "amount", "amount": 10},
                 "abilities": [{"id": "burn", "name": "Burn", "trigger": {"event": "turnStarts", "whose": "self"},
                    "targets": [{"key": "t", "kind": "player", "player": "opponent"}],
                    "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": "t",
                               "params": {"resource": self.w.life, "mode": "subtract", "amount": 3}}]}]}
            ]
        })
    }

    fn data(&self, boss: Value) -> AiOpponentData {
        serde_json::from_value(json!({"boss": boss})).unwrap()
    }

    fn setup(&self, boss: Value, players: usize) -> MatchSetup {
        let mut seats = vec![Seat::default(); players];
        seats[BOSS].opponent = Some(OpponentSnapshot {
            id: "boss".into(),
            name: "Old King".into(),
            data: self.data(boss),
        });
        MatchSetup {
            secondary: vec![],
            format: None,
            seed: 3,
            decks: vec![vec![self.filler.clone(); 12]; players],
            first_player: Some(0),
            developer_mode: true,
            seats,
            always_ask: false,
            leaders: vec![],
            board: None,
            background: Default::default(),
        }
    }

    fn start(&self, boss: Value) -> Game {
        Game::new(self.w.def(), self.setup(boss, 2)).unwrap()
    }

    fn hit(&self, g: &mut Game, amount: i64) {
        self.change(g, -amount);
    }

    fn change(&self, g: &mut Game, amount: i64) {
        g.apply(
            BOSS,
            Command::AdjustResource {
                player: BOSS,
                resource: self.w.life.clone(),
                amount,
            },
        )
        .unwrap();
    }
}

fn imps(g: &Game, f: &Fight) -> usize {
    zone(g, "field", BOSS)
        .cards
        .iter()
        .filter(|i| g.state().instances[i].card_id == f.imp)
        .count()
}

#[test]
fn a_boss_starts_with_its_own_amount_and_enters_its_phases_once() {
    let f = Fight::new();
    let mut g = f.start(f.boss());
    let life = f.w.life.clone();
    assert_eq!((res(&g, 0, &life), res(&g, BOSS, &life)), (20, 40));
    // Its start is the most it can have, past the game's limit of 25.
    f.change(&mut g, 10);
    assert_eq!(res(&g, BOSS, &life), 40);
    let hand = zone(&g, "hand", BOSS).cards.len();

    f.hit(&mut g, 19);
    assert_eq!(g.state().bosses[&BOSS].phase, 0);
    f.hit(&mut g, 1);
    assert_eq!(g.state().bosses[&BOSS].phase, 1);
    assert_eq!(imps(&g, &f), 2);
    assert_eq!(zone(&g, "hand", BOSS).cards.len(), hand + 1);
    // Healing back up and falling again does not begin it again.
    f.change(&mut g, 10);
    f.hit(&mut g, 10);
    assert_eq!(imps(&g, &f), 2);
    let v = g.view(Viewer::Player(0)).unwrap();
    assert_eq!((v.bosses[0].full, v.bosses[0].phase), (40, 1));
    let at: Vec<i64> = v.bosses[0].phases.iter().map(|p| p.at).collect();
    assert_eq!(at, [20, 10]);
    assert!(v.log.iter().any(|l| l.text.contains("enters \"Angry\"")));
    check_replay(&g);
}

#[test]
fn a_phase_gives_the_boss_abilities_that_it_keeps() {
    let f = Fight::new();
    let mut g = f.start(f.boss());
    let life = f.w.life.clone();
    let round = |g: &mut Game| {
        g.apply(0, Command::EndTurn).unwrap();
        g.apply(BOSS, Command::EndTurn).unwrap();
    };
    round(&mut g);
    assert_eq!(res(&g, 0, &life), 20, "the ability has not begun");
    // One hit past both phases: they begin one after the other.
    f.hit(&mut g, 35);
    assert_eq!(g.state().bosses[&BOSS].phase, 2);
    round(&mut g);
    assert_eq!((res(&g, 0, &life), res(&g, BOSS, &life)), (17, 5));
    f.change(&mut g, 30);
    round(&mut g);
    assert_eq!(res(&g, 0, &life), 14, "it keeps the ability");
    check_replay(&g);

    // A blow that ends the match begins no phase.
    let mut g = f.start(f.boss());
    f.hit(&mut g, 40);
    assert_eq!(
        g.state().status,
        Status::Finished {
            winners: vec![0],
            reason: "every other player lost".into()
        }
    );
    assert_eq!((g.state().bosses[&BOSS].phase, imps(&g, &f)), (0, 0));
}

#[test]
fn ongoing_boss_abilities_make_its_cards_stronger() {
    let f = Fight::new();
    let mut boss = f.boss();
    boss["abilities"] = json!([{"id": "aura", "trigger": {"event": "ongoing"},
        "targets": [{"key": "t", "kind": "card", "chooser": "all", "filter": {"owner": "self", "zone": "field"}}],
        "steps": [{"do": "effect", "effect": "cardforge.modify-value", "target": "t",
                   "params": {"field": "power", "amount": 3}}]}]);
    let mut g = f.start(boss);
    let theirs = fetch(&mut g, BOSS, &f.filler, "field");
    let mine = fetch(&mut g, 0, &f.filler, "field");
    let power = |g: &Game, id| {
        values::number_value(g.def(), &g.state().instances[&id], "power").unwrap_or(0)
    };
    assert_eq!((power(&g, theirs), power(&g, mine)), (4, 1));
    check_replay(&g);
}

#[test]
fn a_boss_is_stronger_for_each_extra_player() {
    let f = Fight::new();
    let life = f.w.life.clone();
    let mut rules = setup::get_rules(f.w.p.db()).unwrap();
    rules.setup.starting_hand = 2;
    rules.players = 4;
    setup::save_rules(&f.w.p, &rules).unwrap();
    let mut g = Game::new(f.w.def(), f.setup(f.boss(), 4)).unwrap();
    assert_eq!(res(&g, BOSS, &life), 70);
    let hands = |g: &Game| [0, BOSS].map(|p| zone(g, "hand", p).cards.len());
    let before = hands(&g);
    assert_eq!(before[1], 4, "two more cards for two extra players");
    for p in [0, 2, 3] {
        g.apply(p, Command::EndTurn).unwrap();
    }
    let after = hands(&g);
    assert_eq!(after[1], before[1] + 3, "its own draw and two more");
    assert_eq!(
        g.view(Viewer::Player(0)).unwrap().bosses[0].phases[0].at,
        35
    );
    check_replay(&g);
}

fn out(f: &Fight, g: &mut Game, player: usize) {
    let resource = f.w.life.clone();
    let amount = -100;
    g.apply(
        player,
        Command::AdjustResource {
            player,
            resource,
            amount,
        },
    )
    .unwrap();
}

#[test]
fn players_fight_a_boss_together_in_a_game_for_two() {
    let f = Fight::new();
    let life = f.w.life.clone();
    let mut g = Game::new(f.w.def(), f.setup(f.boss(), 3)).unwrap();
    assert_eq!(
        [0, 1, 2].map(|p| res(&g, p, &life)),
        [20, 55, 20],
        "stronger against two"
    );
    let v = g.view(Viewer::Player(0)).unwrap();
    let teams: Vec<_> = v
        .teams
        .iter()
        .map(|t| (t.name.as_str(), t.players.clone()))
        .collect();
    assert_eq!(teams, [("The team", vec![0, 2]), ("Old King", vec![1])]);
    assert!(v.team_turns);

    // They have one turn together, then the boss has its turn.
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!((g.state().active_player, g.state().turn), (2, 1));
    g.apply(2, Command::EndTurn).unwrap();
    assert_eq!((g.state().active_player, g.state().turn), (BOSS, 2));
    g.apply(BOSS, Command::EndTurn).unwrap();

    // One of them out: the other fights on, and both win or lose with them.
    for (last, winners) in [(BOSS, vec![0, 2]), (2, vec![BOSS])] {
        let mut g = Game::new(f.w.def(), f.setup(f.boss(), 3)).unwrap();
        out(&f, &mut g, 0);
        assert_eq!(g.state().status, Status::Playing);
        out(&f, &mut g, last);
        let Status::Finished { winners: won, .. } = &g.state().status else {
            panic!("still playing");
        };
        assert_eq!(won, &winners);
        check_replay(&g);
    }

    // The same definition plays an ordinary match again.
    let duel = Game::new(g.shared_def(), f.setup(f.boss(), 2)).unwrap();
    assert_eq!(duel.def().rules.players, 2);
    assert!(duel.def().rules.teams.is_none());
    let mut plain = f.setup(f.boss(), 3);
    plain.seats.clear();
    let e = Game::new(g.shared_def(), plain).err().unwrap().to_string();
    assert!(e.contains("for 2 players"), "{e}");
    assert!(
        Game::new(f.w.def(), f.setup(f.boss(), 5)).is_err(),
        "three at most"
    );
}

#[test]
fn players_can_have_turns_of_their_own_against_a_boss() {
    let f = Fight::new();
    let mut boss = f.boss();
    boss["turns"] = json!("alternate");
    let mut g = Game::new(f.w.def(), f.setup(boss, 3)).unwrap();
    let mut order = vec![];
    for _ in 0..4 {
        let p = g.state().active_player;
        order.push(p);
        g.apply(p, Command::EndTurn).unwrap();
    }
    assert_eq!(order, [0, BOSS, 2, BOSS]);
}

#[test]
fn a_games_own_teams_share_what_they_share_against_a_boss() {
    let f = Fight::new();
    let life = f.w.life.clone();
    let mut rules = setup::get_rules(f.w.p.db()).unwrap();
    rules.players = 4;
    rules.teams =
        serde_json::from_value(json!({"seats": [0, 1, 0, 1], "names": ["Red"], "shared": [life]}))
            .unwrap();
    setup::save_rules(&f.w.p, &rules).unwrap();
    let mut g = Game::new(f.w.def(), f.setup(f.boss(), 3)).unwrap();
    assert!(
        !g.view(Viewer::Player(0)).unwrap().team_turns,
        "as the game"
    );
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: life.clone(),
            amount: -4,
        },
    )
    .unwrap();
    assert_eq!([0, 1, 2].map(|p| res(&g, p, &life)), [16, 55, 16]);
}

#[test]
fn a_boss_can_wait_on_a_board_set_up_by_hand() {
    let f = Fight::new();
    let life = f.w.life.clone();
    let mut g = f.start(f.boss());
    f.hit(&mut g, 22);
    let board = capture(g.def(), g.state()).unwrap();
    assert!(board.bosses.is_empty(), "a scenario is not tied to a boss");
    let mut setup = f.setup(f.boss(), 2);
    setup.decks = vec![vec![]; 2];
    setup.board = Some(Box::new(ScenarioSnapshot {
        id: String::new(),
        name: "Board".into(),
        data: board,
    }));
    let mut g = Game::new(f.w.def(), setup).unwrap();
    // It starts with the 18 it has there.
    assert_eq!(
        (g.state().bosses[&BOSS].full, res(&g, BOSS, &life)),
        (18, 18)
    );
    f.hit(&mut g, 9);
    assert_eq!(g.state().bosses[&BOSS].phase, 2);
    check_replay(&g);
}

#[test]
fn boss_settings_are_checked_and_protect_what_they_use() {
    let f = Fight::new();
    let check = |change: &dyn Fn(&mut Value)| {
        let mut b = f.boss();
        change(&mut b);
        opponents::validate(&f.data(b))
    };
    assert_eq!(check(&|_| {}), Ok(()));
    let bad = |change: &dyn Fn(&mut Value), says: &str| {
        let e = check(change).unwrap_err();
        assert!(e.contains(says), "{e}");
    };
    bad(&|b| b["resource"] = json!(""), "resource");
    bad(&|b| b["amount"] = json!(0), "starts with");
    bad(
        &|b| b["phases"][1]["at"] = json!({"kind": "percent", "percent": 60}),
        "must begin lower",
    );
    bad(
        &|b| b["phases"][0]["style"]["aggression"] = json!(9),
        "aggression",
    );
    bad(&|b| b["phases"][1]["id"] = json!("angry"), "key of its own");
    bad(
        &|b| b["phases"][1]["abilities"][0]["trigger"] = json!({"event": "activated"}),
        "a boss's abilities cannot be used by a player",
    );
    bad(
        &|b| b["phases"][0]["summon"][0]["count"] = json!(50),
        "copies",
    );

    // Saved with the project, the resource it counts on cannot be deleted.
    let id = item(
        &f.w.p,
        SetupKind::AiOpponent,
        "Old King",
        json!({"boss": f.boss()}),
    );
    let state = refs::State::load(&f.w.p.db().conn()).unwrap();
    assert!(refs::collect(&state).iter().any(|r| r.from.source_id == id
        && r.target == refs::Target::Item(SetupKind::Resource, f.w.life.clone())));
    let d = &state.ai_opponents[0].1;
    assert_eq!(d.boss, f.data(f.boss()).boss);
    // An opponent without a boss saves as before.
    let plain = serde_json::to_value(AiOpponentData::default()).unwrap();
    assert!(plain.get("boss").is_none());
}

#[test]
fn a_boss_is_described_and_can_be_copied_to_another_game() {
    let f = Fight::new();
    let d = f.data(f.boss());
    let out = ai::preview(&f.w.def(), "Old King", &d, &|_| true);
    let has = |s: &str| assert!(out.summary.iter().any(|l| l == s), "{:?}", out.summary);
    has("Boss: starts with 40 Life; for each player beyond the first, +15 Life, 1 card at the start, 1 card each turn.");
    has("Phase \"Angry\", at 50% of its Life: draws 1 card, brings in 2 Imp, changes how it plays, says \"Now I am angry!\".");
    has("Phase \"Wild\", at 10 Life: gains 1 ability.");
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    // Counting on something that cannot lose it the match.
    let mut odd = f.boss();
    odd["resource"] = json!(f.w.mana);
    odd["amount"] = json!(8);
    let w = ai::preview(&f.w.def(), "Old King", &f.data(odd), &|_| true).warnings;
    assert!(w.iter().any(|w| w.contains("running out of Mana")), "{w:?}");
    assert!(w.iter().any(|w| w.contains("begins at once")), "{w:?}");

    let id = item(
        &f.w.p,
        SetupKind::AiOpponent,
        "Old King",
        json!({"boss": f.boss()}),
    );
    // Another game that has everything it uses, under other ids.
    let other = Fight::new();
    let copied = |to: &World| {
        let out = opponent_copy::copy(&to.p, f.w.p.root(), std::slice::from_ref(&id)).unwrap();
        let state = refs::State::load(&to.p.db().conn()).unwrap();
        assert!(setup::check_project(to.p.db()).unwrap().is_empty());
        (
            out[0].left_out.clone(),
            state.ai_opponents[0].1.boss.clone(),
        )
    };
    let (left, boss) = copied(&other.w);
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(boss, other.data(other.boss()).boss);
    // One without the imp or Life leaves out those parts.
    let (left, boss) = copied(&World::new());
    assert_eq!(left, ["Boss phase \"Angry\": this game has no \"Imp\""]);
    let boss = boss.unwrap();
    assert!(boss.phases[0].summon.is_empty() && boss.phases[1].abilities.len() == 1);
}
