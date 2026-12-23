//! Starter kits: every kit is a clean project with a game that plays to its
//! end.

use crate::world::res;
use cardforge_core::decks;
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::opponents::{AiOpponentData, OpponentSnapshot};
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, health, kits};
use std::collections::HashSet;
use std::sync::Arc;

struct Kit {
    _dir: tempfile::TempDir,
    p: Project,
}

fn start(id: &str) -> Kit {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), id, "").unwrap();
    kits::add(&p, id).unwrap_or_else(|e| panic!("{id}: {e}"));
    Kit { _dir: dir, p }
}

impl Kit {
    fn state(&self) -> State {
        State::load(&self.p.db().conn()).unwrap()
    }

    fn boss(&self) -> Option<OpponentSnapshot> {
        let items = setup::list_items(&self.p.db().conn(), SetupKind::AiOpponent).unwrap();
        items.into_iter().find_map(|i| {
            let data: AiOpponentData = serde_json::from_value(i.data).unwrap();
            data.boss.is_some().then_some(OpponentSnapshot {
                id: i.id,
                name: i.name,
                data,
            })
        })
    }

    fn game(&self, seed: u64, developer: bool) -> (Arc<GameDef>, Vec<Vec<String>>, Game) {
        let def = Arc::new(GameDef::from_state(&self.state()).unwrap());
        let decks: Vec<Vec<String>> = decks::list(self.p.db())
            .unwrap()
            .iter()
            .take(2)
            .map(|d| decks::get(self.p.db(), &d.id).unwrap().card_ids())
            .collect();
        let mut seats = vec![Seat::default(); 2];
        seats[1].opponent = self.boss();
        let setup = MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed,
            decks: decks.clone(),
            first_player: Some((seed % 2) as usize),
            developer_mode: developer,
            seats,
            always_ask: false,
            leaders: vec![],
        };
        let g = Game::new(def.clone(), setup).unwrap();
        (def, decks, g)
    }

    fn resource(&self, name: &str) -> String {
        let s = self.state();
        let found = s.resources.iter().find(|(i, _)| i.name == name);
        found.unwrap().0.id.clone()
    }
}

/// Two computers play a match, the second as the kit's boss if it has one;
/// it must end by itself.
fn play_out(kit: &Kit, seed: u64) -> Game {
    let (def, decks, mut g) = kit.game(seed, false);
    let mut ais = vec![
        AiPlayer::new(&def, 0, AiLevel::Easy, &decks),
        AiPlayer::new(&def, 1, AiLevel::Easy, &decks),
    ];
    if let Some(boss) = kit.boss() {
        ais[1] = AiPlayer::with_opponent(&def, 1, &boss, &decks);
    }
    for _ in 0..4000 {
        if g.state().status != Status::Playing {
            return g;
        }
        let ai = ais.iter().find(|a| a.to_act(g.state())).unwrap();
        let mv = ai.choose(&g).unwrap();
        g.apply(ai.player, mv.command.clone())
            .unwrap_or_else(|e| panic!("{:?} refused: {e}", mv.command));
    }
    panic!("no end after turn {}", g.state().turn);
}

#[test]
fn every_kit_is_a_clean_project_of_its_own() {
    for info in kits::list().unwrap() {
        let kit = start(&info.id);
        let h = health::check(&kit.p).unwrap();
        assert_eq!(h, Default::default(), "{}", info.id);
        let s = kit.state();
        assert_eq!(s.cards.len(), info.cards, "{}", info.id);
        assert_eq!(decks::list(kit.p.db()).unwrap().len(), info.decks);
        assert!(info.decks >= 2 && info.opponents >= 1 && !info.how_to_play.is_empty());
        for d in decks::list(kit.p.db()).unwrap() {
            let report = decks::check_deck(&kit.p, &d.id).unwrap();
            assert!(report.valid, "{}: {:?}", d.name, report.problems);
        }

        // No readable key is left, and a second project shares no ids.
        let everything = |k: &Kit| {
            let mut out = serde_json::to_string(&setup::snapshot(k.p.db()).unwrap()).unwrap();
            for c in &k.state().cards {
                out += &serde_json::to_string(&c.values).unwrap();
            }
            out
        };
        let text = everything(&kit);
        assert!(!text.contains("\"@"), "{}", info.id);
        let ids = |k: &Kit| -> HashSet<String> {
            SetupKind::ALL
                .iter()
                .flat_map(|kind| setup::list_items(&k.p.db().conn(), *kind).unwrap())
                .map(|i| i.id)
                .collect()
        };
        assert!(ids(&kit).is_disjoint(&ids(&start(&info.id))));

        // Only an empty project can take one.
        let e = kits::add(&kit.p, &info.id).unwrap_err().to_string();
        assert!(e.contains("empty project"), "{e}");
    }
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "None", "").unwrap();
    assert!(kits::add(&p, "nope").is_err());
}

#[test]
fn matches_of_every_kit_come_to_an_end() {
    for info in kits::list().unwrap() {
        let kit = start(&info.id);
        for seed in 0..2 {
            let g = play_out(&kit, seed);
            let Status::Finished { winners, reason } = &g.state().status else {
                panic!("{} is not finished", info.id);
            };
            assert!(winners.len() <= 1, "{} {seed}: {reason}", info.id);
        }
    }
}

#[test]
fn mana_grows_each_round_in_the_duel() {
    let kit = start("duel");
    let mana = kit.resource("Mana");
    let (_, _, mut g) = kit.game(0, true);
    for p in [0, 1] {
        g.apply(p, Command::Choose { options: vec![0] }).unwrap();
    }
    for (turn, amount) in [(1, 1), (2, 1), (3, 2), (4, 2), (5, 3)] {
        assert_eq!(g.state().turn, turn);
        assert_eq!(
            res(&g, g.state().active_player, &mana),
            amount,
            "turn {turn}"
        );
        g.apply(g.state().active_player, Command::EndTurn).unwrap();
    }
}

#[test]
fn a_new_hand_comes_each_turn_in_the_race() {
    let kit = start("race");
    let coins = kit.resource("Coins");
    let (_, _, mut g) = kit.game(0, true);
    let count = |g: &Game, zone: &str| crate::world::zone(g, zone, 0).cards.len();
    for round in 0..4 {
        assert_eq!(count(&g, "hand"), 5, "round {round}");
        assert_eq!(count(&g, "deck") + count(&g, "discard"), 5);
        for id in crate::world::zone(&g, "hand", 0).cards.clone() {
            g.apply(0, Command::play(id, None)).unwrap();
        }
        assert!(res(&g, 0, &coins) > 0);
        g.apply(0, Command::EndTurn).unwrap();
        assert_eq!(res(&g, 0, &coins), 0);
        g.apply(1, Command::EndTurn).unwrap();
    }
}
