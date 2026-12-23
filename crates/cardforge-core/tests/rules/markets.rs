//! Markets: rows of cards for sale that refill from a common deck.

use crate::world::*;
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::*;
use cardforge_core::setup;
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs;
use serde_json::{json, Value};

pub fn save(w: &World, markets: Value) -> Result<(), String> {
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    if !rules.zones.iter().any(|z| z.id == "row") {
        for z in [
            json!({"id": "row", "name": "Row", "shared": true}),
            json!({"id": "supply", "name": "Supply", "shared": true, "visibility": "hidden", "ordered": true}),
        ] {
            rules.zones.push(serde_json::from_value(z).unwrap());
        }
    }
    rules.markets = serde_json::from_value(markets).unwrap();
    setup::save_rules(&w.p, &rules)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn market(w: &World, extra: Value) -> Value {
    let mut m = json!({"id": "shop", "name": "Shop", "row": "row", "deck": "supply", "size": 3,
        "refill": "atOnce", "resource": w.mana, "price": {"kind": "field", "field": "power"}, "cards": []});
    for (k, v) in extra.as_object().unwrap() {
        m[k] = v.clone();
    }
    m
}

fn row(g: &Game) -> Vec<InstanceId> {
    shared(g, "row")
}

pub fn shared(g: &Game, id: &str) -> Vec<InstanceId> {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner.is_none())
        .unwrap()
        .cards
        .clone()
}

fn buy(g: &mut Game, p: usize, instance: InstanceId) -> Result<Vec<Event>, EngineError> {
    g.apply(p, Command::Buy { instance })
}

#[test]
fn bought_cards_are_paid_for_and_the_row_refills() {
    let w = World::new();
    let copper = w.card(&w.unit, "Copper", json!({}));
    let gem = w.card(
        &w.unit,
        "Gem",
        json!({"power": 3, "abilities": [
            {"id": "gain", "trigger": {"event": "bought", "source": {"who": "this"}},
             "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "params": {"resource": w.life, "amount": 1}, "target": "triggerPlayer"}]},
            {"id": "tap", "trigger": {"event": "activated"}, "steps": [counts("used", json!(1))]}
        ]}),
    );
    save(
        &w,
        json!([market(
            &w,
            json!({"perTurn": 2, "cards": [{"cardId": gem, "count": 5}]})
        )]),
    )
    .unwrap();
    let mut g = w.game(&[(&copper, 5)], &[(&copper, 5)]);
    assert_eq!((row(&g).len(), shared(&g, "supply").len()), (3, 2));
    let mine = g.view(Viewer::Player(0)).unwrap();
    let z = mine.zones.iter().find(|z| z.zone == "row").unwrap();
    let price = z.cards.as_ref().unwrap()[0].price.as_ref().unwrap();
    assert_eq!(
        (price.market.as_str(), price.amount, &price.resource),
        ("Shop", 3, &w.mana)
    );
    assert_eq!(mine.actions.unwrap().buy, row(&g));

    let first = row(&g)[0];
    // Nobody's card: it cannot be used or played from the row.
    assert!(try_activate(&mut g, 0, first, "tap").is_err());
    assert!(g
        .apply(0, Command::play(first, Some("field".into())))
        .is_err());
    buy(&mut g, 0, first).unwrap();
    assert_eq!((res(&g, 0, &w.mana), res(&g, 0, &w.life)), (7, 21));
    let i = &g.state().instances[&first];
    assert_eq!((i.owner, i.controller, i.common), (0, 0, false));
    assert_eq!(zone_of(&g, first), "grave");
    assert_eq!((row(&g).len(), shared(&g, "supply").len()), (3, 1));
    assert!(!row(&g).contains(&first));

    // At most two a turn.
    let next = row(&g)[0];
    buy(&mut g, 0, next).unwrap();
    let third = row(&g)[0];
    assert!(buy(&mut g, 0, third)
        .unwrap_err()
        .to_string()
        .contains("at most 2 cards"));
    to_turn(&mut g, 2);
    buy(&mut g, 1, third).unwrap();
    let i = &g.state().instances[&third];
    assert_eq!((i.owner, i.controller), (1, 1));
    // The common deck ran out: the row gets shorter.
    assert_eq!((row(&g).len(), shared(&g, "supply").len()), (2, 0));
    to_turn(&mut g, 3);
    let left = row(&g)[0];
    buy(&mut g, 0, left).unwrap();
    assert_eq!(res(&g, 0, &w.mana), 1);
    let last = row(&g)[0];
    assert!(buy(&mut g, 0, last)
        .unwrap_err()
        .to_string()
        .contains("costs 3"));
    check_replay(&g);
}

#[test]
fn rows_can_change_each_turn_and_abilities_reach_them() {
    let w = World::new();
    let a = w.card(&w.unit, "Alpha", json!({"power": 1}));
    let broker = w.card(
        &w.unit,
        "Broker",
        json!({"abilities": [
            {"id": "take", "trigger": {"event": "activated"},
             "targets": [{"key": "it", "filter": {"zone": "row", "owner": "any"}}],
             "steps": [{"do": "effect", "effect": "cardforge.move", "params": {"to": "hand"}, "target": "it"}]},
            {"id": "mine", "trigger": {"event": "activated"},
             "targets": [{"key": "it", "filter": {"zone": "row", "owner": "self"}}],
             "steps": [{"do": "effect", "effect": "cardforge.move", "params": {"to": "hand"}, "target": "it"}]},
            {"id": "watch", "trigger": {"event": "bought", "source": {"who": "opponents"}},
             "steps": [counts("sales", json!(1))]}
        ]}),
    );
    save(
        &w,
        json!([market(
            &w,
            json!({"refill": "turnStarts", "sweep": true, "to": "deck", "phases": ["main"],
                "price": {"kind": "fixed", "amount": 2}, "cards": [{"cardId": a, "count": 9}]})
        )]),
    )
    .unwrap();
    let mut g = w.game(&[(&broker, 3)], &[(&broker, 3)]);
    let b = fetch(&mut g, 1, &broker, "field");
    let m = fetch(&mut g, 0, &broker, "field");
    let before = row(&g);
    activate(&mut g, 0, m, "take");
    target(&mut g, &[before[1]]);
    let i = &g.state().instances[&before[1]];
    assert_eq!(
        (i.owner, i.common),
        (0, false),
        "a taken card is the taker's"
    );
    assert_eq!(zone_of(&g, before[1]), "hand");
    assert_eq!(
        row(&g),
        [before[0], before[2]],
        "refills only at the start of a turn"
    );
    // The row holds nobody's own cards.
    let _ = try_activate(&mut g, 0, m, "mine");
    assert!(g.state().choice.is_none(), "there is nothing to choose");
    assert_eq!(row(&g), [before[0], before[2]]);
    buy(&mut g, 0, before[0]).unwrap();
    assert_eq!(counter(&g, b, "sales"), 1);
    assert_eq!(counter(&g, m, "sales"), 0);
    assert_eq!(zone(&g, "deck", 0).cards[0], before[0]);
    to_turn(&mut g, 2);
    assert_eq!(row(&g).len(), 3);
    assert_eq!(*shared(&g, "supply").last().unwrap(), before[2]);
    g.apply(1, Command::NextPhase).unwrap();
    let c = row(&g)[0];
    assert!(buy(&mut g, 1, c)
        .unwrap_err()
        .to_string()
        .contains("Main phase"));
    check_replay(&g);
}

#[test]
fn the_common_deck_stays_secret_and_the_computer_shops() {
    let w = World::new();
    let cheap = w.card(&w.unit, "Cheap", json!({"power": 1}));
    let dear = w.card(&w.unit, "Dear", json!({"power": 6}));
    let start = w.card(&w.unit, "Start", json!({"abilities": []}));
    save(
        &w,
        json!([market(
            &w,
            json!({"size": 6, "perTurn": 1, "cards": [{"cardId": cheap, "count": 5}, {"cardId": dear, "count": 5}]})
        )]),
    )
    .unwrap();
    let mut g = w.game(&[(&start, 8)], &[(&start, 8)]);
    let theirs = g.view(Viewer::Player(1)).unwrap();
    let supply = theirs.zones.iter().find(|z| z.zone == "supply").unwrap();
    assert!(supply.cards.is_none());
    let decks = vec![vec![start.clone(); 8]; 2];
    let ai = AiPlayer::new(g.def(), 0, AiLevel::Normal, &decks);
    let mut bought = vec![];
    for _ in 0..12 {
        if g.state().active_player != 0 {
            break;
        }
        let Some(m) = ai.choose(&g) else { break };
        if let Command::Buy { instance } = &m.command {
            bought.push(g.state().instances[instance].card_id.clone());
        }
        g.apply(0, m.command).unwrap();
    }
    assert_eq!(bought, [dear], "it buys the best card it can pay for");
}

#[test]
fn markets_are_checked_and_protect_what_they_use() {
    let w = World::new();
    let c = w.card(&w.unit, "Card", json!({}));
    let bad = |extra: Value, want: &str| {
        let e = save(&w, json!([market(&w, extra)])).unwrap_err();
        assert!(e.contains(want), "{e}");
    };
    bad(json!({"row": "field"}), "all players share");
    bad(
        json!({"row": "supply", "deck": "row"}),
        "everyone has to see",
    );
    bad(json!({"deck": "row"}), "already used");
    bad(json!({"size": 0}), "from 1 to");
    bad(json!({"sweep": true}), "cleared first");
    bad(json!({"to": "row"}), "their own");
    bad(json!({"resource": ""}), "resource");
    bad(json!({"cards": [{"cardId": c, "count": 0}]}), "copies");
    save(&w, json!([market(&w, json!({}))])).unwrap();
    let state = refs::State::load(&w.p.db().conn()).unwrap();
    let mana = refs::Target::Item(SetupKind::Resource, w.mana.clone());
    assert!(refs::usages_of(&state, &mana)
        .iter()
        .any(|u| format!("{u:?}").contains("market")));
    // Games without markets save as they did before.
    save(&w, json!([])).unwrap();
    let text = serde_json::to_string(&setup::get_rules(w.p.db()).unwrap()).unwrap();
    assert!(!text.contains("markets"));
}
