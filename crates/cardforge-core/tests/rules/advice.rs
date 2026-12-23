//! The ability checker: what it warns about, and what it leaves alone.

use crate::world::World;
use cardforge_core::engine::advice::{check, Draft, Finding, FindingKind, PlaceKind};
use cardforge_core::project::Project;
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, demo};
use serde_json::{json, Value};

fn all(w: &World) -> Vec<Finding> {
    check(State::load(&w.p.db().conn()).unwrap(), None)
}

fn rules(w: &World, change: impl FnOnce(&mut GameRules)) {
    let mut r = setup::snapshot(w.p.db()).unwrap().rules;
    change(&mut r);
    setup::save_rules(&w.p, &r).unwrap();
}

fn draw() -> Value {
    json!({"do": "effect", "effect": "cardforge.draw", "params": {"count": 1}})
}

fn ability(name: &str, trigger: Value, more: Value) -> Value {
    let mut a = json!({"id": name, "name": name, "trigger": trigger, "steps": [draw()]});
    let more = more.as_object().unwrap().clone();
    a.as_object_mut().unwrap().extend(more);
    a
}

fn unit(w: &World, name: &str, abilities: Vec<Value>) -> String {
    let words: Vec<_> = abilities
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    let text = format!("{}.", words.join(", "));
    w.card(
        &w.unit,
        name,
        json!({"health": 1, "element": w.fire, "rules": text, "abilities": abilities}),
    )
}

/// (kind, ability, words of the message)
fn expect(found: &[Finding], want: &[(FindingKind, &str, &str)]) {
    let got: Vec<_> = found
        .iter()
        .map(|f| (f.kind, f.ability.as_str(), f.message.as_str()))
        .collect();
    for (kind, name, words) in want {
        assert!(
            got.iter()
                .any(|(k, n, m)| k == kind && n == name && m.contains(words)),
            "no {kind:?} for {name:?} with {words:?} in {got:#?}"
        );
    }
    assert_eq!(got.len(), want.len(), "{got:#?}");
}

#[test]
fn the_demo_games_have_nothing_to_warn_about() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(dir.path(), "Demo", "").unwrap();
    demo::add(&p).unwrap();
    let found = check(State::load(&p.db().conn()).unwrap(), None);
    assert_eq!(found, vec![]);
}

#[test]
fn triggers_that_can_never_happen() {
    use FindingKind::Never;
    let w = World::new();
    rules(&w, |r| r.face_down.enabled = false);
    let water = json!({"who": "this", "elementId": w.water});
    unit(
        &w,
        "Imp",
        vec![
            ability(
                "wet",
                json!({"event": "played", "source": water}),
                json!({}),
            ),
            ability(
                "earth",
                json!({"event": "destroyed", "source": {"who": "any", "elementId": w.earth}}),
                json!({}),
            ),
            ability(
                "goblin",
                json!({"event": "played", "source": {"who": "mine", "tag": "Goblin"}}),
                json!({}),
            ),
            ability("shop", json!({"event": "attacks"}), json!({})),
            ability("hurts", json!({"event": "dealsDamage"}), json!({})),
            ability(
                "charge",
                json!({"event": "counterChanged", "name": "Charge", "source": {"who": "any"}}),
                json!({}),
            ),
            ability("flip", json!({"event": "flipped"}), json!({})),
            ability(
                "ally",
                json!({"event": "turnStarts", "whose": "ally"}),
                json!({}),
            ),
            ability("up", json!({"event": "turnedFaceUp"}), json!({})),
            ability(
                "fine",
                json!({"event": "played", "source": {"who": "any", "elementId": w.fire}}),
                json!({}),
            ),
        ],
    );
    expect(
        &all(&w),
        &[
            (Never, "wet", "doesn't have the element Water"),
            (Never, "earth", "no card in this game is Earth"),
            (Never, "goblin", "no card in this game is “Goblin”"),
            (Never, "shop", "marked as an attack"),
            (Never, "hurts", "nothing in this game deals damage"),
            (Never, "charge", "puts “Charge” counters"),
            (Never, "flip", "flips a card"),
            (Never, "ally", "no teams"),
            (Never, "up", "face down"),
        ],
    );
}

#[test]
fn conditions_costs_and_branches_that_are_never_true() {
    use FindingKind::Never;
    let w = World::new();
    let on = |c: Value| json!({"condition": c});
    let start = json!({"event": "turnStarts", "whose": "self"});
    let theirs = json!({"type": "turnOf", "owner": "opponent"});
    let phase = |p: &str| json!({"type": "phaseIs", "phase": p});
    unit(
        &w,
        "Imp",
        vec![
            ability("theirs", start.clone(), on(theirs.clone())),
            ability(
                "both",
                json!({"event": "played"}),
                on(json!({"type": "all", "conditions": [phase("main"), phase("end")]})),
            ),
            ability(
                "not",
                json!({"event": "phaseStarts", "phase": "end"}),
                on(json!({"type": "not", "condition": phase("end")})),
            ),
            ability(
                "water",
                json!({"event": "played"}),
                on(json!({"type": "any", "conditions": [
                    {"type": "hasElement", "elementId": w.water},
                    {"type": "cardCount", "zone": "field", "elementId": w.earth, "count": 1}
                ]})),
            ),
            ability(
                "branch",
                start.clone(),
                json!({"steps": [{"do": "if", "condition": theirs, "then": [draw()], "else": [draw()]}]}),
            ),
            // No Earth card is there, so "at most 0" always holds.
            ability(
                "fine",
                json!({"event": "played"}),
                on(json!({"type": "all", "conditions": [
                    {"type": "cardCount", "zone": "field", "elementId": w.earth, "comparison": "atMost", "count": 0},
                    {"type": "any", "conditions": [{"type": "hasElement", "elementId": w.water}, phase("main")]}
                ]})),
            ),
            ability(
                "later",
                start,
                json!({"steps": [{"do": "later", "when": {"event": "turnStarts", "whose": "opponent"}, "steps": [draw()]}]}),
            ),
        ],
    );
    expect(
        &all(&w),
        &[
            (Never, "theirs", "your own turn"),
            (Never, "both", "can't both be true"),
            (Never, "not", "always the case"),
            (Never, "water", "doesn't have the element Water"),
            (Never, "branch", "Part of this never happens"),
        ],
    );
}

#[test]
fn targets_nothing_matches() {
    use FindingKind::NoTarget;
    let w = World::new();
    let hit = |name: &str, filter: Value| {
        ability(
            name,
            json!({"event": "played"}),
            json!({
                "targets": [{"key": "t", "filter": filter}],
                "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "t"}]
            }),
        )
    };
    unit(
        &w,
        "Imp",
        vec![
            hit("earth", json!({"elementId": w.earth})),
            hit("spell", json!({"cardTypeId": w.spell})),
            hit("ally", json!({"owner": "ally"})),
            hit(
                "inner",
                json!({"condition": {"type": "hasTag", "subject": "candidate", "tag": "Boss"}}),
            ),
            hit(
                "fine",
                json!({"elementId": w.fire, "owner": "opponent", "field": {"field": "health", "comparison": "atMost", "value": 3}}),
            ),
        ],
    );
    expect(
        &all(&w),
        &[
            (NoTarget, "earth", "no card in this game is Earth"),
            (NoTarget, "spell", "no card in this game is Spell"),
            (NoTarget, "ally", "no teams"),
            (NoTarget, "inner", "doesn't have the tag “Boss”"),
        ],
    );
}

fn counter(target: &str) -> Value {
    json!({"do": "effect", "effect": "cardforge.counter", "target": target, "params": {"name": "charge", "amount": 1}})
}

#[test]
fn abilities_that_set_each_other_off_forever() {
    use FindingKind::Loop;
    let w = World::new();
    let charged =
        |who: &str| json!({"event": "counterChanged", "name": "Charge", "source": {"who": who}});
    let mana = |n: i64| json!({"do": "effect", "effect": "cardforge.modify-resource", "params": {"resource": w.mana, "amount": n}});
    unit(
        &w,
        "Coil",
        vec![
            ability("self", charged("this"), json!({"steps": [counter("this")]})),
            ability(
                "limited",
                charged("this"),
                json!({"steps": [counter("this")], "limit": {"per": "turn"}}),
            ),
            ability(
                "maybe",
                charged("this"),
                json!({"steps": [{"do": "may", "key": "m", "steps": [counter("this")]}]}),
            ),
            ability(
                "till",
                charged("this"),
                json!({"steps": [counter("this")], "condition": {"type": "counters", "name": "charge", "comparison": "atMost", "count": 3}}),
            ),
            ability(
                "lose",
                json!({"event": "resourceChanged", "resourceId": w.mana}),
                json!({"steps": [mana(-1)]}),
            ),
            ability(
                "again",
                json!({"event": "turnStarts", "whose": "self"}),
                json!({"steps": [{"do": "effect", "effect": "cardforge.extra-turn"}]}),
            ),
        ],
    );
    let found = all(&w);
    expect(
        &found,
        &[
            (Loop, "self", "set it off again"),
            (Loop, "again", "extra turn"),
        ],
    );
    assert!(
        found[1].message.contains("200 abilities") || found[0].message.contains("200 abilities")
    );

    // Two cards, each harmless alone.
    let w = World::new();
    let pump = json!({"do": "effect", "effect": "cardforge.modify-value", "target": "t", "params": {"field": "power", "amount": 1}});
    let any = json!([{"key": "t", "filter": {"cardTypeId": w.unit}}]);
    unit(
        &w,
        "Left",
        vec![ability(
            "spark",
            charged("any"),
            json!({"steps": [pump], "targets": any}),
        )],
    );
    unit(
        &w,
        "Right",
        vec![ability(
            "glow",
            json!({"event": "valueChanged", "field": "power", "source": {"who": "any"}}),
            json!({"steps": [counter("t")], "targets": any}),
        )],
    );
    expect(
        &all(&w),
        &[
            (Loop, "spark", "“glow” of Right"),
            (Loop, "glow", "“spark” of Left"),
        ],
    );
}

/// The engine agrees: a match of the loop runs into the limit.
#[test]
fn a_loop_it_finds_is_one_in_a_match() {
    use crate::world::{fetch, notes};
    use cardforge_core::engine::Command;
    let w = World::new();
    let grow = json!({"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "power", "amount": 1}});
    let id = w.card(&w.unit, "Coil", json!({"health": 1, "power": 1, "rules": "Grows.", "abilities": [
        ability("start", json!({"event": "played"}), json!({"steps": [grow]})),
        ability("on", json!({"event": "valueChanged", "field": "power"}), json!({"steps": [grow]})),
    ]}));
    expect(&all(&w), &[(FindingKind::Loop, "on", "forever")]);
    let mut g = w.game(&[(&id, 5)], &[(&id, 5)]);
    let i = fetch(&mut g, 0, &id, "hand");
    g.apply(0, Command::play(i, None))
    .unwrap();
    assert!(notes(&g)
        .iter()
        .any(|n| n.contains("keep triggering each other")));
}

#[test]
fn a_text_with_other_numbers_than_the_card() {
    use FindingKind::Text;
    let w = World::new();
    let gain = |n: i64, text: &str| {
        let step = json!({"do": "effect", "effect": "cardforge.modify-resource", "params": {"resource": w.life, "amount": n}});
        ability(
            "gain",
            json!({"event": "played"}),
            json!({"steps": [step], "text": text}),
        )
    };
    let card = |name: &str, rules: Value, a: Value| {
        w.card(
            &w.unit,
            name,
            json!({"health": 4, "rules": rules, "abilities": [a]}),
        )
    };
    card("Wrong", json!("Gain **3** life."), gain(2, ""));
    card("Right", json!("Gain two life. (Health 4)"), gain(2, ""));
    card("Wordy", json!("Gains some life."), gain(2, ""));
    card("Own", json!("Gain 2 life."), gain(2, "Gain 5 life."));
    card("Silent", json!(null), gain(2, ""));
    w.card(
        &w.unit,
        "Follows",
        json!({"health": 4, "$autoText": {"field": "rules"}, "abilities": [gain(2, "")]}),
    );
    let found = all(&w);
    expect(
        &found,
        &[
            (Text, "", "The text says 3, but what happens uses 2."),
            (Text, "gain", "The text says 5, but what happens uses 2."),
            (Text, "", "doesn't say anything"),
        ],
    );
    let names: Vec<_> = found.iter().map(|f| f.place.name.as_str()).collect();
    assert_eq!(names, ["Own", "Silent", "Wrong"]);
}

#[test]
fn a_draft_is_read_instead_of_the_saved_card() {
    let w = World::new();
    let bad = ability(
        "wet",
        json!({"event": "played", "source": {"who": "this", "elementId": w.water}}),
        json!({}),
    );
    let id = unit(&w, "Imp", vec![bad.clone()]);
    unit(&w, "Other", vec![bad.clone()]);
    let draft = |id: &str, element: &str| {
        let values = json!({"health": 1, "element": element, "rules": "Wet.", "abilities": [bad]});
        let d = Draft {
            id: id.into(),
            card_type_id: w.unit.clone(),
            name: "Imp".into(),
            values: values.as_object().unwrap().clone(),
        };
        check(State::load(&w.p.db().conn()).unwrap(), Some(d))
    };
    assert_eq!(draft(&id, &w.water), vec![]);
    let found = draft(&id, &w.fire);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].place.kind, found[0].place.id.as_str()),
        (PlaceKind::Card, id.as_str())
    );
    assert_eq!(draft("", &w.fire).len(), 1);
    // Rules that can't run a match yet say nothing.
    rules(&w, |r| r.zones.retain(|z| z.role != ZoneRole::Deck));
    assert_eq!(all(&w), vec![]);
}
