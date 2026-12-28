//! What the assistant makes of card texts (`plugins/assistant/check/
//! shapes.json`): Homebrew accepts every ability, and they do on the table
//! what the text says. Runs on the demo game.

use cardforge_core::engine::bench::{Bench, BenchSetup};
use cardforge_core::engine::*;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::scenario::{ScenarioCard, ScenarioData, ScenarioPlayer};
use cardforge_core::setup::{self, demo, ItemInput};
use serde_json::{json, Value};

const UNIT: &str = "cf0de006-0000-4000-8000-000000000001";
const SPELL: &str = "cf0de006-0000-4000-8000-000000000002";
const FIRE: &str = "cf0de003-0000-4000-8000-000000000001";
const LIFE: &str = "cf0de002-0000-4000-8000-000000000002";
/// A Fire Unit with 1 Attack.
const EMBER_SCOUT: &str = "cf0de007-0000-4000-8000-000000000001";
/// A Unit with 4 Health.
const TIDE_WARDEN: &str = "cf0de007-0000-4000-8000-000000000003";
const FROST_BOLT: &str = "cf0de007-0000-4000-8000-000000000018";
/// A Bird with Flying.
const GALE_HAWK: &str = "cf0de007-0000-4000-8000-000000000025";

fn shapes() -> Vec<Value> {
    let text = include_str!("../../../plugins/assistant/check/shapes.json");
    let file: Value = serde_json::from_str(text).unwrap();
    file["cases"].as_array().unwrap().clone()
}

struct Table {
    _dir: tempfile::TempDir,
    bench: Bench,
}

impl Table {
    /// Play a card that has the abilities of `text`, on a
    /// board with one Tide Warden for the enemy and `mine` for the player.
    fn play(text: &str, mine: &[(&str, &str)]) -> Table {
        let case = shapes()
            .into_iter()
            .find(|c| c["text"] == text)
            .unwrap_or_else(|| panic!("no \"{text}\""));
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "Texts", "").unwrap();
        demo::add(&project).unwrap();
        let mut abilities = case["abilities"].clone();
        for (i, a) in abilities.as_array_mut().unwrap().iter_mut().enumerate() {
            a["id"] = json!(format!("00000000-0000-4000-8000-00000000000{i}"));
        }
        let spell = case["spell"] == true;
        let mut values =
            json!({ "abilities": abilities, "cost": {FIRE: 1}, "element": [FIRE], "text": text });
        if !spell {
            values["attack"] = json!(1);
            values["health"] = json!(1);
        }
        let card = cards::save(
            &project,
            CardInput {
                id: None,
                card_type_id: if spell { SPELL } else { UNIT }.into(),
                name: "Tested".into(),
                values: values.as_object().unwrap().clone(),
                parked: None,
                template_id: None,
                layout: None,
            },
        )
        .unwrap_or_else(|e| panic!("{text}: {e}"));
        let mut placed: Vec<ScenarioCard> = mine
            .iter()
            .map(|(card, zone)| ScenarioCard::new(*card, 0, *zone))
            .collect();
        placed.push(ScenarioCard::new(TIDE_WARDEN, 1, "field"));
        placed.push(ScenarioCard::new(card.id.clone(), 0, "hand"));
        let board = ScenarioData {
            turn: 3,
            phase: Some("main".into()),
            cards: placed,
            players: vec![ScenarioPlayer {
                pools: [(FIRE.to_string(), 1)].into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let scenario = setup::save_item(
            &project,
            SetupKind::Scenario,
            ItemInput {
                id: None,
                name: "Board".into(),
                data: serde_json::to_value(board).unwrap(),
            },
        )
        .unwrap();
        let registry = Registry {
            effects: vec![],
            conflicts: vec![],
        };
        let bench = Bench::start(
            &project,
            &registry,
            BenchSetup {
                format: None,
                scenario: Some(scenario.id),
                keep_decks: false,
                secondary: vec![],
                decks: vec![vec![], vec![FROST_BOLT.into(); 5]],
                seed: Some(7),
                first_player: Some(0),
                developer: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                opponents: vec![],
                background: Default::default(),
            },
        )
        .unwrap();
        let mut t = Table { _dir: dir, bench };
        let played = *t.zone("hand", 0).last().unwrap();
        t.go(Command::PlayCard {
            instance: played,
            zone: None,
            onto: None,
            payment: vec![],
            pool_payment: Default::default(),
            face_down: false,
            x: None,
            materials: vec![],
            space: None,
        });
        t
    }

    fn go(&mut self, c: Command) {
        let v = self.bench.apply(0, c, Viewer::Developer).unwrap();
        assert!(v.error.is_none(), "{:?}", v.error);
    }

    /// Answer the choice that is open; it offers this many options.
    fn choose(&mut self, offered: usize, options: &[usize]) {
        let c = self.bench.game().state().choice.clone();
        let c = c.expect("nothing to choose");
        assert_eq!(c.options.len().max(c.labels.len()), offered, "{c:?}");
        self.go(Command::Choose {
            options: options.to_vec(),
        });
    }

    fn done(&self) {
        let s = self.bench.game().state();
        assert!(s.choice.is_none() && s.stack.is_empty(), "{:?}", s.choice);
    }

    fn zone(&self, zone: &str, player: usize) -> Vec<InstanceId> {
        let s = self.bench.game().state();
        s.zones
            .iter()
            .find(|z| z.zone_id == zone && z.owner == Some(player))
            .unwrap()
            .cards
            .clone()
    }

    fn cards(&self, zone: &str, player: usize) -> Vec<String> {
        let s = self.bench.game().state();
        self.zone(zone, player)
            .iter()
            .map(|i| s.instances[i].card_id.clone())
            .collect()
    }

    fn value(&self, id: InstanceId, field: &str) -> i64 {
        let g = self.bench.game();
        values::number_value(g.def(), &g.state().instances[&id], field).unwrap()
    }

    fn life(&self, player: usize) -> i64 {
        self.bench.game().state().players[player].resources[LIFE]
    }
}

const DECK: [(&str, &str); 4] = [
    (EMBER_SCOUT, "deck"),
    (FROST_BOLT, "deck"),
    (GALE_HAWK, "deck"),
    (TIDE_WARDEN, "deck"),
];

#[test]
fn homebrew_accepts_everything_the_assistant_makes() {
    use cardforge_core::effects::{validate_abilities, AbilityHome};
    use cardforge_core::setup::model::Ability;
    for c in shapes() {
        for a in c["abilities"].as_array().unwrap() {
            let mut a = a.clone();
            a["id"] = json!("00000000-0000-4000-8000-000000000000");
            let a: Ability =
                serde_json::from_value(a).unwrap_or_else(|e| panic!("{}: {e}", c["text"]));
            validate_abilities(&[a], AbilityHome::Card)
                .unwrap_or_else(|e| panic!("{}: {e}", c["text"]));
        }
    }
}

#[test]
fn a_condition_decides() {
    let text = "Deal 2 damage to an enemy Unit. If you control a Bird, deal 4 damage instead.";
    let t = Table::play(text, &[]);
    t.done();
    assert_eq!(t.value(t.zone("field", 1)[0], "health"), 2);
    let t = Table::play(text, &[(GALE_HAWK, "field")]);
    t.done();
    assert!(t.zone("field", 1).is_empty(), "four damage destroys it");

    let text = "As long as you control a Unit with Flying, this Unit gets +2 Attack.";
    for (mine, attack) in [(EMBER_SCOUT, 1), (GALE_HAWK, 3)] {
        let t = Table::play(text, &[(mine, "field")]);
        let it = *t.zone("field", 0).last().unwrap();
        assert_eq!(t.value(it, "attack"), attack);
    }
}

#[test]
fn one_of_two_happens() {
    let text = "Choose one: draw two cards, or deal 2 damage to an enemy Unit.";
    let mut t = Table::play(text, &DECK);
    // The target comes first and may be left out.
    t.choose(1, &[]);
    t.choose(2, &[0]);
    t.done();
    assert_eq!(t.zone("hand", 0).len(), 2);
    let mut t = Table::play(text, &DECK);
    t.choose(1, &[0]);
    t.choose(2, &[1]);
    t.done();
    assert_eq!(t.value(t.zone("field", 1)[0], "health"), 2);
    assert!(t.zone("hand", 0).is_empty());
}

#[test]
fn cards_are_found_in_the_deck() {
    let mut t = Table::play(
        "Search your deck for a Fire Unit with 3 or less Attack, put it into your hand, then shuffle your deck.",
        &DECK,
    );
    t.choose(1, &[0]);
    t.done();
    assert_eq!(t.cards("hand", 0), [EMBER_SCOUT]);

    let mut t = Table::play(
        "Look at the top three cards of your deck. Put one into your hand and the rest on the bottom of your deck.",
        &DECK,
    );
    t.choose(3, &[2]);
    t.done();
    assert_eq!(t.cards("hand", 0), [GALE_HAWK]);
    assert_eq!(t.cards("deck", 0)[0], TIDE_WARDEN);
    assert_eq!(t.zone("deck", 0).len(), 3);
}

#[test]
fn amounts_are_counted() {
    let t = Table::play(
        "Draw a card for each Bird you control.",
        &[&DECK[..], &[(GALE_HAWK, "field"), (GALE_HAWK, "field")]].concat(),
    );
    t.done();
    assert_eq!(t.zone("hand", 0).len(), 2);
    let t = Table::play(
        "Deal damage equal to the number of Spells in your discard pile to an enemy Unit.",
        &[
            (FROST_BOLT, "discard"),
            (FROST_BOLT, "discard"),
            (GALE_HAWK, "discard"),
        ],
    );
    t.done();
    assert_eq!(t.value(t.zone("field", 1)[0], "health"), 2);
}

#[test]
fn the_answer_to_you_may_counts() {
    let text = "You may discard a card. If you do, draw two cards. Otherwise, gain 1 Health.";
    let hand = [&DECK[..], &[(EMBER_SCOUT, "hand")]].concat();
    let mut t = Table::play(text, &hand);
    let life = t.life(0);
    t.choose(2, &[1]);
    t.done();
    assert_eq!((t.life(0), t.zone("hand", 0).len()), (life + 1, 1));
    let mut t = Table::play(text, &hand);
    t.choose(2, &[0]);
    t.done();
    assert_eq!((t.life(0), t.zone("hand", 0).len()), (life, 2));
}
