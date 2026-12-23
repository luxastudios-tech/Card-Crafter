//! Publish the demo game as a signed `.cfgame` into a folder (used by the
//! CardForge Player end-to-end tests and handy for trying the Player).
//!
//! `cargo run -p cardforge-core --example publish_demo -- <output folder> [version] [key folder] [--rewards] [--tester] [--pack <player program>]`
//!
//! The game id is fixed and the publisher key is kept in the key folder
//! (default: `<output folder>/demo-key`), so a later run with a new version
//! makes a real update of the earlier file. A new key folder makes a file from
//! a different publisher. `--pack` also writes a standalone zip of the game
//! with that CardForge Player program, as CardForge's Publish screen does.
//! `--rewards` adds a currency, looks to buy, an achievement, quests, tournaments, a
//! campaign and a run, and
//! makes one card stronger, so an update has something new to tell.
//! `--tester` makes it a version for testers, with a Report button, two
//! puzzles and a tutorial.

use cardforge_core::decks;
use cardforge_core::engine::puzzle;
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::KeyStore};
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, cards, demo, ItemInput};
use std::path::PathBuf;

/// A short campaign with every kind of stop and a deck of its own, and a run.
fn campaign(
    project: &Project,
) -> Result<cardforge_core::setup::campaigns::CampaignRules, Box<dyn std::error::Error>> {
    let decks = decks::list(project.db())?;
    let state = State::load(&project.db().conn())?;
    let card = |n: usize| state.cards[n].id.clone();
    let scenery = |id: &str, scene: &str, y: u32, h: u32| serde_json::json!({ "id": id, "name": id, "kind": "scenery", "scene": scene, "box": { "x": 0, "y": y, "w": 100, "h": h } });
    let gems = |n: u32| serde_json::json!({ "currency": "gems", "amount": n });
    Ok(serde_json::from_value(serde_json::json!({
        "list": [{
            "id": "crown", "name": "The Sunken Crown", "description": "Follow the coast and win back the crown.",
            "map": { "id": "map", "name": "Map", "backgroundColor": "#7fb6d9", "blocks": [scenery("Clouds", "clouds", 0, 35), scenery("Hills", "trees", 32, 40), scenery("Swaying grass", "grass", 66, 34)] },
            "paths": { "style": "dashed" },
            "ownDeck": { "starterDeck": decks[0].id },
            "stops": [
                { "id": "sailor", "name": "Old sailor", "x": 12.0, "y": 62.0, "size": 11.0,
                  "does": { "type": "conversation", "lines": [
                    { "speaker": "Old sailor", "text": "So you want the **crown**? The tide took it, and it took my ship as well." },
                    { "speaker": "Old sailor", "text": "Take this. You will need it more than I do." }] },
                  "rewards": [{ "reward": { "type": "currency", "currency": "gems", "amount": 12 } }] },
                { "id": "fork", "name": "Two roads", "x": 32.0, "y": 50.0, "size": 11.0, "color": "#8a5a2b", "after": [{ "stop": "sailor" }],
                  "does": { "type": "choice", "options": [
                    { "id": "beach", "label": "Along the beach", "text": "A trader camps there." },
                    { "id": "woods", "label": "Through the woods", "text": "Shorter, but not empty." }] } },
                { "id": "trader", "name": "Trader", "x": 52.0, "y": 74.0, "size": 11.0, "color": "#2f7d5b", "after": [{ "stop": "fork", "option": "beach" }],
                  "does": { "type": "shop", "shop": "camp" } },
                { "id": "bandits", "name": "Bandits", "x": 54.0, "y": 34.0, "size": 11.0, "color": "#a4372c", "after": [{ "stop": "fork", "option": "woods" }],
                  "does": { "type": "battle", "deck": decks[1].id, "easy": true, "retry": gems(3), "everyWin": [gems(5)] },
                  "rewards": [{ "reward": { "type": "card", "cardId": card(2), "count": 1 } }] },
                { "id": "crown", "name": "The crown", "x": 80.0, "y": 50.0, "size": 15.0, "color": "#c9971c", "after": [{ "stop": "trader" }, { "stop": "bandits" }],
                  "does": { "type": "reward", "pick": 1 },
                  "rewards": [{ "reward": { "type": "card", "cardId": card(0), "count": 2 } }, { "reward": { "type": "currency", "currency": "gems", "amount": 40 } }] }
            ]
        }],
        "shops": [{ "id": "camp", "name": "The trader's camp", "campaign": "crown", "items": [
            { "id": "a", "sells": { "type": "card", "cardId": card(3), "count": 1 }, "price": gems(4), "limit": 1, "stays": true },
            { "id": "b", "sells": { "type": "look", "lookId": "ember" }, "price": gems(9) }] }],
        "runs": [{ "id": "gauntlet", "name": "The Gauntlet", "description": "Three captains in a row. Lose once and it is over.",
            "screen": { "id": "run", "name": "Run", "backgroundColor": "#2b2140", "blocks": [scenery("Swaying grass", "grass", 66, 34)] },
            "starters": [decks[0].id, decks[1].id], "fights": 3,
            "foes": [{ "deck": decks[1].id, "easy": true }, { "deck": decks[0].id, "boss": true, "from": 3, "name": "The Warden" }],
            "cards": [{ "cardId": card(0) }, { "cardId": card(1) }, { "cardId": card(2) }, { "cardId": card(3) }],
            "upgrades": [{ "id": "spark", "name": "Early start", "bonus": { "startCards": 1 } }], "cardOffers": 3, "upgradeOffers": 1, "minCards": 10,
            "prizes": [{ "wins": 1, "rewards": [{ "type": "currency", "currency": "gems", "amount": 5 }] }] }]
    }))?)
}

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
    let rewards = all.iter().any(|a| a == "--rewards");
    all.retain(|a| a != "--rewards");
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
    if rewards {
        let mut rules = cardforge_core::setup::get_rules(project.db())?;
        rules.progression = serde_json::from_value(serde_json::json!({
            "currencies": [{ "id": "gems", "currency": { "name": "Gems", "icon": "◆", "starting": 5 } }],
            "looks": [
                { "id": "ember", "name": "Ember sleeves", "kind": "sleeve", "color": "#e8590c", "price": { "currency": "gems", "amount": 12 } },
                { "id": "chest", "name": "Oak box", "kind": "deckBox", "color": "#7f5539", "free": true },
                { "id": "sea", "name": "Tide playmat", "kind": "playmat", "color": "#1c7ed6" }
            ],
            "achievements": [
                { "id": "first", "name": "First steps", "description": "Every journey starts with one match.", "kind": "play", "count": 1,
                  "rewards": [{ "type": "currency", "currency": "gems", "amount": 10 }, { "type": "title", "title": "Wanderer" }] },
                { "id": "veteran", "name": "Veteran", "kind": "win", "count": 10, "rewards": [{ "type": "look", "lookId": "sea" }] }
            ],
            "quests": { "enabled": true, "perDay": 1, "perWeek": 1,
                "daily": [{ "id": "d1", "name": "A match a day", "kind": "play", "count": 1, "rewards": [{ "type": "currency", "currency": "gems", "amount": 1 }] }],
                "weekly": [{ "id": "w1", "name": "Hard week", "kind": "win", "count": 5, "rewards": [{ "type": "currency", "currency": "gems", "amount": 20 }] }] },
            "tournaments": [
                { "id": "harbor", "name": "Harbor Cup", "description": "Four captains, one harbor.", "players": 4, "bestOf": 1, "entry": { "currency": "gems", "amount": 2 },
                  "prizes": [{ "place": 1, "rewards": [{ "type": "currency", "currency": "gems", "amount": 25 }] }, { "place": 4, "rewards": [{ "type": "title", "title": "Contender" }] }] },
                { "id": "league", "name": "Winter League", "format": "roundRobin", "players": 5, "bestOf": 3 }
            ]
        }))?;
        rules.campaigns = campaign(&project)?;
        rules.front_end.collection.binder = Some(Default::default());
        cardforge_core::setup::save_rules(&project, &rules)?;
    }
    if rewards {
        let state = State::load(&project.db().conn())?;
        let mut card = state
            .cards
            .iter()
            .find(|c| c.values.get("attack").is_some_and(|v| v.is_i64()))
            .ok_or("the demo has no card with an attack")?
            .clone();
        card.values.insert("attack".into(), 9.into());
        cards::save(
            &project,
            serde_json::from_value(serde_json::json!({
                "id": card.id, "cardTypeId": card.card_type_id, "name": card.name, "values": card.values,
                "templateId": card.template_id, "layout": card.layout,
            }))?,
        )?;
    }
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
    if rewards {
        req.notes = "Achievements, quests and looks to unlock have arrived.".into();
    }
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
