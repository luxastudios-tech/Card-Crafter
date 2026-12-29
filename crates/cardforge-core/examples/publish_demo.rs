//! Publish the demo game as a signed `.cfgame` into a folder (used by the
//! CardForge Player end-to-end tests and handy for trying the Player).
//!
//! `cargo run -p cardforge-core --example publish_demo -- <output folder> [version] [key folder] [--rewards] [--live] [--tester] [--ready] [--address <web address>] [--store <address> <key> <addon file>] [--pack <player program>]`
//!
//! The game id is fixed and the publisher key is kept in the key folder
//! (default: `<output folder>/demo-key`), so a later run with a new version
//! makes a real update of the earlier file. A new key folder makes a file from
//! a different publisher. `--pack` also writes a standalone zip of the game
//! with that CardForge Player program, as CardForge's Publish screen does.
//! `--rewards` adds a currency, looks to buy, an achievement, quests, tournaments, a
//! campaign and a run, and
//! makes one card stronger, so an update has something new to tell.
//! `--live` (with `--rewards`) adds a yearly winter event with a shop, deals, a
//! bundle, quests and a reward track, and daily gifts.
//! `--tester` makes it a version for testers, with a Report button, two
//! puzzles and a tutorial.
//! `--address` turns live updates on with that address and also writes the
//! folder to upload, `<output folder>/upload`, with a piece of news and, with
//! `--live`, one shop item switched off.
//! `--store` (with `--rewards`) sells Gems and a deck for real money, through
//! that receipt service, and packs the purchases addon into the game.
//! `--ready` publishes the complete demo game instead, with its front end
//! (not together with `--rewards`).

use cardforge_core::decks;
use cardforge_core::engine::puzzle;
use cardforge_core::extensions::{self, EffectSource, Registry};
use cardforge_core::project::Project;
use cardforge_core::publish::{self, game::DeckMode, key::KeyStore};
use cardforge_core::purchases;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, cards, demo, ItemInput};
use cardforge_core::updates;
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

/// A winter event with everything of its own, and gifts for every day.
fn add_live(project: &Project) -> Result<(), Box<dyn std::error::Error>> {
    let decks = decks::list(project.db())?;
    let state = State::load(&project.db().conn())?;
    let card = |n: usize, amount: u32, currency: &str| serde_json::json!({ "id": format!("card{n}"), "sells": { "type": "card", "cardId": state.cards[n].id, "count": 1 }, "price": { "currency": currency, "amount": amount } });
    let coins = |n: u32| serde_json::json!({ "type": "currency", "currency": "gems", "amount": n });
    let mut rules = serde_json::to_value(&state.rules)?;
    let list = |v: &mut serde_json::Value, more: serde_json::Value| {
        if let Some(l) = v.as_array_mut() {
            l.push(more);
        } else {
            *v = serde_json::json!([more]);
        }
    };
    list(
        &mut rules["progression"]["currencies"],
        serde_json::json!({ "id": "flakes", "currency": { "name": "Snowflakes", "icon": "❄", "starting": 30, "perWin": 10, "perLoss": 5 } }),
    );
    list(
        &mut rules["campaigns"]["shops"],
        serde_json::json!({ "id": "market", "name": "Market", "columns": 4,
            "featured": [{ "id": "starter", "banner": { "title": "Starter bundle", "text": "A whole deck, sleeves and Gems", "color": "#8a3b12" }, "item": "bundle" }],
            "daily": { "slots": 3, "picks": [{ "item": "card0", "off": 50 }, { "item": "card1", "off": 25 }, { "item": "card2", "off": 25 }, { "item": "card3", "off": 40 }, { "item": "card4", "off": 30, "only": true }] },
            "items": [card(0, 20, "gems"), card(1, 16, "gems"), card(2, 12, "gems"), card(3, 25, "gems"), card(4, 40, "gems"), card(5, 15, "flakes"),
                { "id": "bundle", "name": "Starter bundle", "limit": 1, "sells": { "type": "look", "lookId": "ember" }, "with": [coins(50)], "decks": [decks[0].id], "price": { "currency": "gems", "amount": 120 } }] }),
    );
    rules["live"] = serde_json::json!({
        "codes": [{ "id": "party", "code": "SNOW-DAY-2026", "message": "Thank you for playing the Winter Fair!",
            "rewards": [coins(25), { "type": "unlockPack", "packId": "frost", "count": 1 }] }],
        "unlockPacks": [{ "id": "frost", "name": "Frost chest", "description": "Gems every time, and one treasure from under the ice.",
            "look": { "color": "#1c6ea4", "color2": "#312e81", "tagline": "Unlock Pack" },
            "rewards": [coins(50)], "draws": 1, "chances": [
                { "weight": 70, "reward": { "type": "card", "cardId": state.cards[3].id, "count": 1 } },
                { "weight": 30, "reward": { "type": "title", "title": "Ice Breaker" } }] }],
        "events": [{ "id": "winter", "name": "Winter Fair", "description": "Snow has come to the Five Realms. Win matches for Snowflakes and trade them at the market.",
            "dates": { "from": "2026-12-15", "until": "2027-01-05", "yearly": true }, "announce": 7,
            "banner": { "title": "Winter Fair", "text": "Snowflakes for every match", "color": "#1c6ea4" },
            "shops": ["market"], "currencies": ["flakes"], "items": ["market/card5"], "tracks": ["sled"],
            "leftover": { "type": "convert", "into": { "to": "gems", "per": 5, "gives": 1 } },
            "quests": [{ "id": "warm", "name": "Warm up", "kind": "play", "count": 1, "rewards": [{ "type": "currency", "currency": "flakes", "amount": 20 }] },
                { "id": "roll", "name": "On a roll", "kind": "win", "count": 5, "rewards": [{ "type": "look", "lookId": "sea" }] }] }],
        "tracks": [{ "id": "sled", "name": "Sled ride", "perWin": 10, "perLoss": 5, "perQuest": 10, "steps": [
            { "id": "a", "points": 10, "rewards": [coins(5)] }, { "id": "b", "points": 30, "rewards": [{ "type": "card", "cardId": state.cards[0].id, "count": 1 }] },
            { "id": "c", "points": 60, "rewards": [coins(20)] }, { "id": "d", "points": 100, "rewards": [{ "type": "title", "title": "Snow Captain" }] }] }],
        "login": { "enabled": true, "again": true, "days": [
            { "rewards": [coins(5)] }, { "rewards": [coins(5)] }, { "rewards": [coins(10)] }, { "rewards": [{ "type": "card", "cardId": state.cards[2].id, "count": 1 }] },
            { "rewards": [coins(15)] }, { "rewards": [coins(20)] }, { "rewards": [coins(50), { "type": "title", "title": "Loyal friend" }] }] }
    });
    setup::save_rules(project, &serde_json::from_value(rules)?)?;
    Ok(())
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
    let live = all.iter().any(|a| a == "--live");
    all.retain(|a| a != "--live");
    let tester = all.iter().any(|a| a == "--tester");
    all.retain(|a| a != "--tester");
    let address = match all.iter().position(|a| a == "--address") {
        Some(i) if i + 1 < all.len() => {
            all.remove(i);
            Some(all.remove(i))
        }
        Some(_) => return Err("--address needs a web address".into()),
        None => None,
    };
    let store = match all.iter().position(|a| a == "--store") {
        Some(i) if i + 3 < all.len() => {
            all.remove(i);
            let (address, key, addon) = (all.remove(i), all.remove(i), all.remove(i));
            Some((address, key, std::fs::read(addon)?))
        }
        Some(_) => return Err("--store needs an address, a key and the addon's file".into()),
        None => None,
    };
    let ready = all.iter().any(|a| a == "--ready");
    all.retain(|a| a != "--ready");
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
    if ready {
        cardforge_core::setup::ready::demo_game(&project)?;
    } else {
        demo::add(&project)?;
        decks::add_demo(&project)?;
    }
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
    if live {
        add_live(&project)?;
    }
    let mut addon = None;
    if let Some((address, key, file)) = store {
        let mut rules = serde_json::to_value(setup::get_rules(project.db())?)?;
        let deck = decks::list(project.db())?[0].id.clone();
        let paid = |amount: u32| serde_json::json!({ "amount": amount, "currency": "USD" });
        rules["campaigns"]["shops"]
            .as_array_mut()
            .ok_or("--store needs --rewards")?
            .push(serde_json::json!({ "id": "royal", "name": "Royal store", "items": [
                { "id": "gems", "name": "Bag of Gems", "sells": { "type": "currency", "currency": "gems", "amount": 500 }, "price": {}, "paid": paid(499) },
                { "id": "deck", "sells": { "type": "deck", "deckId": deck }, "price": {}, "paid": paid(999) }] }));
        setup::save_rules(&project, &serde_json::from_value(rules)?)?;
        let page = "https://example.com/five-realms".into();
        purchases::save(&project, &purchases::StoreAddress { address, key, page })?;
        addon = Some(file);
    }
    if let Some(address) = &address {
        let mut s = updates::settings(&project)?;
        s.enabled = true;
        s.address = address.clone();
        s.news.push(updates::NewsItem {
            title: "Greetings from the Five Realms".into(),
            text: "New cards are on their way.".into(),
            ..Default::default()
        });
        if live {
            let item = "market/card0".to_string();
            s.switches.items.insert(item, updates::Switch::Off);
        }
        updates::save_settings(&project, s)?;
        let mut rules = cardforge_core::setup::get_rules(project.db())?;
        rules.front_end.loading = serde_json::from_value(serde_json::json!({
            "scene": "home", "place": "bottom",
            "tips": ["Units can attack from the turn after you play them.", "Look at a card up close with a right click."]
        }))?;
        cardforge_core::setup::save_rules(&project, &rules)?;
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
        // The complete demo game has a tutorial of its own.
        if !ready {
            add_tutorial(&project)?;
        }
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
        .take(if ready { usize::MAX } else { 2 })
        .map(|d| d.id)
        .collect();
    let dest = out.join(format!("five-realms-{version}.cfgame"));
    let terms = publish::player_terms::sample(&publish::player_terms::SampleFor {
        game: req.name.clone(),
        name: key.name().into(),
        contact: "hello@example.com".into(),
        law: "Kansas, United States".into(),
    });
    publish::player_terms::save(&project, &terms)?;
    let res = publish::publish_with(&mut project, &reg, &sandbox, &key, &req, Some(&dest), addon)?;
    if address.is_some() {
        let made = updates::make(&project, &key)?;
        std::fs::create_dir(out.join("upload"))?;
        for f in std::fs::read_dir(&made.folder)? {
            let f = f?;
            std::fs::copy(f.path(), out.join("upload").join(f.file_name()))?;
        }
    }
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
