//! The demo game, published and installed on two computers, and a player who
//! picks moves from nothing but their own view.
#![allow(dead_code)]

use cardforge_core::decks;
use cardforge_core::engine::Command;
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::player::Library;
use cardforge_core::project::Project;
use cardforge_core::publish::key::PublisherKey;
use cardforge_core::publish::{self, PublishRequest};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::model::GameRules;
use cardforge_core::setup::{self, demo};
use cardforge_net::protocol::*;
use cardforge_net::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

// ------------------------------------------------------------ two computers

pub struct World {
    /// The same game as two computers have it.
    pub games: [Arc<OnlineGame>; 2],
    pub decks: Vec<DeckSubmission>,
    pub names: HashMap<String, String>,
    /// The published `.cfgame`.
    pub file: Vec<u8>,
}

pub fn sandbox() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

pub fn registry(p: &Project) -> Registry {
    extensions::discover(
        &[(EffectSource::Project, p.root().join("effects"))],
        &sandbox(),
    )
}

/// Publish the demo game with changed rules and install it on two computers.
pub fn world(change: impl FnOnce(&mut Value)) -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(dir.path(), "Five Realms", "Five elements.").unwrap();
    demo::add(&project).unwrap();
    decks::add_demo(&project).unwrap();
    let mut rules = serde_json::to_value(setup::get_rules(project.db()).unwrap()).unwrap();
    change(&mut rules);
    let rules: GameRules = serde_json::from_value(rules).unwrap();
    setup::save_rules(&project, &rules).unwrap();
    let mut req: PublishRequest = publish::defaults(&project).unwrap().request;
    req.version = "1.0.0".into();
    let list = decks::list(project.db()).unwrap();
    req.decks = list.into_iter().map(|d| d.id).collect();
    let reg = registry(&project);
    let key = PublisherKey::generate("Test Studio").unwrap();
    let file = publish::publish(&mut project, &reg, &sandbox(), &key, &req, None)
        .unwrap()
        .path;
    let mut out = vec![];
    let games = [0, 1].map(|_| {
        let data = tempfile::tempdir().unwrap();
        let lib = Library::new(data.path());
        let g = lib.install(&file, &sandbox()).unwrap();
        let p = lib.open(&g.id).unwrap();
        out = decks::list(p.db()).unwrap();
        Arc::new(OnlineGame::load(&p, &registry(&p), &g).unwrap())
    });
    let def = &games[0].format(None).unwrap().def;
    World {
        file: std::fs::read(&file).unwrap(),
        names: def
            .cards
            .iter()
            .map(|(id, c)| (id.clone(), c.name.clone()))
            .collect(),
        decks: out
            .iter()
            .map(|d| DeckSubmission {
                cards: d.card_ids(),
                leader: d.leader_id.clone(),
                ..Default::default()
            })
            .collect(),
        games,
    }
}

/// The demo game, where players answer each other and may play face down.
pub fn demo_world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        world(|r| {
            r["turn"]["responses"] = json!({"enabled": true, "autoPass": true});
            r["setup"]["mulligan"] = json!({"max": 1});
        })
    })
}

/// Everybody picks cards in secret, at the same time.
pub fn secret_world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        world(|r| {
            let main = r["phases"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|p| p["id"] == "main")
                .unwrap();
            main["secret"] = json!({"cards": 2});
        })
    })
}

impl World {
    /// The two decks with the fewest cards in common.
    pub fn apart(&self) -> [DeckSubmission; 2] {
        let mut pairs: Vec<_> = (self.decks.iter())
            .flat_map(|a| self.decks.iter().map(move |b| (a, b)))
            .collect();
        pairs.sort_by_key(|(a, b)| kinds(a).intersection(&kinds(b)).count());
        let (a, b) = pairs[0];
        assert!(kinds(b).difference(&kinds(a)).count() >= 10);
        [a.clone(), b.clone()]
    }
}

/// The different cards of a deck.
pub fn kinds(d: &DeckSubmission) -> HashSet<String> {
    d.cards.iter().chain(&d.leader).cloned().collect()
}

/// Small deterministic generator (splitmix64).
pub struct R(pub u64);

impl R {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n.max(1) as u64) as usize
    }
}

pub fn number(v: &Value) -> u32 {
    v.as_u64().expect("a card number") as u32
}

/// Pick a move from nothing but the player's own view.
pub fn pick(view: &Value, p: usize, r: &mut R) -> Command {
    if view["choice"]["player"] == json!(p) {
        let c = &view["choice"];
        let n = c["options"].as_array().unwrap().len();
        let min = c["min"].as_u64().unwrap() as usize;
        let max = (c["max"].as_u64().unwrap() as usize).min(n);
        let count = max.max(min);
        let mut options: Vec<usize> = (0..n).collect();
        while options.len() > count {
            options.remove(r.below(options.len()));
        }
        return Command::Choose { options };
    }
    let a = &view["actions"];
    let mut list = vec![];
    for c in a["play"].as_array().unwrap() {
        for z in c["zones"].as_array().unwrap() {
            if c.get("payWith").is_none() && c.get("onto").is_none() {
                let zone = Some(z.as_str().unwrap().to_string());
                list.push(Command::play(number(&c["instance"]), zone));
            }
        }
    }
    for c in a["activate"].as_array().unwrap() {
        list.push(Command::Activate {
            instance: number(&c["instance"]),
            ability: c["ability"].as_str().unwrap().into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        });
    }
    let picking = view["secret"]["picking"]
        .as_array()
        .is_some_and(|l| l.contains(&json!(p)));
    if !list.is_empty() && r.below(100) < 85 {
        return list.swap_remove(r.below(list.len()));
    }
    if a["pass"] == true || picking {
        Command::Pass
    } else if a["nextPhase"] == true {
        Command::NextPhase
    } else if a["endTurn"] == true {
        Command::EndTurn
    } else {
        // Too many cards in hand.
        let hand = view["zones"]
            .as_array()
            .unwrap()
            .iter()
            .find(|z| z["role"] == "hand" && z["owner"] == json!(p))
            .unwrap();
        Command::Discard {
            instance: number(&hand["cards"][0]["instance"]),
        }
    }
}
