//! Publish the demo game as a signed `.cfgame` into a folder (used by the
//! CardForge Player end-to-end tests and handy for trying the Player).
//!
//! `cargo run -p cardforge-core --example publish_demo -- <output folder> [version] [key folder] [--tester] [--pack <player program>]`
//!
//! The game id is fixed and the publisher key is kept in the key folder
//! (default: `<output folder>/demo-key`), so a later run with a new version
//! makes a real update of the earlier file. A new key folder makes a file from
//! a different publisher. `--pack` also writes a standalone zip of the game
//! with that CardForge Player program, as CardForge's Publish screen does.
//! `--tester` makes it a version for testers, with a Report button, two
//! puzzles and a tutorial.

use cardforge_core::decks;
use cardforge_core::engine::puzzle;
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::KeyStore};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::{self, cards, demo, ItemInput};
use std::path::PathBuf;

/// Two boards to win this turn with fire spells.
fn add_puzzles(project: &Project, reg: &Registry) -> Result<(), Box<dyn std::error::Error>> {
    let all = cards::list(project.db(), &Default::default())?;
    let card = |name: &str, player: usize, zone: &str, copies: u32| {
        let id = &all.iter().find(|c| c.name == name).expect(name).id;
        serde_json::json!({ "cardId": id, "player": player, "zone": zone, "copies": copies })
    };
    let health = setup::snapshot(project.db())?
        .resources
        .into_iter()
        .find(|r| r.name == "Health")
        .expect("Health")
        .id;
    for (name, left, bolts) in [("First spark", 2, 1), ("Twice as hot", 4, 2)] {
        let item = setup::save_item(
            project,
            SetupKind::Scenario,
            ItemInput {
                id: None,
                name: name.into(),
                data: serde_json::json!({
                    "description": "Your rival is nearly out of Health.",
                    "turn": 5, "activePlayer": 0, "phase": "main",
                    "players": [{}, { "resources": { health.clone(): left } }],
                    "cards": [
                        card("Ember Crag", 0, "lands", bolts),
                        card("Searing Bolt", 0, "hand", bolts),
                        card("Ember Crag", 0, "deck", 5),
                        card("Mossy Hollow", 1, "deck", 5),
                    ],
                    "puzzle": { "hint": "Tap your land first." },
                }),
            },
        )?;
        let found = puzzle::prepare(project, reg, &item.id)?.run()?;
        puzzle::keep(project, found)?;
    }
    Ok(())
}

/// A few steps that show a new player how to play a land and a spell.
fn add_tutorial(project: &Project) -> Result<(), Box<dyn std::error::Error>> {
    let all = cards::list(project.db(), &Default::default())?;
    let id = |name: &str| all.iter().find(|c| c.name == name).expect(name).id.clone();
    let card = |name: &str, player: usize, zone: &str, copies: u32| serde_json::json!({ "cardId": id(name), "player": player, "zone": zone, "copies": copies });
    setup::save_item(
        project,
        SetupKind::Scenario,
        ItemInput {
            id: None,
            name: "How to play".into(),
            data: serde_json::json!({
                "description": "Lands and your first turn.",
                "turn": 1, "activePlayer": 0, "phase": "main",
                "cards": [
                    card("Ember Crag", 0, "hand", 1),
                    card("Searing Bolt", 0, "hand", 1),
                    card("Mossy Hollow", 1, "hand", 1),
                    card("Ember Crag", 0, "deck", 10),
                    card("Mossy Hollow", 1, "deck", 10),
                ],
                "tutorial": {
                    "steps": [
                        { "text": "Welcome! These are the cards in your hand.",
                          "point": { "type": "zone", "zone": "hand", "player": 0 } },
                        { "text": "Lands pay for everything else. Play Ember Crag.",
                          "wait": { "type": "play", "cardId": id("Ember Crag") } },
                        { "text": "That is all for now. End your turn.",
                          "wait": { "type": "endTurn" } },
                        { "text": "Your rival played a land too. Now it is your turn again." }
                    ],
                    "script": [
                        { "turn": 2, "action": { "type": "play", "cardId": id("Mossy Hollow") } },
                        { "turn": 2, "action": { "type": "endTurn" } }
                    ],
                    "ending": "You know the basics. Finish this match, or start your own."
                },
            }),
        },
    )?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut all: Vec<String> = std::env::args().skip(1).collect();
    let pack = match all.iter().position(|a| a == "--pack") {
        Some(i) if i + 1 < all.len() => {
            let exe = PathBuf::from(all.remove(i + 1));
            all.remove(i);
            Some(exe)
        }
        Some(_) => return Err("--pack needs the path of the Player program".into()),
        None => None,
    };
    let tester = all.iter().any(|a| a == "--tester");
    all.retain(|a| a != "--tester");
    let mut args = all.into_iter();
    let out = PathBuf::from(
        args.next()
            .ok_or("usage: publish_demo <output folder> [version]")?,
    );
    let version = args.next().unwrap_or_else(|| "1.0.0".into());
    let key_dir = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| out.join("demo-key"));
    std::fs::create_dir_all(&out)?;
    let work = std::env::temp_dir().join(format!("cardforge-publish-demo-{}", std::process::id()));
    let mut project = Project::create(&work, "Five Realms", "The CardForge demo game.")?;
    demo::add(&project)?;
    decks::add_demo(&project)?;
    let sandbox = Sandbox::new(Limits::default())?;
    let official = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../builtin/effects");
    let reg = extensions::discover(
        &[
            (EffectSource::Official, official.clone()),
            (EffectSource::Project, project.root().join("effects")),
        ],
        &sandbox,
    );
    if tester {
        add_puzzles(&project, &reg)?;
        add_tutorial(&project)?;
        let mut rules = setup::snapshot(project.db())?.rules;
        rules.table.replays = true;
        setup::save_rules(&project, &rules)?;
    }
    let store = KeyStore::new(&key_dir);
    let key = match store.load()? {
        Some(k) => k,
        None => store.create("CardForge Demo")?,
    };
    let mut req = publish::defaults(&project)?.request;
    req.game_id = "demo.five-realms".into();
    req.version = version.clone();
    req.deck_mode = DeckMode::Builder;
    req.tester = tester;
    req.decks = decks::list(project.db())?
        .into_iter()
        .take(2)
        .map(|d| d.id)
        .collect();
    let dest = out.join(format!("five-realms-{version}.cfgame"));
    let res = publish::publish(&mut project, &reg, &sandbox, &key, &req, Some(&dest))?;
    drop(project);
    let _ = std::fs::remove_dir_all(&work);
    println!("{}", res.path.display());
    if let Some(exe) = pack {
        let zip = out.join(publish::standalone::default_zip_name(
            "Five Realms",
            &version,
            &exe,
        ));
        let packed = publish::standalone::pack(&res.path, &exe, &official, &zip)?;
        println!("{}", packed.path.display());
    }
    Ok(())
}
