//! Bidding and voting.

use crate::world::*;
use cardforge_core::engine::ai::{AiLevel, AiPlayer};
use cardforge_core::engine::*;
use cardforge_core::setup::model::SetupKind;
use cardforge_core::setup::refs;
use serde_json::{json, Value};

fn used(id: &str, steps: Value) -> Value {
    json!({"id": id, "trigger": {"event": "activated"}, "steps": steps})
}

fn on(effect: &str, params: Value, target: &str) -> Value {
    json!({"do": "effect", "effect": effect, "params": params, "target": target})
}

fn labels(g: &Game) -> Vec<String> {
    g.state().choice.as_ref().unwrap().labels.clone()
}

fn asked(g: &Game) -> usize {
    g.state().choice.as_ref().unwrap().player
}

fn auctioneer(w: &World) -> String {
    let bid = |id: &str, extra: Value| {
        let mut s = json!({"do": "bid", "key": "lot", "resource": w.mana,
            "then": [on("cardforge.modify-resource", json!({"resource": w.life, "amount": {"$result": "lot"}}), "lot"),
                     on("cardforge.modify-resource", json!({"resource": w.life, "amount": -1}), "lot_others")],
            "else": [counts("unsold", json!(1))]});
        for (k, v) in extra.as_object().unwrap() {
            s[k] = v.clone();
        }
        used(id, json!([s, counts("price", json!({"$result": "lot"}))]))
    };
    w.card(
        &w.unit,
        "Auctioneer",
        json!({"abilities": [
            bid("sealed", json!({"secret": true, "tie": "controller"})),
            bid("nobody", json!({"secret": true, "tie": "nobody"})),
            bid("all", json!({"secret": true, "allPay": true, "min": 2})),
            bid("open", json!({})),
            bid("theirs", json!({"who": "opponent", "secret": true})),
        ]}),
    )
}

#[test]
fn secret_bids_are_shown_together_and_the_winner_pays() {
    let w = World::new();
    let c = auctioneer(&w);
    let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    activate(&mut g, 0, a, "sealed");
    assert_eq!(asked(&g), 0);
    assert_eq!(labels(&g).len(), 11, "no bid, and 1 to 10");
    pick(&mut g, "4");
    assert_eq!(asked(&g), 1);
    // Nobody else learns the first bid from the view.
    let theirs = g.view(Viewer::Player(1)).unwrap();
    let text = serde_json::to_string(&theirs).unwrap();
    assert!(!text.contains("secrets") && !text.contains("decisions"));
    assert!(!notes(&g).iter().any(|n| n.contains("bids")));
    pick(&mut g, "7");
    assert!(notes(&g).contains(&"Mana bids: Player 1 4, Player 2 7.".to_string()));
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (10, 3));
    assert_eq!((res(&g, 0, &w.life), res(&g, 1, &w.life)), (19, 27));
    assert_eq!(counter(&g, a, "price"), 7);

    // A tie goes to the ability's controller, or to nobody.
    activate(&mut g, 0, a, "sealed");
    pick(&mut g, "3");
    pick(&mut g, "3");
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (7, 3));
    activate(&mut g, 0, a, "nobody");
    pick(&mut g, "2");
    pick(&mut g, "2");
    assert_eq!(counter(&g, a, "unsold"), 1);
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (7, 3));

    // Everybody pays, and a bid below the smallest is not offered.
    activate(&mut g, 0, a, "all");
    assert_eq!(labels(&g)[..2], ["No bid", "2"]);
    pick(&mut g, "5");
    pick(&mut g, "3");
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (2, 0));

    // Somebody who cannot bid is not asked.
    activate(&mut g, 0, a, "theirs");
    assert!(g.state().choice.is_none());
    assert_eq!(counter(&g, a, "unsold"), 2);
    check_replay(&g);
}

#[test]
fn open_bids_go_up_until_everyone_else_passes() {
    let w = World::new();
    let c = auctioneer(&w);
    let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    activate(&mut g, 0, a, "open");
    pick(&mut g, "2");
    assert_eq!(asked(&g), 1);
    assert_eq!(labels(&g)[..2], ["Pass", "3"]);
    assert!(g
        .state()
        .choice
        .as_ref()
        .unwrap()
        .prompt
        .contains("The highest bid is 2"));
    pick(&mut g, "5");
    pick(&mut g, "6");
    pick(&mut g, "Pass");
    assert!(g.state().choice.is_none());
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (4, 10));
    assert_eq!(notes(&g).iter().filter(|n| n.contains(" bids ")).count(), 3);
    // Going all in ends it when nobody can go higher.
    activate(&mut g, 0, a, "open");
    pick(&mut g, "Pass");
    pick(&mut g, "10");
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (4, 0));
    // Nobody wants it.
    activate(&mut g, 0, a, "open");
    pick(&mut g, "Pass");
    assert_eq!(counter(&g, a, "unsold"), 1);
    // Running out of time is no bid.
    activate(&mut g, 0, a, "open");
    g.apply(0, Command::TimeOut).unwrap();
    assert_eq!(counter(&g, a, "unsold"), 2);
    check_replay(&g);
}

#[test]
fn votes_are_counted_and_ties_are_settled() {
    let w = World::new();
    let vote = |id: &str, extra: Value| {
        let mut s = json!({"do": "vote", "key": "law", "prompt": "Which law?", "options": [
            {"label": "Tax", "steps": [on("cardforge.modify-resource", json!({"resource": w.mana, "amount": -1}), "law")]},
            {"label": "Feast", "steps": [on("cardforge.modify-resource", json!({"resource": w.life, "amount": {"$result": "law"}}), "law")]}
        ]});
        for (k, v) in extra.as_object().unwrap() {
            s[k] = v.clone();
        }
        used(id, json!([s, counts("votes", json!({"$result": "law"}))]))
    };
    let c = w.card(
        &w.unit,
        "Senate",
        json!({"abilities": [
            vote("open", json!({"tie": "controller"})),
            vote("ballot", json!({"tie": "nobody", "secret": true})),
        ]}),
    );
    let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
    let a = fetch(&mut g, 0, &c, "field");
    activate(&mut g, 0, a, "open");
    pick(&mut g, "Feast");
    let prompt = |g: &Game| g.state().choice.as_ref().unwrap().prompt.clone();
    assert!(prompt(&g).contains("votes so far: Player 1: Feast"));
    pick(&mut g, "Feast");
    assert_eq!((res(&g, 0, &w.life), res(&g, 1, &w.life)), (22, 22));
    assert_eq!(counter(&g, a, "votes"), 2);
    activate(&mut g, 0, a, "open");
    pick(&mut g, "Tax");
    pick(&mut g, "Feast");
    assert!(prompt(&g).contains("tied"));
    assert_eq!(asked(&g), 0);
    pick(&mut g, "Tax");
    assert_eq!((res(&g, 0, &w.mana), res(&g, 1, &w.mana)), (9, 10));
    let before = counter(&g, a, "votes");
    activate(&mut g, 0, a, "ballot");
    pick(&mut g, "Tax");
    assert!(!prompt(&g).contains("Tax"));
    pick(&mut g, "Feast");
    assert_eq!(counter(&g, a, "votes"), before);
    assert!(notes(&g).iter().any(|n| n.contains("tied")));
    check_replay(&g);
}

#[test]
fn the_computer_does_not_know_a_secret_bid() {
    let w = World::new();
    let c = auctioneer(&w);
    let decks = vec![vec![c.clone()], vec![c.clone()]];
    let mut moves = vec![];
    for bid in ["No bid", "2", "9"] {
        let mut g = w.game(&[(&c, 1)], &[(&c, 1)]);
        let a = fetch(&mut g, 0, &c, "field");
        activate(&mut g, 0, a, "sealed");
        pick(&mut g, bid);
        for level in [AiLevel::Easy, AiLevel::Normal] {
            let ai = AiPlayer::new(g.def(), 1, level, &decks);
            let m = ai.choose(&g).expect("the computer answers");
            moves.push((level, format!("{:?}", m.command)));
        }
    }
    for m in &moves {
        assert!(
            moves.iter().all(|o| o.0 != m.0 || o.1 == m.1),
            "the bid changed what the computer does: {moves:?}"
        );
    }
}

#[test]
fn contests_are_checked_and_protect_what_they_use() {
    let w = World::new();
    let bid = |extra: Value| {
        let mut s =
            json!({"do": "bid", "key": "lot", "resource": w.mana, "then": [counts("a", json!(1))]});
        for (k, v) in extra.as_object().unwrap() {
            s[k] = v.clone();
        }
        json!({"id": "a", "trigger": {"event": "activated"}, "steps": [s]})
    };
    invalid(bid(json!({"key": "this"})), "decision name");
    invalid(bid(json!({"min": 0})), "smallest bid");
    invalid(bid(json!({"then": []})), "at least one step");
    let mut after = bid(json!({}));
    after["steps"]
        .as_array_mut()
        .unwrap()
        .push(on("cardforge.draw", json!({}), "lot"));
    invalid(after, "lot");
    let mut clash = bid(json!({}));
    clash["targets"] = json!([{"key": "lot_others", "kind": "player"}]);
    invalid(clash, "lost the bid");
    invalid(
        json!({"id": "a", "trigger": {"event": "activated"}, "steps": [
            {"do": "vote", "key": "v", "options": [{"label": "One", "steps": []}]}]}),
        "2 to",
    );
    let c = auctioneer(&w);
    assert!(!c.is_empty());
    let state = refs::State::load(&w.p.db().conn()).unwrap();
    let target = refs::Target::Item(SetupKind::Resource, w.mana.clone());
    let used = refs::usages_of(&state, &target);
    assert!(used.iter().any(|u| format!("{u:?}").contains("Auctioneer")));
}
