#![allow(dead_code)]
//! Core card game mechanics added for games that mix styles: protection,
//! looking at and searching zones, playing from other zones, replacement
//! effects and more. Builds a small test game through the same validation
//! the editor uses.

use cardforge_core::engine::*;
use cardforge_core::project::Project;
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};

use std::sync::Arc;

struct World {
    _dir: tempfile::TempDir,
    p: Project,
    mana: String,
    life: String,
    fire: String,
    water: String,
    earth: String,
    pay: String,
    cheaper: String,
    unit: String,
    spell: String,
}

fn item(p: &Project, kind: SetupKind, name: &str, data: Value) -> String {
    setup::save_item(
        p,
        kind,
        ItemInput {
            id: None,
            name: name.into(),
            data,
        },
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
    .id
}

fn unit_fields() -> Value {
    json!([
        {"id": "cost", "label": "Cost", "kind": "cost"},
        {"id": "health", "label": "Health", "kind": "number"},
        {"id": "power", "label": "Power", "kind": "number"},
        {"id": "level", "label": "Level", "kind": "number"},
        {"id": "element", "label": "Element", "kind": "element"},
        {"id": "kw", "label": "Keywords", "kind": "keywords"},
        {"id": "rules", "label": "Rules", "kind": "longText"},
        {"id": "ecost", "label": "Element cost", "kind": "elementCost"},
        {"id": "abilities", "label": "Abilities", "kind": "abilities"}
    ])
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Mechanics", "").unwrap();
        let rules: GameRules = serde_json::from_value(json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"}
            ],
            "phases": [{"id": "main", "name": "Main"}, {"id": "end", "name": "End"}],
            "setup": {"startingHand": 0},
            "stateChecks": [{"field": "health", "atOrBelow": 0, "moveTo": "grave"}]
        }))
        .unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let mana = item(
            &p,
            SetupKind::Resource,
            "Mana",
            json!({"color": "#3366ff", "startingValue": 10}),
        );
        let life = item(
            &p,
            SetupKind::Resource,
            "Life",
            json!({"color": "#ff3333", "startingValue": 20}),
        );
        let fire = item(&p, SetupKind::Element, "Fire", json!({"color": "#ff0000"}));
        let water = item(
            &p,
            SetupKind::Element,
            "Water",
            json!({"color": "#0000ff", "pool": {"emptyAtPhase": "main"}}),
        );
        let earth = item(
            &p,
            SetupKind::Element,
            "Earth",
            json!({"color": "#996633", "backingResourceId": mana}),
        );
        let pay = item(
            &p,
            SetupKind::Requirement,
            "Pay its cost",
            json!({"condition": {"type": "resourceCost", "resourceId": mana, "amount": null}}),
        );
        let cheaper = item(
            &p,
            SetupKind::Keyword,
            "Cheaper",
            json!({
                "parameters": [{"key": "amount", "label": "Amount", "kind": "number", "default": 1, "min": 0}],
                "behavior": [{
                    "id": "cheaper",
                    "trigger": {"event": "ongoing", "zone": "hand"},
                    "steps": [{"do": "effect", "effect": "cardforge.modify-cost", "params": {"amount": {"$param": "amount"}, "resource": mana}}]
                }]
            }),
        );
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({"fields": unit_fields(), "requirementIds": [pay], "restrictions": {"playZones": ["field"]}, "playFace": "choice"}),
        );
        let spell = item(
            &p,
            SetupKind::CardType,
            "Spell",
            json!({"fields": unit_fields(), "requirementIds": [pay], "restrictions": {"playZones": ["field"]}, "afterPlay": "grave"}),
        );
        World {
            _dir: dir,
            p,
            mana,
            life,
            fire,
            water,
            earth,
            pay,
            cheaper,
            unit,
            spell,
        }
    }

    fn card(&self, ty: &str, name: &str, values: Value) -> String {
        let values = values.as_object().cloned().unwrap_or_default();
        cards::save(
            &self.p,
            CardInput::values_only(None, ty.to_string(), name.into(), values),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .id
    }

    fn def(&self) -> Arc<GameDef> {
        let state = State::load(&self.p.db().conn()).unwrap();
        Arc::new(GameDef::from_state(&state).unwrap())
    }

    fn game(&self, a: &[(&str, usize)], b: &[(&str, usize)]) -> Game {
        let list = |d: &[(&str, usize)]| {
            d.iter()
                .flat_map(|(c, n)| vec![c.to_string(); *n])
                .collect::<Vec<_>>()
        };
        Game::new(
            self.def(),
            MatchSetup {
                board: None,
                format: None,
                secondary: vec![],
                seed: 3,
                decks: vec![list(a), list(b)],
                first_player: Some(0),
                developer_mode: true,
                seats: vec![],
                always_ask: false,
                leaders: vec![],
                background: Default::default(),
            },
        )
        .unwrap()
    }
}

fn zone<'a>(g: &'a Game, id: &str, owner: usize) -> &'a ZoneState {
    g.state()
        .zones
        .iter()
        .find(|z| z.zone_id == id && z.owner == Some(owner))
        .unwrap()
}

/// Move a copy of a card from the player's deck to a zone (developer command).
fn fetch(g: &mut Game, p: usize, card: &str, to: &str) -> InstanceId {
    let id = *zone(g, "deck", p)
        .cards
        .iter()
        .find(|i| g.state().instances[i].card_id == card)
        .expect("card in deck");
    g.apply(
        p,
        Command::MoveCard {
            instance: id,
            zone: to.into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    id
}

fn num(g: &Game, id: InstanceId, field: &str) -> i64 {
    values::number_value(g.def(), &g.state().instances[&id], field).unwrap()
}

fn res(g: &Game, p: usize, r: &str) -> i64 {
    g.state().players[p].resources[r]
}

fn pool(g: &Game, p: usize, e: &str) -> i64 {
    g.state().players[p].pools[e]
}

fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

fn notes(g: &Game) -> Vec<String> {
    g.state()
        .log
        .iter()
        .filter_map(|e| {
            if let Event::Note { text } = &e.event {
                Some(text.clone())
            } else {
                None
            }
        })
        .collect()
}

fn ability_card(w: &World, ty: &str, name: &str, values: Value, abilities: Value) -> String {
    let mut v = values.as_object().cloned().unwrap_or_default();
    v.insert("abilities".into(), abilities);
    w.card(ty, name, Value::Object(v))
}

fn protect(kind: &str, extra: Value) -> Value {
    let mut params = json!({"protection": kind});
    for (k, v) in extra.as_object().unwrap() {
        params[k] = v.clone();
    }
    json!([{"id": "shield", "name": "Shield", "trigger": {"event": "ongoing"},
        "steps": [{"do": "effect", "effect": "cardforge.protect", "params": params}]}])
}

#[test]
fn untargetable_cards_cannot_be_chosen_by_opponents() {
    let w = World::new();
    let zap = zap(&w, 3);
    let ghost = ability_card(
        &w,
        &w.unit,
        "Ghost",
        json!({"health": 2}),
        protect("untargetable", json!({})),
    );
    let mut g = w.game(&[(&zap, 2)], &[(&ghost, 1), (&zap, 1)]);
    let gh = fetch(&mut g, 1, &ghost, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    // No enemy unit can be targeted, so nothing is chosen and the ghost lives.
    assert!(g.view(Viewer::Player(0)).unwrap().choice.is_none());
    assert_eq!(num(&g, gh, "health"), 2);
    // Its own controller may still target it.
    let own = fetch(&mut g, 1, &zap, "hand");
    let _ = own;
    let mine = w.card(
        &w.spell,
        "Self zap",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "z", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "field": "health"}, "target": "v"}]
        }]}),
    );
    let mut g = w.game(&[(&zap, 1)], &[(&ghost, 1), (&mine, 1)]);
    let gh = fetch(&mut g, 1, &ghost, "field");
    let m = fetch(&mut g, 1, &mine, "hand");
    g.apply(1, Command::play(m, None)).unwrap();
    assert_eq!(num(&g, gh, "health"), 1);
}

#[test]
fn all_that_match_still_reaches_untargetable_cards() {
    let w = World::new();
    let quake = w.card(
        &w.spell,
        "Quake",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "q", "trigger": {"event": "played"},
            "targets": [{"key": "all", "chooser": "all", "count": {"min": 0, "max": 20}, "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "field": "health"}, "target": "all"}]
        }]}),
    );
    let ghost = ability_card(
        &w,
        &w.unit,
        "Ghost",
        json!({"health": 2}),
        protect("untargetable", json!({})),
    );
    let mut g = w.game(&[(&quake, 1)], &[(&ghost, 1)]);
    let gh = fetch(&mut g, 1, &ghost, "field");
    let q = fetch(&mut g, 0, &quake, "hand");
    g.apply(0, Command::play(q, None)).unwrap();
    assert_eq!(num(&g, gh, "health"), 1);
}

#[test]
fn indestructible_cards_survive_destroy_and_state_checks() {
    let w = World::new();
    let doom = w.card(
        &w.spell,
        "Doom",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "d", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "v"}]
        }]}),
    );
    let zap = zap(&w, 5);
    let wall = ability_card(
        &w,
        &w.unit,
        "Wall",
        json!({"health": 2}),
        protect("indestructible", json!({"from": "anyone"})),
    );
    let mut g = w.game(&[(&doom, 1), (&zap, 1)], &[(&wall, 1)]);
    let wl = fetch(&mut g, 1, &wall, "field");
    let d = fetch(&mut g, 0, &doom, "hand");
    g.apply(0, Command::play(d, None)).unwrap();
    assert_eq!(zone_of(&g, wl), "field");
    assert!(notes(&g).iter().any(|n| n == "Wall can't be destroyed."));
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, wl, "health"), -3, "damage stays");
    assert_eq!(
        zone_of(&g, wl),
        "field",
        "the state check does not destroy it"
    );
}

#[test]
fn damage_is_reduced_or_stopped_by_a_shield() {
    let w = World::new();
    let zap = zap(&w, 3);
    let armored = ability_card(
        &w,
        &w.unit,
        "Armored",
        json!({"health": 5}),
        protect("preventDamage", json!({"amount": 1})),
    );
    let mut g = w.game(&[(&zap, 3)], &[(&armored, 1)]);
    let a = fetch(&mut g, 1, &armored, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, a, "health"), 3, "each hit is 1 lower");

    // A shield from an effect stops the next 4 damage and is then used up.
    let ward = w.card(
        &w.spell,
        "Ward",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "w", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.protect", "params": {"protection": "preventDamage", "amount": 4, "shield": true, "from": "anyone"}, "target": "v"}]
        }]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 9}));
    let mut g = w.game(&[(&zap, 3)], &[(&grunt, 1), (&ward, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    let wd = fetch(&mut g, 1, &ward, "hand");
    g.apply(1, Command::play(wd, None)).unwrap();
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, gr, "health"), 9, "3 of the shield's 4 used");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, gr, "health"), 7, "1 left, then it is gone");
    assert!(g.state().instances[&gr].modifiers.is_empty());
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, gr, "health"), 4);
}
fn zap(w: &World, amount: i64) -> String {
    w.card(
        &w.spell,
        "Zap",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "zap",
            "name": "Zap",
            "trigger": {"event": "played"},
            "targets": [{"key": "victim", "filter": {"owner": "opponent", "cardTypeId": w.unit}, "prompt": "Pick a unit to zap"}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": amount, "field": "health"}, "target": "victim"}]
        }]}),
    )
}

fn choice_names(g: &Game, p: usize) -> Vec<Option<String>> {
    g.view(Viewer::Player(p))
        .unwrap()
        .choice
        .map(|c| {
            c.options
                .into_iter()
                .map(|o| match o {
                    view::OptionView::Card { name, .. } => name,
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn searching_a_deck_lets_only_the_chooser_see_it() {
    let w = World::new();
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let tutor = w.card(
        &w.spell,
        "Tutor",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "t", "trigger": {"event": "played"},
            "targets": [{"key": "found", "see": true, "filter": {"zone": "deck", "owner": "self", "cardTypeId": w.unit}}],
            "steps": [
                {"do": "effect", "effect": "cardforge.move", "params": {"to": "hand"}, "target": "found"},
                {"do": "effect", "effect": "cardforge.shuffle", "params": {"zone": "deck"}}
            ]
        }]}),
    );
    let mut g = w.game(
        &[(&tutor, 1), (&grunt, 2), (&zap(&w, 1), 2)],
        &[(&grunt, 1)],
    );
    let t = fetch(&mut g, 0, &tutor, "hand");
    g.apply(0, Command::play(t, None)).unwrap();
    let names = choice_names(&g, 0);
    assert_eq!(
        names,
        vec![Some("Grunt".to_string()); 2],
        "only units, named"
    );
    assert!(g
        .view(Viewer::Player(1))
        .unwrap()
        .choice
        .unwrap()
        .options
        .is_empty());
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert_eq!(zone(&g, "hand", 0).cards.len(), 1);
    assert_eq!(zone(&g, "deck", 0).cards.len(), 3);
}

#[test]
fn look_at_the_top_cards_take_one_and_put_the_rest_on_the_bottom() {
    let w = World::new();
    let a = w.card(&w.unit, "A", json!({"health": 1}));
    let seer = w.card(
        &w.spell,
        "Seer",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "s", "trigger": {"event": "played"},
            "targets": [
                {"key": "pick", "see": true, "count": {"min": 1, "max": 1}, "filter": {"zone": "deck", "owner": "self", "top": 3}},
                {"key": "rest", "chooser": "all", "count": {"min": 0, "max": 20}, "filter": {"zone": "deck", "owner": "self", "top": 3, "exclude": ["pick"]}}
            ],
            "steps": [
                {"do": "effect", "effect": "cardforge.move", "params": {"to": "hand"}, "target": "pick"},
                {"do": "effect", "effect": "cardforge.move", "params": {"to": "deck", "position": "bottom"}, "target": "rest"}
            ]
        }]}),
    );
    let mut g = w.game(&[(&seer, 1), (&a, 6)], &[(&a, 1)]);
    let s = fetch(&mut g, 0, &seer, "hand");
    let top3: Vec<InstanceId> = zone(&g, "deck", 0).cards[..3].to_vec();
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(choice_names(&g, 0).len(), 3, "only the top 3 are offered");
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    let deck = &zone(&g, "deck", 0).cards;
    assert_eq!(deck.len(), 5);
    assert!(zone(&g, "hand", 0).cards.contains(&top3[1]));
    assert_eq!(
        &deck[3..],
        &[top3[0], top3[2]],
        "the rest went to the bottom"
    );
}

#[test]
fn milling_and_revealing() {
    let w = World::new();
    let a = w.card(&w.unit, "A", json!({"health": 1}));
    let mill = w.card(
        &w.spell,
        "Mill",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "m", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.mill", "params": {"count": 2}, "target": "opponent"}]
        }]}),
    );
    let peek = w.card(
        &w.spell,
        "Peek",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "p", "trigger": {"event": "played"},
            "targets": [{"key": "top", "chooser": "all", "count": {"min": 0, "max": 1}, "filter": {"zone": "deck", "owner": "self", "top": 1}}],
            "steps": [{"do": "effect", "effect": "cardforge.reveal", "target": "top"}]
        }]}),
    );
    let mut g = w.game(&[(&mill, 1), (&peek, 1), (&a, 2)], &[(&a, 5)]);
    let m = fetch(&mut g, 0, &mill, "hand");
    g.apply(0, Command::play(m, None)).unwrap();
    assert_eq!(zone(&g, "deck", 1).cards.len(), 3);
    assert_eq!(zone(&g, "grave", 1).cards.len(), 2);
    let p = fetch(&mut g, 0, &peek, "hand");
    g.apply(0, Command::play(p, None)).unwrap();
    let theirs = g.view(Viewer::Player(1)).unwrap();
    assert!(
        theirs.log.iter().any(|l| l.text == "Player 1 revealed A."),
        "{:?}",
        theirs.log.iter().map(|l| &l.text).collect::<Vec<_>>()
    );
}

#[test]
fn search_settings_are_validated() {
    let w = World::new();
    let bad = |targets: Value| {
        cards::save(
            &w.p,
            CardInput::values_only(
                None,
                w.spell.clone(),
                "Bad".into(),
                json!({"abilities": [{"id": "b", "trigger": {"event": "played"}, "targets": targets,
                    "steps": [{"do": "effect", "effect": "cardforge.reveal", "target": "x"}]}]})
                .as_object()
                .cloned()
                .unwrap(),
            ),
        )
        .unwrap_err()
        .to_string()
    };
    assert!(bad(json!([{"key": "x", "filter": {"exclude": ["nope"]}}]))
        .contains("not an earlier target group"));
    assert!(bad(json!([{"key": "x", "filter": {"top": 0}}])).contains("1 to 100"));
    assert!(bad(json!([{"key": "x", "chooser": "all", "see": true}]))
        .contains("only a player who chooses"));
}

#[test]
fn cards_can_be_played_from_the_discard_pile() {
    let w = World::new();
    // A keyword-like ongoing ability: while in the grave, this card can be
    // played from there, and then goes to the bottom of the deck.
    let echo = w.card(
        &w.spell,
        "Echo",
        json!({"cost": {&w.mana: 2}, "abilities": [
            {"id": "again", "trigger": {"event": "ongoing", "zone": "grave"},
             "steps": [{"do": "effect", "effect": "cardforge.playable", "params": {"afterPlay": "deck"}}]},
            {"id": "hit", "trigger": {"event": "played"},
             "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "resource": w.life}, "target": "opponent"}]}
        ]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let mut g = w.game(&[(&echo, 1), (&grunt, 1)], &[(&grunt, 1)]);
    let e = fetch(&mut g, 0, &echo, "hand");
    g.apply(0, Command::play(e, None)).unwrap();
    assert_eq!(zone_of(&g, e), "grave");
    assert_eq!(res(&g, 1, &w.life), 19);
    let view = g.view(Viewer::Player(0)).unwrap();
    assert!(
        view.actions.unwrap().play.iter().any(|p| p.instance == e),
        "offered from the grave"
    );
    g.apply(0, Command::play(e, None)).unwrap();
    assert_eq!(res(&g, 1, &w.life), 18);
    assert_eq!(zone_of(&g, e), "deck", "goes where the ability says");
    assert_eq!(res(&g, 0, &w.mana), 6, "paid both times");

    // A card without permission can't be played from the grave.
    let gr = fetch(&mut g, 0, &grunt, "grave");
    let err = g.apply(0, Command::play(gr, None)).unwrap_err().to_string();
    assert!(err.contains("only cards in your"), "{err}");
    // The opponent can't play your card from your grave.
    let mut g = w.game(&[(&echo, 1)], &[(&grunt, 1)]);
    let e = fetch(&mut g, 0, &echo, "grave");
    assert!(g.apply(1, Command::play(e, None)).is_err());
}

#[test]
fn an_effect_lets_a_card_be_played_from_the_grave_this_turn() {
    let w = World::new();
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1, "cost": {&w.mana: 1}}));
    let recall = w.card(
        &w.spell,
        "Recall",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "r", "trigger": {"event": "played"},
            "targets": [{"key": "u", "filter": {"zone": "grave", "owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.playable", "params": {"duration": {"type": "endOfTurn"}}, "target": "u"}]
        }]}),
    );
    let mut g = w.game(&[(&grunt, 1), (&recall, 1)], &[(&grunt, 1)]);
    let gr = fetch(&mut g, 0, &grunt, "grave");
    let r = fetch(&mut g, 0, &recall, "hand");
    g.apply(0, Command::play(r, None)).unwrap();
    g.apply(0, Command::play(gr, None)).unwrap();
    assert_eq!(zone_of(&g, gr), "field");
}

#[test]
fn replacement_sends_a_destroyed_card_elsewhere_or_keeps_it() {
    let w = World::new();
    let zap = zap(&w, 5);
    let ghost = ability_card(
        &w,
        &w.unit,
        "Wisp",
        json!({"health": 2}),
        json!([{"id": "r", "trigger": {"event": "ongoing"},
            "steps": [{"do": "effect", "effect": "cardforge.replace", "params": {"when": "destroyed", "instead": "deck"}}]}]),
    );
    let mut g = w.game(&[(&zap, 2)], &[(&ghost, 1)]);
    let gh = fetch(&mut g, 1, &ghost, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(zone_of(&g, gh), "deck");
    assert!(notes(&g).iter().any(|n| n == "Wisp went to Deck instead."));

    // Regeneration: a one-time shield that keeps the card in play.
    let troll = w.card(&w.unit, "Troll", json!({"health": 3}));
    let regen = w.card(
        &w.spell,
        "Regrow",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "g", "trigger": {"event": "played"},
            "targets": [{"key": "u", "filter": {"owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.replace", "params": {"once": true}, "target": "u"}]
        }]}),
    );
    let mut g = w.game(&[(&zap, 2)], &[(&troll, 1), (&regen, 1)]);
    let t = fetch(&mut g, 1, &troll, "field");
    let r = fetch(&mut g, 1, &regen, "hand");
    g.apply(1, Command::play(r, None)).unwrap();
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(
        zone_of(&g, t),
        "field",
        "saved by the state check replacement"
    );
    assert_eq!(num(&g, t, "health"), 3, "damage removed");
    assert!(g.state().instances[&t].tapped);
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(zone_of(&g, t), "grave", "used up");
}

#[test]
fn a_card_that_cannot_leave_play_is_checked_once() {
    let w = World::new();
    let zap = zap(&w, 5);
    let replace = |id: &str, params: serde_json::Value| {
        json!({"id": id, "trigger": {"event": "ongoing"},
            "steps": [{"do": "effect", "effect": "cardforge.replace", "params": params}]})
    };
    let stays = replace("s", json!({"when": "destroyed", "instead": "field"}));
    let leaves = replace("l", json!({"when": "destroyed", "instead": "deck"}));
    let saved = replace("r", json!({"when": "destroyed"}));
    let said = |g: &Game, what: &str| notes(g).iter().filter(|n| n.contains(what)).count();
    let hit = |abilities: serde_json::Value, health: i64| {
        let c = ability_card(&w, &w.unit, "Rock", json!({"health": health}), abilities);
        let mut g = w.game(&[(&zap, 3)], &[(&c, 1)]);
        let id = fetch(&mut g, 1, &c, "field");
        let z = fetch(&mut g, 0, &zap, "hand");
        g.apply(0, Command::play(z, None)).unwrap();
        (g, id)
    };

    let (mut g, id) = hit(json!([stays]), 2);
    for _ in 0..2 {
        assert_eq!(zone_of(&g, id), "field");
        assert_eq!(said(&g, "stayed where it was"), 1);
        g.apply(g.state().active_player, Command::EndTurn).unwrap();
    }
    assert_eq!(said(&g, "State checks stopped"), 0);

    // Saved again and again, as its printed Health is already 0.
    let (g, id) = hit(json!([saved]), 0);
    assert_eq!(zone_of(&g, id), "field");
    assert!(said(&g, "was saved") <= 2);
    assert_eq!(said(&g, "State checks stopped"), 0);

    // With a choice between staying and leaving, it is asked once.
    let (mut g, id) = hit(json!([stays, leaves]), 2);
    let c = g.state().choice.clone().expect("a choice");
    let stay = c.labels.iter().position(|l| !l.contains("Deck")).unwrap();
    g.apply(
        1,
        Command::Choose {
            options: vec![stay],
        },
    )
    .unwrap();
    assert!(g.state().choice.is_none());
    assert_eq!(zone_of(&g, id), "field");
}

#[test]
fn counters_change_stats_and_set_off_abilities() {
    let w = World::new();
    // Each "growth" counter gives +1 power; at 3 or more, draw a card.
    let sprout = ability_card(
        &w,
        &w.unit,
        "Sprout",
        json!({"health": 2, "power": 1}),
        json!([
            {"id": "grow", "trigger": {"event": "ongoing"},
             "steps": [{"do": "effect", "effect": "cardforge.modify-value", "params": {"field": "power", "amount": {"$counters": "growth", "of": "this"}}}]},
            {"id": "bloom", "trigger": {"event": "counterChanged", "name": "growth", "added": true},
             "condition": {"type": "counters", "name": "growth", "comparison": "atLeast", "count": 3},
             "steps": [{"do": "effect", "effect": "cardforge.draw"}]}
        ]),
    );
    let feed = w.card(
        &w.spell,
        "Feed",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "f", "trigger": {"event": "played"},
            "targets": [{"key": "u", "filter": {"owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "growth", "amount": 2}, "target": "u"}]
        }]}),
    );
    let mut g = w.game(&[(&sprout, 1), (&feed, 2), (&sprout, 3)], &[(&sprout, 1)]);
    let s = fetch(&mut g, 0, &sprout, "field");
    let f = fetch(&mut g, 0, &feed, "hand");
    g.apply(0, Command::play(f, None)).unwrap();
    assert_eq!(num(&g, s, "power"), 3);
    assert_eq!(
        zone(&g, "hand", 0).cards.len(),
        0,
        "2 counters: no draw yet"
    );
    let f = fetch(&mut g, 0, &feed, "hand");
    g.apply(0, Command::play(f, None)).unwrap();
    assert_eq!(num(&g, s, "power"), 5);
    assert_eq!(
        zone(&g, "hand", 0).cards.len(),
        1,
        "4 counters: drew a card"
    );
}

#[test]
fn use_limits_per_turn_per_game_and_by_name() {
    let w = World::new();
    let pinger = |limit: Value| {
        ability_card(
            &w,
            &w.unit,
            &format!("Pinger {limit}"),
            json!({"health": 3}),
            json!([{"id": "ping", "trigger": {"event": "activated"}, "limit": limit,
                "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "resource": w.life}, "target": "opponent"}]}]),
        )
    };
    let by_name = pinger(json!({"per": "turn", "byName": true}));
    let per_game = pinger(json!({"per": "game", "count": 2}));
    let mut g = w.game(&[(&by_name, 2), (&per_game, 1)], &[(&by_name, 1)]);
    let a = fetch(&mut g, 0, &by_name, "field");
    let b = fetch(&mut g, 0, &by_name, "field");
    let c = fetch(&mut g, 0, &per_game, "field");
    let act = |g: &mut Game, id| {
        g.apply(
            0,
            Command::Activate {
                instance: id,
                ability: "ping".into(),
                payment: vec![],
                pool_payment: Default::default(),
                x: None,
            },
        )
    };
    act(&mut g, a).unwrap();
    let err = act(&mut g, b).unwrap_err().to_string();
    assert!(err.contains("once per turn for all copies"), "{err}");
    act(&mut g, c).unwrap();
    act(&mut g, c).unwrap();
    assert!(act(&mut g, c).is_err());
    // Next turn of player 1: the per-turn limit is back, the per-game one is not.
    g.apply(0, Command::EndTurn).unwrap();
    g.apply(1, Command::EndTurn).unwrap();
    act(&mut g, b).unwrap();
    assert!(act(&mut g, c)
        .unwrap_err()
        .to_string()
        .contains("twice per game"));
    assert_eq!(res(&g, 1, &w.life), 16);
}

#[test]
fn element_labels_change_damage() {
    let w = World::new();
    let rock = item(
        &w.p,
        SetupKind::Element,
        "Rock",
        json!({"color": "#777777"}),
    );
    let wave = item(
        &w.p,
        SetupKind::Element,
        "Wave",
        json!({"color": "#2255aa", "relations": {&rock: "Super"}}),
    );
    let mut rules = State::load(&w.p.db().conn()).unwrap().rules;
    rules.element_damage = serde_json::from_value(json!([
        {"label": "super", "change": "multiply", "amount": 200},
        {"label": "super", "change": "add", "amount": 1}
    ]))
    .unwrap();
    setup::save_rules(&w.p, &rules).unwrap();
    let golem = w.card(&w.unit, "Golem", json!({"health": 20, "element": rock}));
    let splash = w.card(
        &w.spell,
        "Splash",
        json!({"cost": {&w.mana: 1}, "element": wave, "abilities": [{
            "id": "s", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 3, "field": "health"}, "target": "v"}]
        }]}),
    );
    let plain = zap(&w, 3);
    let mut g = w.game(&[(&splash, 1), (&plain, 1)], &[(&golem, 1)]);
    let gl = fetch(&mut g, 1, &golem, "field");
    let s = fetch(&mut g, 0, &splash, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(num(&g, gl, "health"), 13, "3 doubled, plus 1");
    assert!(notes(&g).iter().any(|n| n.contains("3 damage became 7")));
    let z = fetch(&mut g, 0, &plain, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, gl, "health"), 10, "no element, no change");
}

#[test]
fn statuses_in_a_group_replace_each_other() {
    let w = World::new();
    let status = |name: &str| {
        item(
            &w.p,
            SetupKind::Keyword,
            name,
            json!({"kind": "passive", "statusGroup": "Condition"}),
        )
    };
    let (asleep, confused) = (status("Asleep"), status("Confused"));
    let other = item(
        &w.p,
        SetupKind::Keyword,
        "Shiny",
        json!({"kind": "passive"}),
    );
    let give = |name: &str, kw: &str| {
        w.card(
            &w.spell,
            name,
            json!({"cost": {&w.mana: 1}, "abilities": [{
                "id": "g", "trigger": {"event": "played"},
                "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
                "steps": [{"do": "effect", "effect": "cardforge.add-keyword", "params": {"keyword": kw}, "target": "v"}]
            }]}),
        )
    };
    let (sleep, confuse, shine) = (
        give("Sleep", &asleep),
        give("Confuse", &confused),
        give("Shine", &other),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 3}));
    let mut g = w.game(&[(&sleep, 1), (&confuse, 1), (&shine, 1)], &[(&grunt, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    for c in [&sleep, &shine, &confuse] {
        let id = fetch(&mut g, 0, c, "hand");
        g.apply(0, Command::play(id, None)).unwrap();
    }
    let i = &g.state().instances[&gr];
    assert!(!values::has_keyword(g.def(), i, &asleep), "replaced");
    assert!(values::has_keyword(g.def(), i, &confused));
    assert!(values::has_keyword(g.def(), i, &other), "other groups stay");
}

#[test]
fn a_card_becomes_a_copy_until_it_moves() {
    let w = World::new();
    let big = w.card(&w.unit, "Giant", json!({"health": 9, "power": 7}));
    let mimic = w.card(
        &w.unit,
        "Mimic",
        json!({"health": 1, "power": 0, "abilities": [{
            "id": "m", "trigger": {"event": "played"},
            "targets": [{"key": "model", "filter": {"cardTypeId": w.unit, "excludeSelf": true}}],
            "steps": [{"do": "effect", "effect": "cardforge.become-copy", "params": {"of": "model"}}]
        }]}),
    );
    let mut g = w.game(&[(&mimic, 1)], &[(&big, 1)]);
    fetch(&mut g, 1, &big, "field");
    let m = fetch(&mut g, 0, &mimic, "hand");
    g.apply(0, Command::play(m, None)).unwrap();
    assert_eq!(g.state().instances[&m].card_id, big);
    assert_eq!(num(&g, m, "power"), 7);
    g.apply(
        0,
        Command::MoveCard {
            instance: m,
            zone: "hand".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(g.state().instances[&m].card_id, mimic, "back to itself");
}

#[test]
fn copying_an_ability_on_the_stack() {
    let w = World::new();
    let mut rules = State::load(&w.p.db().conn()).unwrap().rules;
    rules.turn.responses.enabled = true;
    rules.turn.responses.auto_pass = true;
    setup::save_rules(&w.p, &rules).unwrap();
    let echo_type = item(
        &w.p,
        SetupKind::CardType,
        "Quick",
        json!({"fields": unit_fields(), "speed": "response", "requirementIds": [w.pay], "restrictions": {"playZones": ["field"]}, "afterPlay": "grave"}),
    );
    let twin = w.card(
        &echo_type,
        "Twin",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "t", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.copy-ability"}]
        }]}),
    );
    let burn = w.card(
        &w.spell,
        "Burn",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "b", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 2, "resource": w.life}, "target": "opponent"}]
        }]}),
    );
    let mut g = w.game(&[(&burn, 1)], &[(&twin, 1)]);
    let b = fetch(&mut g, 0, &burn, "hand");
    let t = fetch(&mut g, 1, &twin, "hand");
    g.apply(0, Command::play(b, None)).unwrap();
    g.apply(1, Command::play(t, None)).unwrap();
    for _ in 0..10 {
        if g.state().stack.is_empty() {
            break;
        }
        let p = g.state().priority.as_ref().map(|p| p.player).unwrap_or(0);
        g.apply(p, Command::Pass).unwrap();
    }
    // Player 2's copy hits player 1, then the original hits player 2.
    assert_eq!(res(&g, 0, &w.life), 18);
    assert_eq!(res(&g, 1, &w.life), 18);
    assert!(notes(&g).iter().any(|n| n.ends_with("was copied.")));
}

/// Add an "Extra" zone and a secondary deck rule to the test game.
fn with_secondary(w: &World, extra: Value) -> GameRules {
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    let mut v = serde_json::to_value(&rules).unwrap();
    let zones = v["zones"].as_array_mut().unwrap();
    if !zones.iter().any(|z| z["id"] == "extra") {
        zones.push(json!({"id": "extra", "name": "Extra", "role": "other", "visibility": "owner"}));
    }
    let mut rule = json!({
        "primaryLabel": "Main", "label": "Extra", "zone": "extra",
        "shuffle": false, "required": false, "minSize": 0, "maxSize": 5
    });
    for (k, x) in extra.as_object().unwrap() {
        rule[k] = x.clone();
    }
    v["deck"]["secondary"] = rule;
    rules = serde_json::from_value(v).unwrap();
    setup::save_rules(&w.p, &rules).unwrap()
}

#[test]
fn secondary_decks_start_in_their_zone_and_can_be_played_from_it() {
    let w = World::new();
    with_secondary(&w, json!({"playable": true}));
    let big = w.card(&w.unit, "Big", json!({"cost": {&w.mana: 3}, "health": 5}));
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let mut g = Game::new(
        w.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![vec![big.clone(), big.clone()], vec![]],
            seed: 3,
            decks: vec![vec![grunt.clone(); 3], vec![grunt.clone(); 3]],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(zone(&g, "extra", 0).cards.len(), 2);
    assert_eq!(zone(&g, "extra", 1).cards.len(), 0);
    assert_eq!(
        zone(&g, "deck", 0).cards.len(),
        3,
        "not mixed into the main deck"
    );
    let b = zone(&g, "extra", 0).cards[0];
    let view = g.view(Viewer::Player(0)).unwrap();
    assert!(view.actions.unwrap().play.iter().any(|p| p.instance == b));
    g.apply(0, Command::play(b, None)).unwrap();
    assert_eq!(zone_of(&g, b), "field");
    assert_eq!(res(&g, 0, &w.mana), 7, "paid like any card");

    // Without "playable", only effects take cards out of it.
    with_secondary(&w, json!({}));
    let mut g = Game::new(
        w.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![vec![big.clone()]],
            seed: 3,
            decks: vec![vec![grunt.clone(); 3], vec![grunt.clone(); 3]],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    let b = zone(&g, "extra", 0).cards[0];
    assert!(g.apply(0, Command::play(b, None)).is_err());
}

#[test]
fn secondary_deck_rules_are_checked_and_validated() {
    let w = World::new();
    let big = w.card(&w.spell, "Big", json!({}));
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    with_secondary(
        &w,
        json!({"cardTypeIds": [w.spell], "onlyThere": true, "maxCopies": 1}),
    );
    let state = State::load(&w.p.db().conn()).unwrap();
    let e = |id: &str, count: u32| cardforge_core::decks::DeckEntry {
        card_id: id.into(),
        count,
    };
    use cardforge_core::decks::{check_kind, DeckKind, ProblemKind};
    let r = check_kind(&state, &[e(&big, 1)], None, DeckKind::Secondary);
    assert!(r.valid, "{:?}", r.problems);
    let r = check_kind(
        &state,
        &[e(&big, 2), e(&grunt, 1)],
        None,
        DeckKind::Secondary,
    );
    assert!(r.problems.iter().any(|p| p.kind == ProblemKind::Copies));
    assert!(r.problems.iter().any(|p| p.kind == ProblemKind::Section));
    let r = check_kind(&state, &[e(&big, 7)], None, DeckKind::Secondary);
    assert!(r.problems.iter().any(|p| p.kind == ProblemKind::TooMany));
    // Spells only go in the secondary deck.
    let r = check_kind(&state, &[e(&big, 1), e(&grunt, 1)], None, DeckKind::Primary);
    assert!(r.problems.iter().any(|p| p.kind == ProblemKind::Section));

    // The zone must be the player's own, and not the deck or hand.
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.deck.secondary.as_mut().unwrap().zone = "deck".into();
    assert!(setup::save_rules(&w.p, &rules).is_err());
    rules.deck.secondary.as_mut().unwrap().zone = "nowhere".into();
    assert!(setup::save_rules(&w.p, &rules).is_err());
    rules.deck.secondary.as_mut().unwrap().zone = "extra".into();
    rules.deck.secondary.as_mut().unwrap().label = " ".into();
    assert!(setup::save_rules(&w.p, &rules).is_err());
}

#[test]
fn material_summons_give_up_chosen_cards() {
    let w = World::new();
    // Needs two Units in play as materials, sent to the grave.
    let two = item(
        &w.p,
        SetupKind::Requirement,
        "Two materials",
        json!({"condition": {"type": "materials", "filter": {"cardTypeId": w.unit}, "count": 2}}),
    );
    let fusion_type = item(
        &w.p,
        SetupKind::CardType,
        "Fusion",
        json!({"fields": unit_fields(), "requirementIds": [two], "restrictions": {"playZones": ["field"]}}),
    );
    let fusion = w.card(&fusion_type, "Fusion", json!({"health": 9}));
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let mut g = w.game(&[(&fusion, 1), (&grunt, 4)], &[(&grunt, 1)]);
    let f = fetch(&mut g, 0, &fusion, "hand");
    let a = fetch(&mut g, 0, &grunt, "field");
    // One material is not enough.
    let err = g.apply(0, Command::play(f, None)).unwrap_err().to_string();
    assert!(err.contains("2 materials"), "{err}");
    let b = fetch(&mut g, 0, &grunt, "field");
    let c = fetch(&mut g, 0, &grunt, "field");
    // A chosen pick: exactly the cards given.
    let pick = |m: Vec<InstanceId>| Command::PlayCard {
        instance: f,
        zone: None,
        onto: None,
        payment: vec![],
        pool_payment: Default::default(),
        face_down: false,
        materials: m,
        space: None,
        x: None,
    };
    let err = g.apply(0, pick(vec![a, b, c])).unwrap_err().to_string();
    assert!(err.contains("not needed"), "{err}");
    g.apply(0, pick(vec![a, c])).unwrap();
    assert_eq!(zone_of(&g, f), "field");
    assert_eq!(zone_of(&g, a), "grave");
    assert_eq!(zone_of(&g, c), "grave");
    assert_eq!(zone_of(&g, b), "field", "the card not picked stays");
}

#[test]
fn materials_pick_the_first_matching_cards_and_go_where_the_rule_says() {
    let w = World::new();
    // One Fire card from the hand, shuffled away into the deck (instead of
    // the default, the grave), plus 1 Mana.
    let req = item(
        &w.p,
        SetupKind::Requirement,
        "A Fire card from hand",
        json!({"condition": {"type": "all", "conditions": [
            {"type": "materials", "filter": {"zone": "hand", "elementId": w.fire}, "count": 1, "to": "deck"},
            {"type": "resourceCost", "resourceId": w.mana, "amount": 1}
        ]}}),
    );
    let ty = item(
        &w.p,
        SetupKind::CardType,
        "Ritual",
        json!({"fields": unit_fields(), "requirementIds": [req], "restrictions": {"playZones": ["field"]}}),
    );
    let ritual = w.card(&ty, "Ritual", json!({"health": 3}));
    let ember = w.card(&w.unit, "Ember", json!({"health": 1, "element": w.fire}));
    let drip = w.card(&w.unit, "Drip", json!({"health": 1, "element": w.water}));
    let mut g = w.game(&[(&ritual, 1), (&ember, 1), (&drip, 1)], &[(&drip, 1)]);
    let r = fetch(&mut g, 0, &ritual, "hand");
    let d = fetch(&mut g, 0, &drip, "hand");
    assert!(
        g.apply(0, Command::play(r, None)).is_err(),
        "no Fire card in hand"
    );
    let e = fetch(&mut g, 0, &ember, "hand");
    g.apply(0, Command::play(r, None)).unwrap();
    assert_eq!(zone_of(&g, e), "deck");
    assert_eq!(zone_of(&g, d), "hand");
    assert_eq!(res(&g, 0, &w.mana), 9);

    // "Use materials" is only a summoning requirement.
    let bad = setup::save_item(
        &w.p,
        SetupKind::Keyword,
        ItemInput {
            id: None,
            name: "Bad".into(),
            data: json!({"behavior": [{"id": "x", "trigger": {"event": "played"},
                "condition": {"type": "materials", "filter": {}, "count": 1},
                "steps": [{"do": "effect", "effect": "cardforge.draw", "params": {"count": 1}}]}]}),
        },
    );
    assert!(bad.is_err());
}

#[test]
fn extra_turns_and_extra_phases() {
    let w = World::new();
    let again = w.card(
        &w.spell,
        "Again",
        json!({"abilities": [
            {"id": "t", "trigger": {"event": "played"},
             "steps": [{"do": "effect", "effect": "cardforge.extra-turn", "params": {"count": 1}, "target": "controller"}]}
        ]}),
    );
    let more = w.card(
        &w.spell,
        "More",
        json!({"abilities": [
            {"id": "p", "trigger": {"event": "played"},
             "steps": [{"do": "effect", "effect": "cardforge.extra-phase", "params": {"phase": "main"}}]}
        ]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let mut g = w.game(&[(&again, 1), (&more, 1), (&grunt, 5)], &[(&grunt, 5)]);
    let a = fetch(&mut g, 0, &again, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    let turn = g.state().turn;
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().active_player, 0, "player 1 goes again");
    assert_eq!(g.state().turn, turn + 1);
    assert!(notes(&g).iter().any(|n| n.contains("takes an extra turn")));
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().active_player, 1, "then turns pass on as usual");
    g.apply(1, Command::EndTurn).unwrap();

    // An extra main phase after main, then on to the end phase.
    let m = fetch(&mut g, 0, &more, "hand");
    assert_eq!(g.state().phase, 0);
    g.apply(0, Command::play(m, None)).unwrap();
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(g.state().phase, 0, "the extra main phase");
    assert!(notes(&g).iter().any(|n| n.contains("extra Main phase")));
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(g.state().phase, 1, "back on track: the end phase");
    g.apply(0, Command::NextPhase).unwrap();
    assert_eq!(g.state().active_player, 1);
}

#[test]
fn players_can_order_abilities_that_trigger_together() {
    let w = World::new();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.turn.order_triggers = true;
    setup::save_rules(&w.p, &rules).unwrap();
    let hit = |n: i64| json!({"do": "effect", "effect": "cardforge.damage", "params": {"amount": n, "resource": w.life}, "target": "opponent"});
    let twin = w.card(
        &w.spell,
        "Twin",
        json!({"abilities": [
            {"id": "a", "name": "Small hit", "trigger": {"event": "played"}, "steps": [hit(1)]},
            {"id": "b", "name": "Big hit", "trigger": {"event": "played"}, "steps": [hit(5)]}
        ]}),
    );
    let mut g = w.game(&[(&twin, 2)], &[(&twin, 1)]);
    let t = fetch(&mut g, 0, &twin, "hand");
    g.apply(0, Command::play(t, None)).unwrap();
    let c = g.state().choice.clone().expect("asked for the order");
    assert_eq!(c.player, 0);
    assert_eq!(
        c.labels,
        vec!["Small hit (Twin)".to_string(), "Big hit (Twin)".to_string()]
    );
    // The small hit resolves last: the big one first (20 -> 15 -> 14).
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert!(g.state().choice.is_none(), "one left: nothing more to ask");
    let changes: Vec<i64> = g
        .state()
        .log
        .iter()
        .filter_map(|e| match &e.event {
            Event::ResourceChanged { player: 1, to, .. } => Some(*to),
            _ => None,
        })
        .collect();
    assert_eq!(changes, vec![15, 14]);

    // Off (the default): no question, card order.
    rules.turn.order_triggers = false;
    setup::save_rules(&w.p, &rules).unwrap();
    let mut g = w.game(&[(&twin, 1)], &[(&twin, 1)]);
    let t = fetch(&mut g, 0, &twin, "hand");
    g.apply(0, Command::play(t, None)).unwrap();
    assert!(g.state().choice.is_none());
    assert_eq!(res(&g, 1, &w.life), 14);
}

#[test]
fn you_may_inside_if_and_for_each_is_asked_while_resolving() {
    let w = World::new();
    let hit = |n: i64| json!({"do": "effect", "effect": "cardforge.damage", "params": {"amount": n, "resource": w.life}, "target": "opponent"});
    let draw = json!({"do": "effect", "effect": "cardforge.draw", "params": {"count": 1}, "target": "controller"});
    // Hit for 1; then, if the opponent still has 15+ life, you may draw.
    let pondering = w.card(
        &w.spell,
        "Ponder",
        json!({"abilities": [
            {"id": "a", "name": "Ponder", "trigger": {"event": "played"}, "steps": [
                hit(1),
                {"do": "if", "condition": {"type": "resourceAtLeast", "resourceId": w.life, "amount": 0},
                 "then": [{"do": "may", "key": "more", "prompt": "Draw a card?", "steps": [draw]}]}
            ]}
        ]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let mut g = w.game(&[(&pondering, 1), (&grunt, 5)], &[(&grunt, 5)]);
    let p = fetch(&mut g, 0, &pondering, "hand");
    let hand = zone(&g, "hand", 0).cards.len();
    g.apply(0, Command::play(p, None)).unwrap();
    let c = g.state().choice.clone().expect("asked while resolving");
    assert!(c.prompt.contains("Draw a card?"), "{}", c.prompt);
    assert_eq!(c.labels, vec!["Yes".to_string(), "No".to_string()]);
    assert_eq!(res(&g, 1, &w.life), 20, "nothing happened yet");
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    assert!(g.state().choice.is_none());
    assert_eq!(res(&g, 1, &w.life), 19, "the hit happened once");
    assert_eq!(
        zone(&g, "hand", 0).cards.len(),
        hand,
        "played one, drew one"
    );

    // "Choose one" for each target: one answer per card.
    let pick = w.card(
        &w.spell,
        "Pick",
        json!({"abilities": [
            {"id": "a", "name": "Pick", "trigger": {"event": "played"},
             "targets": [{"key": "units", "kind": "card", "chooser": "all", "filter": {"zone": "field", "excludeSelf": true}}],
             "steps": [{"do": "forEach", "target": "units", "steps": [
                {"do": "chooseOne", "key": "how", "options": [
                    {"label": "Tap it", "steps": [{"do": "effect", "effect": "cardforge.tap", "params": {"mode": "tap"}, "target": "each"}]},
                    {"label": "Leave it", "steps": []}
                ]}
             ]}]}
        ]}),
    );
    let mut g = w.game(&[(&pick, 1), (&grunt, 2)], &[(&grunt, 1)]);
    let a = fetch(&mut g, 0, &grunt, "field");
    let b = fetch(&mut g, 0, &grunt, "field");
    let k = fetch(&mut g, 0, &pick, "hand");
    g.apply(0, Command::play(k, None)).unwrap();
    assert!(g.state().choice.as_ref().unwrap().prompt.contains("Grunt"));
    g.apply(0, Command::Choose { options: vec![0] }).unwrap();
    g.apply(0, Command::Choose { options: vec![1] }).unwrap();
    assert!(g.state().choice.is_none(), "{:?}", g.state().choice);
    let tapped = |id| g.state().instances[&id].tapped;
    assert!(tapped(a) != tapped(b), "one tapped, one left");
}

#[test]
fn abilities_trigger_on_dealing_and_being_dealt_damage() {
    let w = World::new();
    let zap = zap(&w, 2);
    // When dealt damage: its controller's opponent (the attacker's side) loses 1 Life.
    let thorns = ability_card(
        &w,
        &w.unit,
        "Thorns",
        json!({"health": 9}),
        json!([{"id": "t", "trigger": {"event": "damaged"},
               "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 1, "resource": w.life}, "target": "opponent"}]}]),
    );
    // Whenever one of your cards deals damage to a card: gain 1 Mana.
    let fan = ability_card(
        &w,
        &w.unit,
        "Fan",
        json!({"health": 1}),
        json!([{"id": "f", "trigger": {"event": "dealsDamage", "source": {"who": "mine"}, "to": "cards"},
               "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "params": {"amount": 1, "resource": w.mana}, "target": "controller"}]}]),
    );
    let mut g = w.game(&[(&zap, 2), (&fan, 1)], &[(&thorns, 1)]);
    let t = fetch(&mut g, 1, &thorns, "field");
    fetch(&mut g, 0, &fan, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, t, "health"), 7);
    assert_eq!(res(&g, 0, &w.life), 19, "Thorns struck back");
    assert_eq!(
        res(&g, 0, &w.mana),
        10,
        "paid 1 for Zap, got 1 back from Fan"
    );
    assert!(g
        .state()
        .log
        .iter()
        .any(|e| matches!(&e.event, Event::Damaged { amount: 2, .. })));
    let text: Vec<String> = g
        .view(Viewer::Player(0))
        .unwrap()
        .log
        .iter()
        .map(|l| l.text.clone())
        .collect();
    assert!(
        text.iter()
            .any(|t| t.contains("Zap dealt 2 damage to Thorns")),
        "{text:?}"
    );
}

#[test]
fn a_leader_can_set_main_and_secondary_deck_rules() {
    let w = World::new();
    let big = w.card(&w.spell, "Big", json!({}));
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let mut rules = with_secondary(&w, json!({"cardTypeIds": [w.spell], "maxSize": 5}));
    rules.deck.leader =
        Some(serde_json::from_value(json!({"label": "Hero", "leaderStats": true})).unwrap());
    rules.deck.min_size = 0;
    rules.deck.max_size = Some(40);
    setup::save_rules(&w.p, &rules).unwrap();
    // This hero: main decks of exactly 3, secondary decks of Units only,
    // at most 2 cards, and at least 1 Grunt.
    let hero = w.card(
        &w.unit,
        "Hero",
        json!({"health": 5, "$leader": {
            "deckMinSize": 3, "deckMaxSize": 3,
            "secondaryMaxSize": 2,
            "secondaryCardTypeIds": [w.unit],
            "secondaryDeckRules": [{"name": "Grunts", "filter": {"cardTypeId": w.unit}, "min": 1}]
        }}),
    );
    let state = State::load(&w.p.db().conn()).unwrap();
    let e = |id: &str, count: u32| cardforge_core::decks::DeckEntry {
        card_id: id.into(),
        count,
    };
    use cardforge_core::decks::{check_kind, DeckKind, ProblemKind};
    let main = check_kind(&state, &[e(&grunt, 4)], Some(&hero), DeckKind::Primary);
    assert!(
        main.problems.iter().any(|p| p.kind == ProblemKind::TooMany),
        "{:?}",
        main.problems
    );
    let main = check_kind(&state, &[e(&grunt, 3)], Some(&hero), DeckKind::Primary);
    assert!(main.valid, "{:?}", main.problems);
    // Without the hero: the game's own sizes.
    let other = check_kind(&state, &[e(&grunt, 4)], None, DeckKind::Primary);
    assert!(!other
        .problems
        .iter()
        .any(|p| p.kind == ProblemKind::TooMany));

    // Secondary: Units allowed (Spells not), at most 2, at least 1 Grunt.
    let side = check_kind(&state, &[e(&grunt, 2)], Some(&hero), DeckKind::Secondary);
    assert!(side.valid, "{:?}", side.problems);
    let side = check_kind(
        &state,
        &[e(&big, 1), e(&grunt, 2)],
        Some(&hero),
        DeckKind::Secondary,
    );
    assert!(side.problems.iter().any(|p| p.kind == ProblemKind::Section));
    assert!(side.problems.iter().any(|p| p.kind == ProblemKind::TooMany));
    let side = check_kind(&state, &[], Some(&hero), DeckKind::Secondary);
    assert!(side.problems.iter().any(|p| p.kind == ProblemKind::Rule));
    // Without a leader: the game's secondary rules (Spells only).
    let side = check_kind(&state, &[e(&big, 1)], None, DeckKind::Secondary);
    assert!(side.valid, "{:?}", side.problems);

    // Invalid leader sizes are refused.
    assert!(cards::save(
        &w.p,
        CardInput::values_only(
            None,
            w.unit.clone(),
            "Bad".into(),
            json!({"$leader": {"secondaryMinSize": 5, "secondaryMaxSize": 2}})
                .as_object()
                .unwrap()
                .clone(),
        ),
    )
    .is_err());
}

// ------------------------------------------------------------ bulk fixes: combat and protection

/// A unit that attacks an enemy unit: both deal damage equal to their Power,
/// and the defender's strike back is dealt by the defender.
fn fighter(w: &World, name: &str, health: i64, power: i64, extra: Value) -> String {
    let mut abilities = vec![json!({
        "id": "attack", "name": "Attack", "trigger": {"event": "activated"}, "combat": "attackCard",
        "targets": [{"key": "defender", "filter": {"owner": "opponent", "cardTypeId": w.unit, "zone": "field"}}],
        "steps": [
            {"do": "effect", "effect": "cardforge.damage", "target": "defender",
             "params": {"amount": {"$field": "power", "of": "this"}, "field": "health"}},
            {"do": "effect", "effect": "cardforge.damage", "target": "this",
             "params": {"amount": {"$field": "power", "of": "defender"}, "field": "health", "dealtBy": "defender"}}
        ]
    })];
    if let Some(a) = extra.as_array() {
        abilities.extend(a.iter().cloned());
    }
    ability_card(
        w,
        &w.unit,
        name,
        json!({"health": health, "power": power}),
        Value::Array(abilities),
    )
}

fn attack(g: &mut Game, p: usize, id: InstanceId) -> Result<(), String> {
    g.apply(
        p,
        Command::Activate {
            instance: id,
            ability: "attack".into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        },
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[test]
fn dealt_by_credits_the_strike_back_to_the_defender() {
    let w = World::new();
    // Whenever this card deals damage to a card: destroy that card (deathtouch).
    let deathtouch = json!([{"id": "dt", "trigger": {"event": "dealsDamage", "source": {"who": "this"}, "to": "cards"},
        "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "trigger"}]}]);
    let attacker = fighter(&w, "Brute", 10, 1, json!([]));
    let viper = fighter(&w, "Viper", 10, 1, deathtouch);
    let mut g = w.game(&[(&attacker, 1)], &[(&viper, 1)]);
    let a = fetch(&mut g, 0, &attacker, "field");
    let v = fetch(&mut g, 1, &viper, "field");
    attack(&mut g, 0, a).unwrap();
    assert_eq!(
        zone_of(&g, a),
        "grave",
        "the defender's deathtouch killed the attacker"
    );
    assert_eq!(zone_of(&g, v), "field", "the attacker has no deathtouch");
    assert!(g.state().log.iter().any(|e| matches!(&e.event,
        Event::Damaged { source: Some(s), instance: Some(i), .. } if *s == v && *i == a)));
}

#[test]
fn untargetable_cards_can_still_be_attacked_and_block_unless_the_rules_say_so() {
    let w = World::new();
    let attacker = fighter(&w, "Brute", 10, 3, json!([]));
    let ghost = ability_card(
        &w,
        &w.unit,
        "Ghost",
        json!({"health": 5, "power": 0}),
        protect("untargetable", json!({})),
    );
    let mut g = w.game(&[(&attacker, 1)], &[(&ghost, 1)]);
    let a = fetch(&mut g, 0, &attacker, "field");
    let gh = fetch(&mut g, 1, &ghost, "field");
    attack(&mut g, 0, a).unwrap();
    assert_eq!(num(&g, gh, "health"), 2, "attacking is not targeting");

    // With the combat switch on, it can't be attacked.
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.combat.untargetable_stops_attacks = true;
    setup::save_rules(&w.p, &rules).unwrap();
    let mut g = w.game(&[(&attacker, 1)], &[(&ghost, 1)]);
    let a = fetch(&mut g, 0, &attacker, "field");
    let gh = fetch(&mut g, 1, &ghost, "field");
    let _ = attack(&mut g, 0, a);
    assert_eq!(num(&g, gh, "health"), 5);
}

#[test]
fn indestructible_against_opponents_still_survives_lethal_damage() {
    let w = World::new();
    let zap = zap(&w, 5);
    let wall = ability_card(
        &w,
        &w.unit,
        "Wall",
        json!({"health": 2}),
        protect("indestructible", json!({})),
    );
    let mut g = w.game(&[(&zap, 1)], &[(&wall, 1)]);
    let wl = fetch(&mut g, 1, &wall, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(num(&g, wl, "health"), -3);
    assert_eq!(
        zone_of(&g, wl),
        "field",
        "state checks respect it whatever Against says"
    );
}

#[test]
fn indestructible_can_still_die_when_a_stat_change_makes_it_lethal() {
    let w = World::new();
    let shrink = w.card(
        &w.spell,
        "Shrink",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "s", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.modify-value", "target": "v",
                       "params": {"field": "health", "amount": -2, "duration": {"type": "permanent"}}}]
        }]}),
    );
    let zap = zap(&w, 5);
    let wall = ability_card(
        &w,
        &w.unit,
        "Wall",
        json!({"health": 2}),
        protect(
            "indestructible",
            json!({"from": "anyone", "statLethal": true}),
        ),
    );
    // Damage alone does not destroy it.
    let mut g = w.game(&[(&zap, 1), (&shrink, 1)], &[(&wall, 1)]);
    let wl = fetch(&mut g, 1, &wall, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    assert_eq!(zone_of(&g, wl), "field");
    // Lowering its Health to 0 does.
    let s = fetch(&mut g, 0, &shrink, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(zone_of(&g, wl), "grave");
}

#[test]
fn keywords_given_by_ongoing_abilities_run_their_own_ongoing_behavior() {
    let w = World::new();
    let hexproof = item(
        &w.p,
        SetupKind::Keyword,
        "Hexproof",
        json!({"behavior": [{"id": "hex", "trigger": {"event": "ongoing"},
            "steps": [{"do": "effect", "effect": "cardforge.protect", "params": {"protection": "untargetable"}}]}]}),
    );
    // Your other units have Hexproof.
    let lord = ability_card(
        &w,
        &w.unit,
        "Lord",
        json!({"health": 3}),
        json!([{"id": "l", "trigger": {"event": "ongoing"},
            "targets": [{"key": "mine", "chooser": "all", "count": {"min": 0, "max": 20},
                         "filter": {"owner": "self", "cardTypeId": w.unit, "zone": "field", "excludeSelf": true}}],
            "steps": [{"do": "effect", "effect": "cardforge.add-keyword", "target": "mine", "params": {"keyword": hexproof}}]}]),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let zap = zap(&w, 1);
    let mut g = w.game(&[(&zap, 1)], &[(&lord, 1), (&grunt, 1)]);
    let l = fetch(&mut g, 1, &lord, "field");
    let gr = fetch(&mut g, 1, &grunt, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    // Only the lord could be targeted, so the zap hit it.
    assert_eq!(num(&g, gr, "health"), 2);
    assert_eq!(num(&g, l, "health"), 2);
}

#[test]
fn excess_damage_can_trample_over_to_the_controller() {
    let w = World::new();
    let stomp = w.card(
        &w.spell,
        "Stomp",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "s", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [
                {"do": "effect", "effect": "cardforge.damage", "target": "v",
                 "params": {"amount": 5, "field": "health", "resource": w.life, "excessToController": true}},
                {"do": "effect", "effect": "cardforge.modify-resource", "target": "controller",
                 "params": {"resource": w.mana, "amount": {"$excess": true}}}
            ]
        }]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&stomp, 1)], &[(&grunt, 1)]);
    fetch(&mut g, 1, &grunt, "field");
    let s = fetch(&mut g, 0, &stomp, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(res(&g, 1, &w.life), 17, "3 past lethal hit the controller");
    assert_eq!(res(&g, 0, &w.mana), 12, "paid 1, then gained the excess 3");
}

// ------------------------------------------------------------ bulk fixes: control, ordering, "instead"

fn labels_of(g: &Game, p: usize) -> Vec<String> {
    g.view(Viewer::Player(p))
        .unwrap()
        .choice
        .map(|c| {
            c.options
                .into_iter()
                .filter_map(|o| match o {
                    view::OptionView::Label { label, .. } => Some(label),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn gaining_control_moves_the_card_and_gives_it_back_when_it_ends() {
    let w = World::new();
    let steal = |dur: Value| {
        w.card(
            &w.spell,
            "Steal",
            json!({"cost": {&w.mana: 1}, "abilities": [{
                "id": "s", "trigger": {"event": "played"},
                "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit, "zone": "field"}}],
                "steps": [{"do": "effect", "effect": "cardforge.gain-control", "target": "v", "params": {"duration": dur}}]
            }]}),
        )
    };
    let borrow = steal(json!({"type": "endOfTurn"}));
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&borrow, 1)], &[(&grunt, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    let b = fetch(&mut g, 0, &borrow, "hand");
    g.apply(0, Command::play(b, None)).unwrap();
    assert_eq!(g.state().instances[&gr].controller, 0);
    assert!(
        zone(&g, "field", 0).cards.contains(&gr),
        "it moved to the new controller's side"
    );
    assert!(notes(&g)
        .iter()
        .any(|n| n == "Player 1 gained control of Grunt."));
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(
        g.state().instances[&gr].controller,
        1,
        "back at the end of the turn"
    );
    assert!(zone(&g, "field", 1).cards.contains(&gr));

    // For good: it stays until it leaves play, then goes home.
    let take = steal(json!({"type": "permanent"}));
    let mut g = w.game(&[(&take, 1)], &[(&grunt, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    let t = fetch(&mut g, 0, &take, "hand");
    g.apply(0, Command::play(t, None)).unwrap();
    g.apply(0, Command::EndTurn).unwrap();
    assert_eq!(g.state().instances[&gr].controller, 0);
}

#[test]
fn the_controller_can_put_moved_cards_in_any_order() {
    let w = World::new();
    let a = w.card(&w.unit, "A", json!({"health": 1}));
    let b = w.card(&w.unit, "B", json!({"health": 1}));
    let c = w.card(&w.unit, "C", json!({"health": 1}));
    let sort = w.card(
        &w.spell,
        "Sort",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "s", "trigger": {"event": "played"},
            "targets": [{"key": "mine", "chooser": "all", "count": {"min": 0, "max": 20}, "filter": {"zone": "hand", "owner": "self", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.move", "target": "mine", "params": {"to": "deck", "order": "chooser"}}]
        }]}),
    );
    let mut g = w.game(&[(&sort, 1), (&a, 1), (&b, 1), (&c, 1)], &[(&a, 1)]);
    let ia = fetch(&mut g, 0, &a, "hand");
    let ib = fetch(&mut g, 0, &b, "hand");
    let ic = fetch(&mut g, 0, &c, "hand");
    let s = fetch(&mut g, 0, &sort, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    let labels = labels_of(&g, 0);
    assert_eq!(labels.len(), 3);
    // Put C on top, then A, then B.
    let pick = |g: &mut Game, name: &str| {
        let labels = labels_of(g, 0);
        let i = labels.iter().position(|l| l == name).unwrap();
        g.apply(0, Command::Choose { options: vec![i] }).unwrap();
    };
    pick(&mut g, "C");
    pick(&mut g, "A");
    let deck = &zone(&g, "deck", 0).cards;
    assert_eq!(&deck[..3], &[ic, ia, ib]);
}

#[test]
fn player_wide_instead_changes_draws_and_discards() {
    let w = World::new();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.zones.push(
        serde_json::from_value(json!({"id": "exile", "name": "Exile", "role": "other"})).unwrap(),
    );
    setup::save_rules(&w.p, &rules).unwrap();
    let a = w.card(&w.unit, "A", json!({"health": 1}));
    // While this is in play: your cards go to exile instead of the grave,
    // and your opponent mills instead of drawing.
    let warden = ability_card(
        &w,
        &w.unit,
        "Warden",
        json!({"health": 5}),
        json!([
            {"id": "x", "trigger": {"event": "ongoing"},
             "steps": [{"do": "effect", "effect": "cardforge.replace-player", "target": "controller", "params": {"when": "toDiscard", "instead": "exile"}}]},
            {"id": "y", "trigger": {"event": "ongoing"},
             "steps": [{"do": "effect", "effect": "cardforge.replace-player", "target": "opponent", "params": {"when": "draw", "instead": "grave"}}]}
        ]),
    );
    let draw = w.card(
        &w.spell,
        "Draw",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "d", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.draw", "target": "controller", "params": {"count": 1}}]
        }]}),
    );
    let zap = zap(&w, 3);
    let mut g = w.game(&[(&warden, 1), (&a, 3)], &[(&draw, 1), (&a, 3), (&zap, 1)]);
    fetch(&mut g, 0, &warden, "field");
    let d = fetch(&mut g, 1, &draw, "hand");
    let top = zone(&g, "deck", 1).cards[0];
    g.apply(1, Command::play(d, None)).unwrap();
    assert_eq!(zone_of(&g, top), "grave", "milled instead of drawn");
    assert!(zone(&g, "hand", 1).cards.is_empty());
    // A card of player 1 that would go to the grave goes to exile.
    let ia = fetch(&mut g, 0, &a, "hand");
    g.apply(
        0,
        Command::MoveCard {
            instance: ia,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(zone_of(&g, ia), "grave", "developer moves are not replaced");
    let ia2 = fetch(&mut g, 0, &a, "field");
    let z = fetch(&mut g, 1, &zap, "hand");
    g.apply(1, Command::play(z, None)).unwrap();
    let names = choice_names(&g, 1);
    let i = names
        .iter()
        .position(|n| n.as_deref() == Some("A"))
        .unwrap();
    g.apply(1, Command::Choose { options: vec![i] }).unwrap();
    assert_eq!(zone_of(&g, ia2), "exile", "destroyed, then exiled instead");
}

#[test]
fn the_controller_picks_which_instead_applies_when_several_fit() {
    let w = World::new();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.zones.push(
        serde_json::from_value(json!({"id": "exile", "name": "Exile", "role": "other"})).unwrap(),
    );
    setup::save_rules(&w.p, &rules).unwrap();
    let survivor = ability_card(
        &w,
        &w.unit,
        "Survivor",
        json!({"health": 1}),
        json!([
            {"id": "r1", "trigger": {"event": "ongoing"},
             "steps": [{"do": "effect", "effect": "cardforge.replace", "params": {"when": "destroyed", "instead": "exile"}}]},
            {"id": "r2", "trigger": {"event": "ongoing"},
             "steps": [{"do": "effect", "effect": "cardforge.replace", "params": {"when": "destroyed"}}]}
        ]),
    );
    let zap = zap(&w, 3);
    let mut g = w.game(&[(&zap, 1)], &[(&survivor, 1)]);
    let sv = fetch(&mut g, 1, &survivor, "field");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    let c = labels_of(&g, 1);
    assert_eq!(c.len(), 2, "player 2 picks");
    let stay = c.iter().position(|l| l.starts_with("Stay")).unwrap();
    g.apply(
        1,
        Command::Choose {
            options: vec![stay],
        },
    )
    .unwrap();
    assert_eq!(zone_of(&g, sv), "field");

    // From a destroy effect too.
    let doom = w.card(
        &w.spell,
        "Doom",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "d", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.destroy", "target": "v"}]
        }]}),
    );
    let mut g = w.game(&[(&doom, 1)], &[(&survivor, 1)]);
    let sv = fetch(&mut g, 1, &survivor, "field");
    let d = fetch(&mut g, 0, &doom, "hand");
    g.apply(0, Command::play(d, None)).unwrap();
    let c = labels_of(&g, 1);
    let exile = c.iter().position(|l| l.contains("Exile")).unwrap();
    g.apply(
        1,
        Command::Choose {
            options: vec![exile],
        },
    )
    .unwrap();
    assert_eq!(zone_of(&g, sv), "exile");
}

// ------------------------------------------------------------ bulk fixes: tokens, second deck

#[test]
fn tokens_cease_to_exist_outside_play_when_the_rule_is_on() {
    let w = World::new();
    let spirit = w.card(&w.unit, "Spirit", json!({"health": 1}));
    let caller = ability_card(
        &w,
        &w.unit,
        "Caller",
        json!({"health": 3}),
        json!([{"id": "c", "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.create-token", "target": "controller", "params": {"card": spirit}}]}]),
    );
    let zap = zap(&w, 2);
    let run = |w: &World| {
        let mut g = w.game(&[(&caller, 1)], &[(&zap, 1)]);
        let c = fetch(&mut g, 0, &caller, "field");
        g.apply(
            0,
            Command::Activate {
                instance: c,
                ability: "c".into(),
                payment: vec![],
                pool_payment: Default::default(),
                x: None,
            },
        )
        .unwrap();
        let token = *g
            .state()
            .instances
            .values()
            .find(|i| i.token)
            .map(|i| &i.id)
            .unwrap();
        let z = fetch(&mut g, 1, &zap, "hand");
        g.apply(1, Command::play(z, None)).unwrap();
        let names = choice_names(&g, 1);
        if let Some(i) = names.iter().position(|n| n.as_deref() == Some("Spirit")) {
            g.apply(1, Command::Choose { options: vec![i] }).unwrap();
        }
        (g, token)
    };
    let (g, token) = run(&w);
    assert_eq!(zone_of(&g, token), "grave", "off: it stays as a card");

    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.tokens_vanish = true;
    setup::save_rules(&w.p, &rules).unwrap();
    let (g, token) = run(&w);
    assert!(!g.state().instances.contains_key(&token));
    assert!(notes(&g)
        .iter()
        .any(|n| n == "Spirit (a token) ceased to exist."));
}

#[test]
fn second_deck_cards_return_to_it_instead_of_the_discard_pile() {
    let w = World::new();
    with_secondary(
        &w,
        json!({"playable": true, "returnToIt": true, "returnPlace": "bottom"}),
    );
    let big = w.card(&w.unit, "Big", json!({"cost": {&w.mana: 1}, "health": 2}));
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 1}));
    let zap = zap(&w, 3);
    let mut g = Game::new(
        w.def(),
        MatchSetup {
            board: None,
            format: None,
            secondary: vec![vec![big.clone(), big.clone()], vec![]],
            seed: 3,
            decks: vec![vec![grunt.clone(); 3], vec![zap.clone(); 3]],
            first_player: Some(0),
            developer_mode: true,
            seats: vec![],
            always_ask: false,
            leaders: vec![],
            background: Default::default(),
        },
    )
    .unwrap();
    let b = zone(&g, "extra", 0).cards[0];
    g.apply(0, Command::play(b, None)).unwrap();
    assert_eq!(zone_of(&g, b), "field");
    let z = fetch(&mut g, 1, &zap, "hand");
    g.apply(1, Command::play(z, None)).unwrap();
    assert_eq!(zone_of(&g, b), "extra", "back to the extra deck");
    assert_eq!(
        *zone(&g, "extra", 0).cards.last().unwrap(),
        b,
        "on the bottom"
    );
    assert!(notes(&g)
        .iter()
        .any(|n| n == "Big went back to the Extra instead."));
    // Main deck cards still go to the grave.
    let gr = fetch(&mut g, 0, &grunt, "field");
    let z = fetch(&mut g, 1, &zap, "hand");
    g.apply(1, Command::play(z, None)).unwrap();
    assert_eq!(zone_of(&g, gr), "grave");
}

// ------------------------------------------------------------ common keywords: trample, lifelink

#[test]
fn a_trampling_card_hits_the_controller_with_excess_combat_damage() {
    let w = World::new();
    let trample = json!([{"id": "tr", "trigger": {"event": "ongoing"},
        "steps": [{"do": "effect", "effect": "cardforge.trample", "params": {"resource": w.life}}]}]);
    let rhino = fighter(&w, "Rhino", 10, 5, trample);
    let grunt = fighter(&w, "Grunt", 2, 0, json!([]));
    let mut g = w.game(&[(&rhino, 1)], &[(&grunt, 1)]);
    let r = fetch(&mut g, 0, &rhino, "field");
    let gr = fetch(&mut g, 1, &grunt, "field");
    let life = res(&g, 1, &w.life);
    attack(&mut g, 0, r).unwrap();
    assert_eq!(zone_of(&g, gr), "grave");
    assert_eq!(res(&g, 1, &w.life), life - 3, "3 past lethal went through");
}

#[test]
fn lifelink_heals_by_the_damage_dealt() {
    let w = World::new();
    let lifelink = json!([{"id": "ll", "trigger": {"event": "dealsDamage", "source": {"who": "this"}},
        "steps": [{"do": "effect", "effect": "cardforge.heal", "target": "controller",
                   "params": {"resource": w.life, "amount": {"$damage": true}, "cap": false}}]}]);
    let cleric = fighter(&w, "Cleric", 10, 3, lifelink);
    let wall = fighter(&w, "Wall", 10, 0, json!([]));
    let mut g = w.game(&[(&cleric, 1)], &[(&wall, 1)]);
    let c = fetch(&mut g, 0, &cleric, "field");
    fetch(&mut g, 1, &wall, "field");
    let life = res(&g, 0, &w.life);
    attack(&mut g, 0, c).unwrap();
    assert_eq!(res(&g, 0, &w.life), life + 3);
}

// ------------------------------------------------------------ the bug hunt

fn activate(g: &mut Game, p: usize, id: InstanceId, ability: &str) {
    g.apply(
        p,
        Command::Activate {
            instance: id,
            ability: ability.into(),
            payment: vec![],
            pool_payment: Default::default(),
            x: None,
        },
    )
    .unwrap();
}

/// Answer the pending choice with the card of this name.
fn pick(g: &mut Game, p: usize, name: &str) {
    let names = choice_names(g, p);
    let i = names
        .iter()
        .position(|n| n.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name} is not offered: {names:?}"));
    g.apply(p, Command::Choose { options: vec![i] }).unwrap();
}

/// A unit that can attach itself to another of your cards in a zone.
fn rig(w: &World, name: &str, zone: &str) -> String {
    ability_card(
        w,
        &w.unit,
        name,
        json!({"health": 3}),
        json!([{"id": "attach", "trigger": {"event": "activated"},
            "targets": [{"key": "host", "filter": {"owner": "self", "zone": zone, "excludeSelf": true}}],
            "steps": [{"do": "effect", "effect": "cardforge.attach", "params": {"onto": "host"}}]}]),
    )
}

fn attached_to(g: &Game, id: InstanceId) -> Option<InstanceId> {
    g.state().instances[&id].attached_to
}

#[test]
fn attached_cards_go_along_when_a_card_changes_sides() {
    let w = World::new();
    let gear = rig(&w, "Gear", "field");
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let steal = w.card(
        &w.spell,
        "Steal",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "s", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardId": grunt, "zone": "field"}}],
            "steps": [{"do": "effect", "effect": "cardforge.gain-control", "target": "v", "params": {"duration": {"type": "endOfTurn"}}}]
        }]}),
    );
    let mut g = w.game(&[(&steal, 1)], &[(&grunt, 1), (&gear, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    let ge = fetch(&mut g, 1, &gear, "field");
    activate(&mut g, 1, ge, "attach");
    assert_eq!(attached_to(&g, ge), Some(gr));
    let s = fetch(&mut g, 0, &steal, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    assert!(zone(&g, "field", 0).cards.contains(&gr));
    assert!(
        zone(&g, "field", 0).cards.contains(&ge),
        "the gear went along"
    );
    assert_eq!(attached_to(&g, ge), Some(gr));
    assert_eq!(g.state().instances[&ge].controller, 1, "still player 2's");
    g.apply(0, Command::EndTurn).unwrap();
    assert!(zone(&g, "field", 1).cards.contains(&gr));
    assert!(zone(&g, "field", 1).cards.contains(&ge), "and back again");
}

#[test]
fn a_stolen_attached_card_stays_on_its_host_and_leaving_it_detaches() {
    let w = World::new();
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    // Attach this to one of your cards; your opponent gains control of this.
    let gear = ability_card(
        &w,
        &w.unit,
        "Gear",
        json!({"health": 3}),
        json!([{"id": "attach", "trigger": {"event": "activated"},
        "targets": [{"key": "host", "filter": {"cardId": grunt, "zone": "field"}}],
        "steps": [
            {"do": "effect", "effect": "cardforge.attach", "params": {"onto": "host"}},
            {"do": "effect", "effect": "cardforge.gain-control", "target": "this",
             "params": {"to": "opponent", "duration": {"type": "permanent"}}}
        ]}]),
    );
    let mut g = w.game(&[], &[(&grunt, 1), (&gear, 1)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    let ge = fetch(&mut g, 1, &gear, "field");
    activate(&mut g, 1, ge, "attach");
    assert_eq!(g.state().instances[&ge].controller, 0);
    assert_eq!(attached_to(&g, ge), Some(gr));
    assert!(
        zone(&g, "field", 1).cards.contains(&ge),
        "still on its host"
    );
    // Moved on its own, it is not attached any more.
    g.apply(
        0,
        Command::MoveCard {
            instance: ge,
            zone: "grave".into(),
            owner: Some(1),
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(attached_to(&g, ge), None);
    assert_eq!(attached_to(&g, gr), None);
}

#[test]
fn cards_cannot_be_attached_in_a_circle_or_to_cards_out_of_play() {
    let w = World::new();
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let ogre = w.card(&w.unit, "Ogre", json!({"health": 2}));
    // This goes onto the Grunt, the Grunt onto the Ogre, the Ogre onto this.
    let knot = ability_card(
        &w,
        &w.unit,
        "Knot",
        json!({"health": 3}),
        json!([{"id": "attach", "trigger": {"event": "activated"},
        "targets": [{"key": "a", "filter": {"cardId": grunt, "zone": "field"}},
                    {"key": "b", "filter": {"cardId": ogre, "zone": "field"}}],
        "steps": [
            {"do": "effect", "effect": "cardforge.attach", "target": "this", "params": {"onto": "a"}},
            {"do": "effect", "effect": "cardforge.attach", "target": "a", "params": {"onto": "b"}},
            {"do": "effect", "effect": "cardforge.attach", "target": "b", "params": {"onto": "this"}}
        ]}]),
    );
    let mut g = w.game(&[(&knot, 1), (&grunt, 1), (&ogre, 1)], &[]);
    let k = fetch(&mut g, 0, &knot, "field");
    let gr = fetch(&mut g, 0, &grunt, "field");
    let og = fetch(&mut g, 0, &ogre, "field");
    activate(&mut g, 0, k, "attach");
    assert_eq!(attached_to(&g, k), Some(gr));
    assert_eq!(attached_to(&g, gr), Some(og));
    assert_eq!(attached_to(&g, og), None, "it holds the others already");

    let lost = rig(&w, "Lost", "hand");
    let mut g = w.game(&[(&lost, 1), (&grunt, 1)], &[]);
    let l = fetch(&mut g, 0, &lost, "field");
    fetch(&mut g, 0, &grunt, "hand");
    activate(&mut g, 0, l, "attach");
    assert_eq!(attached_to(&g, l), None);
    assert_eq!(zone_of(&g, l), "field");
}

#[test]
fn vanishing_tokens_can_be_made_in_a_hand_and_still_see_themselves_die() {
    let w = World::new();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.tokens_vanish = true;
    setup::save_rules(&w.p, &rules).unwrap();
    // When this is destroyed: its controller gains 1 Life.
    let spirit = ability_card(
        &w,
        &w.unit,
        "Spirit",
        json!({"health": 1}),
        json!([{"id": "d", "trigger": {"event": "destroyed"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": "controller", "params": {"resource": w.life, "amount": 1}}]}]),
    );
    let caller = ability_card(
        &w,
        &w.unit,
        "Caller",
        json!({"health": 3}),
        json!([{"id": "c", "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.create-token", "target": "controller", "params": {"card": spirit, "zone": "hand"}}]}]),
    );
    let zap = zap(&w, 1);
    let mut g = w.game(&[(&caller, 1)], &[(&zap, 1)]);
    let c = fetch(&mut g, 0, &caller, "field");
    activate(&mut g, 0, c, "c");
    let token = *zone(&g, "hand", 0)
        .cards
        .first()
        .expect("the token stays in the hand");
    g.apply(0, Command::play(token, None)).unwrap();
    assert_eq!(zone_of(&g, token), "field");
    let z = fetch(&mut g, 1, &zap, "hand");
    g.apply(1, Command::play(z, None)).unwrap();
    pick(&mut g, 1, "Spirit");
    assert!(!g.state().instances.contains_key(&token));
    assert_eq!(res(&g, 0, &w.life), 21, "its ability still resolved");
    let log = g.view(Viewer::Player(1)).unwrap().log;
    assert!(
        log.iter().any(|l| l.text.contains("Spirit")),
        "the log keeps its name"
    );
}

#[test]
fn a_token_in_a_hidden_zone_is_logged_without_its_name() {
    let w = World::new();
    let spirit = w.card(&w.unit, "Spirit", json!({"health": 1}));
    let caller = ability_card(
        &w,
        &w.unit,
        "Caller",
        json!({"health": 3}),
        json!([{"id": "c", "trigger": {"event": "activated"},
            "steps": [{"do": "effect", "effect": "cardforge.create-token", "target": "controller", "params": {"card": spirit, "zone": "hand"}}]}]),
    );
    let mut g = w.game(&[(&caller, 1)], &[]);
    let c = fetch(&mut g, 0, &caller, "field");
    activate(&mut g, 0, c, "c");
    let texts = |g: &Game, p| -> Vec<String> {
        let log = g.view(Viewer::Player(p)).unwrap().log;
        log.into_iter().map(|l| l.text).collect()
    };
    let has = |log: &[String], t: &str| log.iter().any(|l| l == t);
    assert!(has(&texts(&g, 0), "Player 1 got a Spirit token in Hand."));
    assert!(has(&texts(&g, 1), "Player 1 got a token in Hand."));
}

#[test]
fn controlling_all_enemy_units_does_not_flicker() {
    let w = World::new();
    let tyrant = ability_card(
        &w,
        &w.unit,
        "Tyrant",
        json!({"health": 3}),
        json!([{"id": "t", "trigger": {"event": "ongoing"},
            "targets": [{"key": "all", "chooser": "all", "count": {"min": 0, "max": 20},
                         "filter": {"owner": "opponent", "cardTypeId": w.unit, "zone": "field"}}],
            "steps": [{"do": "effect", "effect": "cardforge.gain-control", "target": "all"}]}]),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&tyrant, 1), (&grunt, 3)], &[(&grunt, 3)]);
    let gr = fetch(&mut g, 1, &grunt, "field");
    let t = fetch(&mut g, 0, &tyrant, "field");
    assert_eq!(g.state().instances[&gr].controller, 0);
    for _ in 0..3 {
        fetch(&mut g, 0, &grunt, "hand");
        assert_eq!(g.state().instances[&gr].controller, 0, "it stays taken");
        assert!(zone(&g, "field", 0).cards.contains(&gr));
    }
    g.apply(
        0,
        Command::MoveCard {
            instance: t,
            zone: "grave".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(g.state().instances[&gr].controller, 1, "then goes back");
}

#[test]
fn ongoing_abilities_see_granted_keywords_whatever_order_cards_arrived_in() {
    let w = World::new();
    let flying = item(&w.p, SetupKind::Keyword, "Flying", json!({}));
    let all = |filter: Value| json!([{"key": "all", "chooser": "all", "count": {"min": 0, "max": 20}, "filter": filter}]);
    // Your units with Flying have +2 Power.
    let captain = ability_card(
        &w,
        &w.unit,
        "Captain",
        json!({"health": 3}),
        json!([{"id": "c", "trigger": {"event": "ongoing"},
            "targets": all(json!({"owner": "self", "cardTypeId": w.unit, "zone": "field", "keywordId": flying})),
            "steps": [{"do": "effect", "effect": "cardforge.modify-value", "target": "all", "params": {"field": "power", "amount": 2}}]}]),
    );
    // Your units have Flying.
    let wind = ability_card(
        &w,
        &w.unit,
        "Wind",
        json!({"health": 3}),
        json!([{"id": "w", "trigger": {"event": "ongoing"},
            "targets": all(json!({"owner": "self", "cardTypeId": w.unit, "zone": "field"})),
            "steps": [{"do": "effect", "effect": "cardforge.add-keyword", "target": "all", "params": {"keyword": flying}}]}]),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2, "power": 1}));
    for deck in [[&captain, &wind, &grunt], [&wind, &captain, &grunt]] {
        let mut g = w.game(&deck.map(|c| (c.as_str(), 1)), &[]);
        fetch(&mut g, 0, &captain, "field");
        fetch(&mut g, 0, &wind, "field");
        let gr = fetch(&mut g, 0, &grunt, "field");
        assert_eq!(num(&g, gr, "power"), 3);
    }
}

#[test]
fn a_blocker_has_to_get_past_every_cannot_be_blocked_ability() {
    let w = World::new();
    let flying = item(&w.p, SetupKind::Keyword, "Flying", json!({}));
    let shadow = item(&w.p, SetupKind::Keyword, "Shadow", json!({}));
    let unless = |k: &str| {
        json!({"id": format!("e{k}"), "trigger": {"event": "ongoing"},
            "steps": [{"do": "effect", "effect": "cardforge.restrict", "params": {"what": "beBlocked", "unlessKeyword": k}}]})
    };
    // The enemy player picks a unit to block it with.
    let attack = json!({"id": "attack", "trigger": {"event": "activated"},
        "targets": [{"key": "blocker", "chooser": "opponent", "block": true, "count": {"min": 0, "max": 1},
                     "filter": {"owner": "opponent", "cardTypeId": w.unit, "zone": "field"}}],
        "steps": [{"do": "effect", "effect": "cardforge.damage", "target": "blocker", "params": {"amount": 1, "field": "health"}}]});
    let ghost = ability_card(
        &w,
        &w.unit,
        "Ghost",
        json!({"health": 3}),
        json!([attack, unless(&flying), unless(&shadow)]),
    );
    let bird = w.card(
        &w.unit,
        "Bird",
        json!({"health": 2, "kw": [{"id": flying}]}),
    );
    let bat = w.card(
        &w.unit,
        "Bat",
        json!({"health": 2, "kw": [{"id": flying}, {"id": shadow}]}),
    );
    let mut g = w.game(&[(&ghost, 1)], &[(&bird, 1), (&bat, 1)]);
    let gh = fetch(&mut g, 0, &ghost, "field");
    fetch(&mut g, 1, &bird, "field");
    fetch(&mut g, 1, &bat, "field");
    activate(&mut g, 0, gh, "attack");
    assert_eq!(choice_names(&g, 1), vec![Some("Bat".to_string())]);
}

#[test]
fn excess_damage_does_not_carry_over_to_the_next_ability() {
    let w = World::new();
    let smash = w.card(
        &w.spell,
        "Smash",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "s", "trigger": {"event": "played"},
            "targets": [{"key": "v", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "target": "v", "params": {"amount": 5, "field": "health"}}]
        }]}),
    );
    let drain = w.card(
        &w.spell,
        "Drain",
        json!({"cost": {&w.mana: 1}, "abilities": [{
            "id": "d", "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "cardforge.modify-resource", "target": "controller",
                       "params": {"resource": w.life, "amount": {"$excess": true}}}]
        }]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&smash, 1), (&drain, 1)], &[(&grunt, 1)]);
    fetch(&mut g, 1, &grunt, "field");
    let s = fetch(&mut g, 0, &smash, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    let d = fetch(&mut g, 0, &drain, "hand");
    g.apply(0, Command::play(d, None)).unwrap();
    assert_eq!(res(&g, 0, &w.life), 20);
}

#[test]
fn a_face_down_cards_value_change_does_not_say_which_card_it_is() {
    let w = World::new();
    let secret = w.card(&w.unit, "Secret", json!({"health": 5}));
    let zap = zap(&w, 1);
    let mut g = w.game(&[(&zap, 1)], &[(&secret, 1)]);
    let s = fetch(&mut g, 1, &secret, "hand");
    g.apply(0, Command::EndTurn).unwrap();
    let mut down = Command::play(s, None);
    if let Command::PlayCard { face_down, .. } = &mut down {
        *face_down = true;
    }
    g.apply(1, down).unwrap();
    assert!(g.state().instances[&s].face_down);
    g.apply(1, Command::EndTurn).unwrap();
    g.apply(
        1,
        Command::SetValue {
            instance: s,
            field: "health".into(),
            value: json!(2),
        },
    )
    .unwrap();
    let seen = |p| serde_json::to_string(&g.view(Viewer::Player(p)).unwrap().log).unwrap();
    assert!(seen(1).contains("Secret"));
    assert!(!seen(0).contains("Secret"), "{}", seen(0));
    assert!(!seen(0).contains(&secret));
}
