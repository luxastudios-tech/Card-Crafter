//! Dice, random tables, "repeat", steps done later and remembered choices.

use crate::world::*;
use cardforge_core::engine::*;
use cardforge_core::setup::model::*;
use serde_json::{json, Value};

fn used(id: &str, steps: Value) -> Value {
    json!({"id": id, "name": id, "trigger": {"event": "activated"}, "steps": steps})
}

fn rolls(g: &Game) -> Vec<(Vec<i64>, i64)> {
    g.state()
        .log
        .iter()
        .filter_map(|e| match &e.event {
            Event::DiceRolled { rolls, total, .. } => Some((rolls.clone(), *total)),
            _ => None,
        })
        .collect()
}

#[test]
fn dice_totals_feed_later_steps_and_conditions() {
    let w = World::new();
    let c = w.card(
        &w.unit,
        "Gambler",
        json!({"level": 3, "abilities": [
            used("sum", json!([
                {"do": "rollDice", "key": "r", "count": {"$field": "level"}, "sides": 6, "plus": 1},
                counts("sum", json!({"$result": "r"})),
                {"do": "if", "condition": {"type": "result", "key": "r", "comparison": "atLeast", "value": 11},
                    "then": [counts("high", json!(1))], "else": [counts("low", json!(1))]}
            ])),
            used("best", json!([
                {"do": "rollDice", "key": "r", "count": 2, "sides": 20, "keep": "highest"},
                counts("best", json!({"$result": "r"}))
            ]))
        ]}),
    );
    let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    for _ in 0..12 {
        activate(&mut g, 0, a, "sum");
    }
    let r = rolls(&g);
    assert_eq!(r.len(), 12);
    for (dice, total) in &r {
        assert_eq!(dice.len(), 3);
        assert!(dice.iter().all(|d| (1..=6).contains(d)));
        assert_eq!(*total, dice.iter().sum::<i64>() + 1);
    }
    assert_eq!(counter(&g, a, "sum"), r.iter().map(|x| x.1).sum::<i64>());
    let high = r.iter().filter(|x| x.1 >= 11).count() as i64;
    assert_eq!(counter(&g, a, "high"), high);
    assert_eq!(counter(&g, a, "low"), 12 - high);
    assert!(high > 0 && high < 12);
    activate(&mut g, 0, a, "best");
    let (dice, total) = rolls(&g).pop().unwrap();
    assert_eq!(total, *dice.iter().max().unwrap());
    let log = g.view(Viewer::Player(1)).unwrap().log;
    assert!(log
        .iter()
        .any(|l| l.text.starts_with("Player 1 rolled 2 20-sided dice: ")));
    check_replay(&g);
}

#[test]
fn tables_and_repeats_count() {
    let w = World::new();
    let c = w.card(
        &w.unit,
        "Oracle",
        json!({"abilities": [
            used("table", json!([
                {"do": "repeat", "times": 100, "steps": [
                    {"do": "randomTable", "key": "row", "rows": [
                        {"label": "Common", "weight": 9, "steps": [counts("common", json!(1))]},
                        {"label": "Rare", "steps": [counts("rare", json!(1))]}
                    ]},
                    counts("rows", json!({"$result": "row"}))
                ]}
            ])),
            used("until", json!([
                {"do": "repeat", "key": "n", "until": {"type": "counters", "name": "until", "comparison": "atLeast", "count": 10},
                    "steps": [counts("until", json!({"$result": "n"}))]}
            ])),
            used("already", json!([
                {"do": "repeat", "checkFirst": true, "until": {"type": "counters", "name": "until", "comparison": "atLeast", "count": 10},
                    "steps": [counts("until", json!(1))]}
            ])),
            used("never", json!([
                {"do": "repeat", "max": 7, "until": {"type": "counters", "name": "nope", "comparison": "atLeast", "count": 1},
                    "steps": [counts("never", json!(1))]}
            ])),
            used("deep", json!([
                {"do": "repeat", "times": 100, "steps": [{"do": "repeat", "times": 100, "steps": [
                    {"do": "repeat", "times": 100, "steps": [counts("deep", json!(1))]}]}]}
            ])),
            used("none", json!([
                {"do": "repeat", "times": {"$counters": "nope"}, "steps": [counts("none", json!(1))]}
            ]))
        ]}),
    );
    let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    activate(&mut g, 0, a, "table");
    let (common, rare) = (counter(&g, a, "common"), counter(&g, a, "rare"));
    assert_eq!(common + rare, 100);
    assert!(common > 75 && rare > 0, "{common} and {rare}");
    assert_eq!(counter(&g, a, "rows"), common + 2 * rare);
    activate(&mut g, 0, a, "until");
    assert_eq!(counter(&g, a, "until"), 1 + 2 + 3 + 4);
    activate(&mut g, 0, a, "already");
    assert_eq!(counter(&g, a, "until"), 10);
    activate(&mut g, 0, a, "never");
    assert_eq!(counter(&g, a, "never"), 7);
    assert!(notes(&g).iter().any(|n| n.contains("after 7 times")));
    activate(&mut g, 0, a, "deep");
    let deep = counter(&g, a, "deep");
    assert!((500..2_000).contains(&deep), "stopped after {deep}");
    assert!(notes(&g).iter().any(|n| n.contains("too much at once")));
    activate(&mut g, 0, a, "none");
    assert_eq!(counter(&g, a, "none"), 0);
    check_replay(&g);
}

#[test]
fn pushing_your_luck_asks_after_every_time_and_says_what_was_rolled() {
    let w = World::new();
    let c = w.card(
        &w.unit,
        "Thief",
        json!({"abilities": [used("push", json!([
            {"do": "repeat", "ask": true, "max": 5, "steps": [
                {"do": "rollDice", "key": "r", "sides": 6},
                counts("loot", json!({"$result": "r"})),
                {"do": "may", "key": "keep", "prompt": "Bank one?", "steps": [counts("bank", json!(1))]}
            ]}
        ]))]}),
    );
    let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    activate(&mut g, 0, a, "push");
    // Every time asks its own "bank one?".
    let prompt = |g: &Game| g.state().choice.as_ref().unwrap().prompt.clone();
    assert!(prompt(&g).starts_with("push: Bank one? (so far: rolled "));
    pick(&mut g, "Yes");
    assert!(prompt(&g).contains("Do it again?"));
    pick(&mut g, "Yes");
    assert!(prompt(&g).contains("Bank one?"));
    assert_eq!(prompt(&g).matches("rolled").count(), 2);
    pick(&mut g, "No");
    pick(&mut g, "Yes");
    pick(&mut g, "Yes");
    pick(&mut g, "No");
    assert!(g.state().choice.is_none());
    assert_eq!(counter(&g, a, "bank"), 2);
    let r = rolls(&g);
    assert_eq!(r.len(), 3, "rolls taken back while asking are not logged");
    assert_eq!(counter(&g, a, "loot"), r.iter().map(|x| x.1).sum::<i64>());
    check_replay(&g);
}

#[test]
fn delayed_steps_wait_for_their_moment_and_keep_what_they_knew() {
    let w = World::new();
    let victim = w.card(&w.unit, "Victim", json!({"health": 4}));
    let c = w.card(
        &w.unit,
        "Blinker",
        json!({"abilities": [
            {"id": "blink", "name": "Blink", "trigger": {"event": "activated"},
             "targets": [{"key": "it", "filter": {"cardId": victim}}],
             "steps": [
                {"do": "rollDice", "key": "r", "sides": 6},
                {"do": "effect", "effect": "cardforge.move", "params": {"to": "hand"}, "target": "it"},
                {"do": "later", "when": {"event": "turnStarts", "whose": "self"}, "steps": [
                    {"do": "effect", "effect": "cardforge.summon", "target": "it"},
                    counts("roll", json!({"$result": "r"})),
                    {"do": "may", "key": "more", "steps": [counts("yes", json!(1))]}
                ]}
             ]},
            used("bomb", json!([
                {"do": "later", "when": {"event": "phaseStarts", "phase": "end", "whose": "opponent", "skip": 1, "times": 2},
                 "steps": [counts("boom", json!(1))]}
            ])),
            used("now", json!([
                {"do": "later", "when": {"event": "turnEnds", "whose": "any"}, "steps": [counts("ended", json!(1))]}
            ]))
        ]}),
    );
    let mut g = w.game(&[(&c, 1), (&victim, 1)], &[(&victim, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    let v = fetch(&mut g, 0, &victim, "field");
    for id in ["blink", "bomb", "now"] {
        activate(&mut g, 0, a, id);
    }
    assert_eq!(zone_of(&g, v), "hand");
    let later = g.view(Viewer::Player(1)).unwrap().later;
    let when: Vec<&str> = later.iter().map(|l| l.when.as_str()).collect();
    assert_eq!(
        when,
        [
            "at the start of Player 1's next turn",
            "in another player's second End phase, 2 times",
            "the next time a turn ends"
        ]
    );
    to_turn(&mut g, 2);
    assert_eq!(counter(&g, a, "ended"), 1, "this turn's end counts");
    assert_eq!(zone_of(&g, v), "hand");
    let p = g.state().active_player;
    g.apply(p, Command::EndTurn).unwrap();
    assert_eq!(counter(&g, a, "ended"), 1);
    // The start of the turn: it asks its own question, then resolves.
    assert_eq!(g.state().choice.as_ref().unwrap().player, 0);
    pick(&mut g, "Yes");
    assert_eq!(zone_of(&g, v), "field");
    assert_eq!(counter(&g, a, "yes"), 1);
    assert_eq!(counter(&g, a, "roll"), rolls(&g)[0].1);
    assert_eq!(counter(&g, a, "boom"), 0, "one such phase is skipped");
    to_turn(&mut g, 10);
    assert_eq!(counter(&g, a, "boom"), 2);
    assert!(g.state().scheduled.is_empty());
    check_replay(&g);
}

#[test]
fn delayed_steps_survive_their_cards_leaving_the_match() {
    let w = World::new();
    let token = w.card(&w.unit, "Sprite", json!({"health": 1}));
    let c = w.card(
        &w.unit,
        "Caller",
        json!({"abilities": [{"id": "call", "trigger": {"event": "activated"},
            "targets": [{"key": "it", "filter": {"cardId": token}, "count": {"min": 0, "max": 1}}],
            "steps": [
                {"do": "later", "when": {"event": "turnEnds"}, "steps": [
                    {"do": "effect", "effect": "cardforge.destroy", "target": "it"},
                    {"do": "effect", "effect": "cardforge.draw", "params": {"count": 1}, "target": "controller"}]},
                {"do": "effect", "effect": "cardforge.destroy", "target": "it"},
                {"do": "effect", "effect": "cardforge.destroy", "target": "this"}]}]}),
    );
    let mut rules = cardforge_core::setup::get_rules(w.p.db()).unwrap();
    rules.tokens_vanish = true;
    cardforge_core::setup::save_rules(&w.p, &rules).unwrap();
    let maker = w.card(
        &w.unit,
        "Maker",
        json!({"abilities": [used("make", json!([{"do": "effect", "effect": "cardforge.create-token", "params": {"card": token}}]))]}),
    );
    let mut g = w.game(&[(&c, 1), (&maker, 3)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    let m = fetch(&mut g, 0, &maker, "field");
    activate(&mut g, 0, m, "make");
    let t = *g.state().instances.iter().find(|(_, i)| i.token).unwrap().0;
    activate(&mut g, 0, a, "call");
    if g.state().choice.is_some() {
        target(&mut g, &[t]);
    }
    assert!(!g.state().instances.contains_key(&t));
    let hand = zone(&g, "hand", 0).cards.len();
    to_turn(&mut g, 2);
    assert_eq!(zone(&g, "hand", 0).cards.len(), hand + 1);
    check_replay(&g);
}

#[test]
fn cards_remember_elements_types_numbers_players_and_cards() {
    let w = World::new();
    let ember = w.card(&w.unit, "Ember", json!({"element": w.fire, "health": 5}));
    let drop = w.card(&w.unit, "Drop", json!({"element": w.water, "health": 5}));
    let c = w.card(
        &w.unit,
        "Sage",
        json!({"abilities": [
            {"id": "enter", "trigger": {"event": "played"}, "steps": [{"do": "remember", "key": "chosen", "what": {"kind": "element"}}]},
            {"id": "lord", "trigger": {"event": "ongoing"}, "targets": [{"key": "all", "chooser": "all", "filter": {"memory": {"key": "chosen"}}}],
             "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "power", "amount": 2}, "target": "all"}]},
            {"id": "watch", "trigger": {"event": "entersZone", "zone": "field", "source": {"who": "any", "memory": {"key": "chosen"}}},
             "steps": [counts("seen", json!(1))]},
            used("mana", json!([{"do": "effect", "effect": "cardforge.modify-pool", "params": {"element": {"$memory": "chosen"}, "amount": 2}, "target": "controller"}])),
            used("number", json!([
                {"do": "remember", "key": "n", "what": {"kind": "number", "min": 1, "max": 9, "chooser": "opponent"}},
                counts("n", json!({"$memory": "n"})),
                {"do": "if", "condition": {"type": "remembers", "key": "n", "comparison": "atLeast", "value": 5}, "then": [counts("big", json!(1))]}])),
            used("forget", json!([{"do": "remember", "key": "chosen", "what": {"kind": "nothing"}}])),
            {"id": "exile", "trigger": {"event": "activated"}, "targets": [{"key": "it", "filter": {"cardId": drop}}], "steps": [
                {"do": "effect", "effect": "cardforge.move", "params": {"to": "grave"}, "target": "it"},
                {"do": "remember", "key": "held", "what": {"kind": "targets", "of": "it"}}]},
            {"id": "release", "trigger": {"event": "leavesZone", "zone": "field"}, "steps": [
                {"do": "effect", "effect": "cardforge.summon", "target": "memory:held"}]}
        ]}),
    );
    let mut g = w.game(&[(&c, 2), (&ember, 1), (&drop, 1)], &[(&ember, 1)]);
    let a = fetch(&mut g, 0, &c, "hand");
    let d = fetch(&mut g, 0, &drop, "field");
    g.apply(0, Command::play(a, None)).unwrap();
    pick(&mut g, "Fire");
    let e = fetch(&mut g, 1, &ember, "field");
    assert_eq!(counter(&g, a, "seen"), 1);
    assert_eq!(num(&g, e, "power"), 2);
    assert!(values::number_value(g.def(), &g.state().instances[&d], "power").is_none());
    activate(&mut g, 0, a, "mana");
    assert_eq!(pool(&g, 0, &w.fire), 2);
    activate(&mut g, 0, a, "number");
    assert_eq!(g.state().choice.as_ref().unwrap().player, 1);
    pick(&mut g, "7");
    assert_eq!((counter(&g, a, "n"), counter(&g, a, "big")), (7, 1));
    let view = g.view(Viewer::Player(1)).unwrap();
    let card = view
        .zones
        .iter()
        .flat_map(|z| z.cards.iter().flatten())
        .find(|x| x.instance == a)
        .unwrap();
    let known: Vec<(&str, &str)> = card
        .memory
        .iter()
        .map(|m| (m.key.as_str(), m.text.as_str()))
        .collect();
    assert_eq!(known, [("chosen", "Fire"), ("n", "7")]);
    activate(&mut g, 0, a, "forget");
    assert!(values::number_value(g.def(), &g.state().instances[&e], "power").is_none());
    // "Until this leaves play": it still knows the card after it left.
    activate(&mut g, 0, a, "exile");
    if g.state().choice.is_some() {
        target(&mut g, &[d]);
    }
    assert_eq!(zone_of(&g, d), "grave");
    g.apply(
        0,
        Command::MoveCard {
            instance: a,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(zone_of(&g, d), "field");
    // Coming into play again starts fresh.
    g.apply(
        0,
        Command::MoveCard {
            instance: a,
            zone: "field".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert!(g.state().instances[&a].memory.is_empty());
    check_replay(&g);
}

#[test]
fn remembered_hidden_cards_stay_hidden() {
    let w = World::new();
    let secret = w.card(&w.unit, "Secret", json!({}));
    let c = w.card(
        &w.unit,
        "Keeper",
        json!({"abilities": [{"id": "peek", "trigger": {"event": "activated"},
            "targets": [{"key": "it", "filter": {"zone": "hand", "owner": "self"}}],
            "steps": [{"do": "remember", "key": "card", "what": {"kind": "targets", "of": "it"}},
                {"do": "if", "condition": {"type": "matchesMemory", "subject": "it", "key": "card", "sameName": true}, "then": [counts("same", json!(1))]}]}]}),
    );
    let mut g = w.game(&[(&c, 1), (&secret, 2)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    fetch(&mut g, 0, &secret, "hand");
    activate(&mut g, 0, a, "peek");
    assert_eq!(counter(&g, a, "same"), 1);
    let theirs = serde_json::to_string(&g.view(Viewer::Player(1)).unwrap()).unwrap();
    assert!(!theirs.contains("Secret") && !theirs.contains(&secret));
    let mine = serde_json::to_string(&g.view(Viewer::Player(0)).unwrap()).unwrap();
    assert!(mine.contains("Secret"));
}

#[test]
fn new_steps_are_validated() {
    let a = |steps: Value| json!({"id": "x", "trigger": {"event": "played"}, "steps": steps});
    invalid(
        a(json!([{"do": "rollDice", "key": "Bad Name"}])),
        "a result name",
    );
    invalid(
        a(json!([{"do": "rollDice", "key": "r", "count": 51}])),
        "from 1 to 50",
    );
    invalid(
        a(json!([{"do": "rollDice", "key": "r", "sides": 1}])),
        "from 2 to 1000",
    );
    invalid(
        a(json!([counts("a", json!({"$result": "r"}))])),
        "makes a result called",
    );
    invalid(
        a(json!([{"do": "randomTable", "rows": []}])),
        "1 to 20 rows",
    );
    invalid(
        a(json!([{"do": "randomTable", "rows": [{"label": "A", "weight": 0}]}])),
        "the chance must be",
    );
    invalid(
        a(json!([{"do": "repeat", "steps": [counts("a", json!(1))]}])),
        "needs a number of times",
    );
    invalid(
        a(json!([{"do": "repeat", "times": 101, "steps": [counts("a", json!(1))]}])),
        "from 1 to 100",
    );
    invalid(
        a(json!([{"do": "repeat", "times": 2, "steps": []}])),
        "at least one step",
    );
    invalid(
        a(
            json!([{"do": "later", "when": {"event": "phaseStarts"}, "steps": [counts("a", json!(1))]}]),
        ),
        "needs a phase",
    );
    invalid(
        a(json!([{"do": "remember", "key": "n", "what": {"kind": "number", "min": 1, "max": 99}}])),
        "at most 50 apart",
    );
    invalid(
        json!({"id": "x", "trigger": {"event": "played"}, "condition": {"type": "result", "key": "r", "value": 1},
            "steps": [{"do": "rollDice", "key": "r"}]}),
        "makes a result called",
    );
    for step in [
        json!({"do": "rollDice", "key": "r"}),
        json!({"do": "repeat", "times": 2, "steps": [{"do": "effect", "effect": "cardforge.protect"}]}),
        json!({"do": "later", "when": {"event": "turnEnds"}, "steps": []}),
        json!({"do": "remember", "key": "r", "what": {"kind": "nothing"}}),
    ] {
        invalid(
            json!({"id": "x", "trigger": {"event": "ongoing"}, "steps": [step]}),
            "ongoing abilities cannot",
        );
    }
}

#[test]
fn unused_features_leave_abilities_as_they_were() {
    // What the new fields default to is left out when saved.
    let v = json!({"abilityVersion": 1, "id": "x", "name": "", "trigger": {"event": "played", "source": {"who": "any"}},
        "targets": [{"key": "t", "kind": "card", "filter": {"zone": "hand"}, "player": "any", "count": {"min": 1, "max": 1}, "chooser": "controller"}],
        "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {}}]});
    let a: Ability = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(serde_json::to_value(&a).unwrap(), v);
}
