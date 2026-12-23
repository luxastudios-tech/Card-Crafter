//! Trying one ability on a pretend board from the card editor.

use crate::world::World;
use cardforge_core::engine::advice::Draft;
use cardforge_core::engine::try_ability::{try_ability, AbilityTrial, TryAbility};
use cardforge_core::engine::view::MatchView;
use cardforge_core::engine::EngineError;
use cardforge_core::extensions::Registry;
use cardforge_core::project::Project;
use cardforge_core::setup::demo;
use cardforge_core::setup::model::FieldKind;
use cardforge_core::setup::refs::State;
use serde_json::{json, Value};

fn world() -> World {
    let w = World::new();
    w.card(
        &w.unit,
        "Bear",
        json!({"health": 3, "power": 2, "element": w.earth}),
    );
    w.card(
        &w.unit,
        "Fish",
        json!({"health": 2, "power": 1, "element": w.water}),
    );
    w
}

fn step(effect: &str, target: &str, params: Value) -> Value {
    json!({"do": "effect", "effect": format!("cardforge.{effect}"), "target": target, "params": params})
}

fn ask(w: &World, ability: Value) -> TryAbility {
    let values = json!({"health": 4, "power": 1, "abilities": [ability]});
    TryAbility {
        card: Draft {
            id: String::new(),
            card_type_id: w.unit.clone(),
            name: "Imp".into(),
            values: values.as_object().unwrap().clone(),
        },
        ability: "a".into(),
        back: false,
        seed: 1,
        answers: vec![],
        anyway: false,
    }
}

fn run(w: &World, ask: TryAbility) -> Result<AbilityTrial, EngineError> {
    let state = State::load(&w.p.db().conn()).unwrap();
    try_ability(state, &Registry::default(), ask)
}

/// Every copy of a card a player has in a zone: its values of a field.
fn field(v: &MatchView, name: &str, player: usize, zone: &str, field: &str) -> Vec<i64> {
    let v = serde_json::to_value(v).unwrap();
    let zones = v["zones"].as_array().unwrap().iter();
    zones
        .filter(|z| z["zone"] == zone && z["owner"] == json!(player))
        .flat_map(|z| z["cards"].as_array().unwrap().clone())
        .filter(|c| c["name"] == name)
        .map(|c| c["values"][field].as_i64().unwrap_or_default())
        .collect()
}

#[test]
fn it_runs_an_unsaved_ability_and_asks_for_its_targets() {
    let w = world();
    let ability = json!({"id": "a", "trigger": {"event": "played"},
        "targets": [{"key": "t", "filter": {"owner": "opponent"}}],
        "steps": [step("damage", "t", json!({"amount": 1, "field": "health"}))]});
    let mut q = ask(&w, ability);
    let first = run(&w, q.clone()).unwrap();
    let choice = first.after.choice.as_ref().expect("it asks for a target");
    assert_eq!((choice.player, choice.options.len()), (0, 2));
    let options = serde_json::to_value(&choice.options).unwrap();
    let fish = options
        .as_array()
        .unwrap()
        .iter()
        .position(|o| o["name"] == "Fish");
    // Nothing but the tried card is in the project or changes in it.
    assert_eq!(State::load(&w.p.db().conn()).unwrap().cards.len(), 2);

    q.answers = vec![vec![fish.unwrap()]];
    let done = run(&w, q.clone()).unwrap();
    assert!(done.after.choice.is_none());
    assert_eq!(field(&done.before, "Fish", 1, "field", "health"), [2]);
    assert_eq!(field(&done.after, "Fish", 1, "field", "health"), [1]);
    assert!(!done.happened.is_empty());
    let again = run(&w, q.clone()).unwrap();
    assert_eq!(again.after, done.after);
    q.answers = vec![vec![7]];
    assert!(run(&w, q).is_err());
}

#[test]
fn cards_are_put_where_the_ability_looks() {
    let w = world();
    let ability = json!({"id": "a", "trigger": {"event": "activated"}, "cost": {"resources": {w.mana.as_str(): 9}},
        "targets": [{"key": "t", "filter": {"zone": "grave", "owner": "self", "elementId": w.earth}, "chooser": "all"}],
        "steps": [step("move", "t", json!({"to": "hand"}))]});
    let t = run(&w, ask(&w, ability)).unwrap();
    assert_eq!(field(&t.before, "Bear", 0, "grave", "health").len(), 1);
    assert_eq!(field(&t.after, "Bear", 0, "grave", "health").len(), 0);
}

#[test]
fn the_card_an_event_is_about_is_on_the_board() {
    let w = world();
    let ability = json!({"id": "a", "trigger": {"event": "entersZone", "zone": "field", "source": {"who": "opponents", "elementId": w.water}},
        "steps": [step("destroy", "trigger", json!({}))]});
    let t = run(&w, ask(&w, ability)).unwrap();
    assert_eq!(field(&t.before, "Fish", 1, "field", "health").len(), 1);
    assert_eq!(field(&t.after, "Fish", 1, "field", "health").len(), 0);
}

#[test]
fn a_condition_that_is_not_true_is_said_and_can_be_skipped() {
    let w = world();
    let ability = json!({"id": "a", "trigger": {"event": "turnEnds"}, "condition": {"type": "phaseIs", "phase": "end"},
        "steps": [step("modify-value", "this", json!({"field": "power", "amount": 2}))]});
    let mut q = ask(&w, ability);
    let t = run(&w, q.clone()).unwrap();
    assert!(t.blocked.is_some());
    assert_eq!(t.before, t.after);
    q.anyway = true;
    let t = run(&w, q).unwrap();
    assert!(t.blocked.is_none());
    assert_eq!(field(&t.after, "Imp", 0, "field", "power"), [3]);
}

#[test]
fn an_ongoing_ability_is_compared_with_a_board_without_it() {
    let w = world();
    let ability = json!({"id": "a", "trigger": {"event": "ongoing"},
        "targets": [{"key": "t", "filter": {"owner": "self"}, "chooser": "all"}],
        "steps": [step("modify-value", "t", json!({"field": "power", "amount": 5}))]});
    let t = run(&w, ask(&w, ability)).unwrap();
    assert_eq!(field(&t.before, "Imp", 0, "field", "power"), [1]);
    assert_eq!(field(&t.after, "Imp", 0, "field", "power"), [6]);
}

#[test]
fn answers_x_and_you_may_costs_work_and_a_spell_leaves() {
    let w = world();
    let may = json!({"do": "may", "key": "m", "cost": {"resources": {w.mana.as_str(): 2}},
        "steps": [step("modify-value", "t", json!({"field": "power", "amount": {"$x": "ability"}}))]});
    let targets = json!([{"key": "t", "filter": {"owner": "opponent"}, "chooser": "all"}]);
    let ability = json!({"id": "a", "trigger": {"event": "activated"}, "cost": {"x": {"resourceId": w.mana}}, "targets": targets, "steps": [may]});
    let mut q = ask(&w, ability);
    assert!(run(&w, q.clone()).unwrap().after.choice.is_some());
    q.answers = vec![vec![0]];
    let t = run(&w, q).unwrap();
    assert_eq!(field(&t.after, "Fish", 1, "field", "power"), [3]);

    let draw = json!({"id": "a", "trigger": {"event": "played"}, "steps": [{"do": "effect", "effect": "cardforge.draw"}]});
    let mut q = ask(&w, draw);
    q.card.card_type_id = w.spell.clone();
    q.card.values.retain(|k, _| k == "abilities");
    let after_play = State::load(&w.p.db().conn()).unwrap();
    let leaves = after_play
        .card_types
        .iter()
        .any(|(i, t)| i.id == w.spell && t.after_play.is_some());
    let t = run(&w, q).unwrap();
    assert_eq!(
        field(&t.after, "Imp", 0, "field", "power").is_empty(),
        leaves
    );
}

#[test]
fn an_unfinished_ability_says_so() {
    let w = world();
    let e = run(&w, ask(&w, json!({"id": "a"})))
        .unwrap_err()
        .to_string();
    assert!(e.contains("finish the ability"), "{e}");
}

/// Try an ability to its end, answering each choice with as few or as many
/// options as it allows. Says whether anything happened, and whether it asked.
fn to_the_end(
    p: &Project,
    card: &Draft,
    ability: &str,
    most: bool,
) -> Result<(bool, bool), String> {
    let mut q = TryAbility {
        card: card.clone(),
        ability: ability.into(),
        back: false,
        seed: 3,
        answers: vec![],
        anyway: true,
    };
    for _ in 0..40 {
        let state = State::load(&p.db().conn()).unwrap();
        let t = try_ability(state, &Registry::default(), q.clone()).map_err(|e| format!("{e}"))?;
        let Some(c) = &t.after.choice else {
            return Ok((t.before != t.after, !q.answers.is_empty()));
        };
        let n = if most { c.max } else { c.min } as usize;
        q.answers.push((0..n.min(c.options.len())).collect());
    }
    Err("it never ends".into())
}

#[test]
fn every_library_and_demo_ability_can_be_tried() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "All", "").unwrap();
    demo::add(&p).unwrap();
    let state = State::load(&p.db().conn()).unwrap();
    let (unit, ty) = state
        .card_types
        .iter()
        .find(|(i, _)| i.name == "Unit")
        .unwrap();
    let field = ty.fields.iter().find(|f| f.kind == FieldKind::Abilities);
    let field = field.unwrap().id.clone();
    let bear = state.cards.iter().find(|c| c.card_type_id == unit.id);

    let list: Vec<Value> =
        serde_json::from_str(include_str!("../fixtures/ability_library.json")).unwrap();
    let mut drafts: Vec<(Draft, String)> = vec![];
    for a in list {
        let mut values = bear.unwrap().values.clone();
        let id = a["id"].as_str().unwrap().to_string();
        values.insert(field.clone(), json!([a]));
        let card = Draft {
            id: String::new(),
            card_type_id: unit.id.clone(),
            name: format!("Library {id}"),
            values,
        };
        drafts.push((card, id));
    }
    for c in &state.cards {
        for v in c.values.values().filter_map(Value::as_array) {
            for a in v.iter().filter(|a| a["trigger"].is_object()) {
                let card = Draft {
                    id: c.id.clone(),
                    card_type_id: c.card_type_id.clone(),
                    name: c.name.clone(),
                    values: c.values.clone(),
                };
                drafts.push((card, a["id"].as_str().unwrap().into()));
            }
        }
    }
    assert!(drafts.len() > 60, "{}", drafts.len());
    let mut wrong = vec![];
    let mut quiet = vec![];
    for (card, id) in &drafts {
        let tried = to_the_end(&p, card, id, false).and_then(|few| match few {
            (_, true) => to_the_end(&p, card, id, true).map(|most| few.0 || most.0),
            _ => Ok(few.0),
        });
        match tried {
            Err(e) => wrong.push(format!("{} {id}: {e}", card.name)),
            // The demo game has no board, so no card has neighbors.
            Ok(false) if id != "neighbors" => quiet.push(format!("{} {id}", card.name)),
            Ok(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(quiet.is_empty(), "{quiet:#?}");
}
