//! Starter kits: every kit is a clean project with a game that plays to its
//! end.

use crate::world::res;
use cardforge_core::decks;
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::opponents::{AiOpponentData, DeckChoice, OpponentSnapshot};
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
        let players = def.rules.players as usize;
        self.game_for(def, players, seed, developer)
    }

    /// A boss plays in the second seat with its own deck; the other seats
    /// take turns with the other decks.
    fn game_for(
        &self,
        def: Arc<GameDef>,
        players: usize,
        seed: u64,
        developer: bool,
    ) -> (Arc<GameDef>, Vec<Vec<String>>, Game) {
        let boss = self.boss();
        let its = boss.as_ref().and_then(|b| match &b.data.deck {
            DeckChoice::Always { deck_id } => Some(deck_id.clone()),
            _ => None,
        });
        let (bosses, others): (Vec<_>, Vec<_>) = decks::list(self.p.db())
            .unwrap()
            .into_iter()
            .partition(|d| Some(&d.id) == its.as_ref());
        let mut left = others.iter().cycle();
        let decks: Vec<Vec<String>> = (0..players)
            .map(|p| {
                let d = bosses.first().filter(|_| p == 1);
                let id = &d.unwrap_or_else(|| left.next().unwrap()).id;
                decks::get(self.p.db(), id).unwrap().card_ids()
            })
            .collect();
        let mut seats = vec![Seat::default(); players];
        seats[1].opponent = boss;
        let setup = MatchSetup {
            board: None,
            format: None,
            secondary: vec![],
            seed,
            decks: decks.clone(),
            first_player: Some(seed as usize % players),
            developer_mode: developer,
            seats,
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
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
    let (_, decks, g) = kit.game(seed, false);
    play_on(kit, &decks, g)
}

fn play_on(kit: &Kit, decks: &[Vec<String>], mut g: Game) -> Game {
    let def = g.shared_def();
    let mut ais: Vec<AiPlayer> = (0..decks.len())
        .map(|p| AiPlayer::new(&def, p, AiLevel::Easy, decks))
        .collect();
    if let Some(boss) = kit.boss() {
        ais[1] = AiPlayer::with_opponent(&def, 1, &boss, decks);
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

fn comes_to_an_end(id: &str, seeds: u64) {
    let kit = start(id);
    for seed in 0..seeds {
        let g = play_out(&kit, seed);
        let Status::Finished { winners, reason } = &g.state().status else {
            panic!("{id} is not finished");
        };
        let team = g.def().rules.teams.is_some() && winners == &[0, 2];
        assert!(winners.len() <= 1 || team, "{id} {seed}: {reason}");
    }
}

// Whole matches between computers take a while, so each kit has a test of
// its own: they run side by side.
#[test]
fn matches_of_the_duel_come_to_an_end() {
    comes_to_an_end("duel", 2);
}

#[test]
fn matches_of_the_lane_battler_come_to_an_end() {
    comes_to_an_end("lanes", 2);
}

#[test]
fn matches_of_the_race_come_to_an_end() {
    comes_to_an_end("race", 2);
}

#[test]
fn matches_of_the_boss_battle_come_to_an_end() {
    comes_to_an_end("boss", 2);
}

#[test]
fn matches_of_the_cooperative_kit_come_to_an_end() {
    comes_to_an_end("coop", 1);
    assert_eq!(kits::list().unwrap().len(), 5, "each kit is played above");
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
