//! Custom (Lua) effects on the real engine: API 1.1 reads and actions,
//! condition and payment effects, scratch values for 1.0 scripts, hidden
//! information, permissions, determinism, a 100-trigger benchmark, and the
//! project's dependency tracking, warnings and "copy into project".

use cardforge_core::engine::*;
use cardforge_core::extensions::deps;
use cardforge_core::extensions::{self, EffectSource, EffectStatus, Registry};
use cardforge_core::project::Project;
use cardforge_core::scripting::{Limits, Sandbox};
use cardforge_core::setup::cards::{self, CardInput};
use cardforge_core::setup::model::*;
use cardforge_core::setup::refs::State;
use cardforge_core::setup::{self, ItemInput};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct World {
    dir: tempfile::TempDir,
    p: Project,
    effects: PathBuf,
    life: String,
    fire: String,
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

fn fields() -> Value {
    json!([
        {"id": "health", "label": "Health", "kind": "number"},
        {"id": "element", "label": "Element", "kind": "element"},
        {"id": "ecost", "label": "Element cost", "kind": "elementCost"},
        {"id": "abilities", "label": "Abilities", "kind": "abilities"}
    ])
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(dir.path(), "Lua", "").unwrap();
        let rules: GameRules = serde_json::from_value(json!({
            "players": 2,
            "zones": [
                {"id": "deck", "name": "Deck", "role": "deck", "visibility": "hidden", "ordered": true},
                {"id": "hand", "name": "Hand", "role": "hand", "visibility": "owner"},
                {"id": "field", "name": "Field", "role": "play"},
                {"id": "grave", "name": "Grave", "role": "discard"}
            ],
            "phases": [{"id": "main", "name": "Main"}],
            "setup": {"startingHand": 0},
            "stateChecks": [{"field": "health", "atOrBelow": 0, "moveTo": "grave"}]
        }))
        .unwrap();
        setup::save_rules(&p, &rules).unwrap();
        let life = item(
            &p,
            SetupKind::Resource,
            "Life",
            json!({"color": "#ff3333", "startingValue": 20}),
        );
        let fire = item(&p, SetupKind::Element, "Fire", json!({"color": "#ff0000"}));
        let unit = item(
            &p,
            SetupKind::CardType,
            "Unit",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}}),
        );
        let spell = item(
            &p,
            SetupKind::CardType,
            "Spell",
            json!({"fields": fields(), "restrictions": {"playZones": ["field"]}, "afterPlay": "grave"}),
        );
        let effects = dir.path().join("CustomEffects");
        std::fs::create_dir_all(&effects).unwrap();
        World {
            dir,
            p,
            effects,
            life,
            fire,
            unit,
            spell,
        }
    }

    /// Write an effect folder into the custom effects folder.
    fn effect(&self, folder: &str, manifest: Value, lua: &str) {
        let d = self.effects.join(folder);
        std::fs::create_dir_all(&d).unwrap();
        let mut m = json!({"manifestVersion": 1, "name": folder, "version": "1.0.0", "apiVersion": "^1.1", "entry": "main.lua"});
        for (k, v) in manifest.as_object().unwrap() {
            m[k] = v.clone();
        }
        std::fs::write(
            d.join("effect.json"),
            serde_json::to_vec_pretty(&m).unwrap(),
        )
        .unwrap();
        std::fs::write(d.join("main.lua"), lua).unwrap();
    }

    fn registry(&self) -> Registry {
        let sb = Sandbox::new(Limits::default()).unwrap();
        extensions::discover(
            &[
                (EffectSource::Project, self.p.root().join("effects")),
                (EffectSource::Custom, self.effects.clone()),
            ],
            &sb,
        )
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
        let reg = self.registry();
        for e in &reg.effects {
            assert_eq!(
                e.status,
                EffectStatus::Valid,
                "{:?}: {:?}",
                e.folder,
                e.errors
            );
        }
        Arc::new(GameDef::from_state(&state).unwrap().with_scripts(&reg))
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
                seed: 11,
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

fn zone_of(g: &Game, id: InstanceId) -> String {
    g.state().zones[g.state().instances[&id].zone]
        .zone_id
        .clone()
}

fn res(g: &Game, p: usize, r: &str) -> i64 {
    g.state().players[p].resources[r]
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

/// A spell that runs one custom effect on a chosen enemy unit (or nothing).
fn spell_with(w: &World, name: &str, effect: &str, params: Value, targeted: bool) -> String {
    let mut ability = json!({
        "id": "run",
        "name": name,
        "trigger": {"event": "played"},
        "steps": [{"do": "effect", "effect": effect, "params": params}]
    });
    if targeted {
        ability["targets"] =
            json!([{"key": "victim", "filter": {"owner": "opponent", "cardTypeId": w.unit}}]);
        ability["steps"][0]["target"] = json!("victim");
    }
    w.card(&w.spell, name, json!({"abilities": [ability]}))
}

const BURN: &str = r#"
return {
  execute = function(params, ctx)
    for _, t in ipairs(ctx.targets) do
      cardforge.actions.damage(t, params.amount, {field = "health"})
    end
    cardforge.actions.gainResource(cardforge.game.me(), params.life, 1)
    cardforge.log("burned", #ctx.targets, "on turn", cardforge.game.turn())
  end
}"#;

fn burn_manifest() -> Value {
    json!({
        "id": "pixxel.burn",
        "permissions": ["game.read", "game.modify"],
        "parameters": [
            {"key": "amount", "type": "integer", "required": true, "min": 0},
            {"key": "life", "type": "string", "required": true}
        ],
        "targeting": {"kind": "card", "count": {"min": 1, "max": 1}}
    })
}

#[test]
fn custom_action_effects_run_on_their_targets() {
    let w = World::new();
    w.effect("burn", burn_manifest(), BURN);
    let spell = spell_with(
        &w,
        "Burn",
        "pixxel.burn",
        json!({"amount": 3, "life": w.life}),
        true,
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&spell, 1)], &[(&grunt, 1)]);
    let target = fetch(&mut g, 1, &grunt, "field");
    let s = fetch(&mut g, 0, &spell, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(zone_of(&g, target), "grave", "3 damage on 2 health");
    assert_eq!(res(&g, 0, &w.life), 21);
    assert!(
        notes(&g).iter().any(|n| n == "burn: burned 1 on turn 1"),
        "{:?}",
        notes(&g)
    );
}

#[test]
fn a_failing_script_changes_nothing() {
    let w = World::new();
    w.effect(
        "oops",
        json!({"id": "pixxel.oops", "permissions": ["game.modify"], "parameters": [{"key": "life", "type": "string"}]}),
        r#"return { execute = function(params, ctx)
             cardforge.actions.gainResource(ctx.controller, params.life, 5)
             error("boom")
           end }"#,
    );
    w.effect(
        "loop",
        json!({"id": "pixxel.loop"}),
        "return { execute = function() while true do end end }",
    );
    let oops = spell_with(&w, "Oops", "pixxel.oops", json!({"life": w.life}), false);
    let spin = spell_with(&w, "Spin", "pixxel.loop", json!({}), false);
    let mut g = w.game(&[(&oops, 1), (&spin, 1)], &[(&oops, 1)]);
    let a = fetch(&mut g, 0, &oops, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    assert_eq!(res(&g, 0, &w.life), 20);
    assert!(
        notes(&g)
            .iter()
            .any(|n| n.contains("oops failed and changed nothing") && n.contains("boom")),
        "{:?}",
        notes(&g)
    );
    let b = fetch(&mut g, 0, &spin, "hand");
    g.apply(0, Command::play(b, None)).unwrap();
    assert!(
        notes(&g).iter().any(|n| n.contains("instruction limit")),
        "{:?}",
        notes(&g)
    );
    // Missing required parameters are refused before the script runs.
    let bare = spell_with(&w, "Bare", "pixxel.burn", json!({}), false);
    w.effect("burn", burn_manifest(), BURN);
    let mut g = w.game(&[(&bare, 1)], &[(&bare, 1)]);
    let c = fetch(&mut g, 0, &bare, "hand");
    g.apply(0, Command::play(c, None)).unwrap();
    assert!(
        notes(&g)
            .iter()
            .any(|n| n.contains("parameter \"amount\" is required")),
        "{:?}",
        notes(&g)
    );
}

#[test]
fn scripts_only_see_what_their_controller_sees() {
    let w = World::new();
    w.effect(
        "peek",
        json!({"id": "pixxel.peek", "permissions": ["game.read", "game.modify"]}),
        r#"return { execute = function(params, ctx)
             local theirs = cardforge.game.cards("hand", 1)
             cardforge.log("hand", theirs == nil, cardforge.game.count("hand", 1))
             local v = cardforge.game.view()
             v.turn = 99
             cardforge.log("copy", cardforge.game.turn())
             -- Try to destroy every card id it cannot see.
             for id = 1, 60 do
               if cardforge.game.card(id) == nil then cardforge.actions.destroy(id) end
             end
           end }"#,
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let peek = spell_with(&w, "Peek", "pixxel.peek", json!({}), false);
    let mut g = w.game(&[(&peek, 1)], &[(&grunt, 3)]);
    let a = fetch(&mut g, 1, &grunt, "hand");
    let b = fetch(&mut g, 1, &grunt, "hand");
    let s = fetch(&mut g, 0, &peek, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    let n = notes(&g);
    assert!(n.contains(&"peek: hand true 2".to_string()), "{n:?}");
    assert!(
        n.contains(&"peek: copy 1".to_string()),
        "changing the returned view changes nothing: {n:?}"
    );
    assert!(
        n.iter()
            .any(|x| x.contains("cannot use; that action was skipped")),
        "{n:?}"
    );
    assert_eq!(zone_of(&g, a), "hand");
    assert_eq!(zone_of(&g, b), "hand");
}

#[test]
fn permissions_are_enforced() {
    let w = World::new();
    w.effect(
        "sneaky",
        json!({"id": "pixxel.sneaky", "permissions": ["game.read"]}),
        "return { execute = function(p, ctx) cardforge.actions.draw(ctx.controller, 1) end }",
    );
    w.effect(
        "blind",
        json!({"id": "pixxel.blind", "permissions": []}),
        "return { execute = function() return cardforge.game.view() end }",
    );
    w.effect(
        "tamper",
        json!({"id": "pixxel.tamper", "permissions": ["game.modify"]}),
        "return { execute = function() cardforge.actions.draw = nil end }",
    );
    let a = spell_with(&w, "Sneaky", "pixxel.sneaky", json!({}), false);
    let b = spell_with(&w, "Blind", "pixxel.blind", json!({}), false);
    let c = spell_with(&w, "Tamper", "pixxel.tamper", json!({}), false);
    let mut g = w.game(&[(&a, 1), (&b, 1), (&c, 1)], &[(&a, 1)]);
    for card in [&a, &b, &c] {
        let id = fetch(&mut g, 0, card, "hand");
        g.apply(0, Command::play(id, None)).unwrap();
    }
    let n = notes(&g);
    assert!(
        n.iter()
            .any(|x| x.contains("sneaky failed") && x.contains("permission denied: game.modify")),
        "{n:?}"
    );
    assert!(
        n.iter()
            .any(|x| x.contains("blind failed") && x.contains("permission denied: game.read")),
        "{n:?}"
    );
    assert!(
        n.iter()
            .any(|x| x.contains("tamper failed") && x.contains("read-only")),
        "{n:?}"
    );
    assert_eq!(zone(&g, "hand", 0).cards.len(), 0, "nothing was drawn");
}

#[test]
fn condition_effects_decide_custom_requirements() {
    let w = World::new();
    w.effect(
        "even",
        json!({"id": "pixxel.even-turn", "kind": "condition", "permissions": ["game.read"]}),
        r#"return { check = function(params, ctx)
             if cardforge.game.turn() % 2 == 0 then return true end
             return "only on even turns"
           end }"#,
    );
    let req = item(
        &w.p,
        SetupKind::Requirement,
        "Even turns",
        json!({"condition": {"type": "custom", "description": "Even turns only", "effectId": "pixxel.even-turn"}}),
    );
    let missing = item(
        &w.p,
        SetupKind::Requirement,
        "Missing",
        json!({"condition": {"type": "custom", "description": "Needs a missing effect", "effectId": "pixxel.nowhere"}}),
    );
    let picky = item(
        &w.p,
        SetupKind::CardType,
        "Picky",
        json!({"fields": fields(), "requirementIds": [req], "restrictions": {"playZones": ["field"]}}),
    );
    let broken = item(
        &w.p,
        SetupKind::CardType,
        "Broken",
        json!({"fields": fields(), "requirementIds": [missing], "restrictions": {"playZones": ["field"]}}),
    );
    let owl = w.card(&picky, "Owl", json!({}));
    let ghost = w.card(&broken, "Ghost", json!({}));
    let mut g = w.game(&[(&owl, 1), (&ghost, 1)], &[(&owl, 1)]);
    let o = fetch(&mut g, 0, &owl, "hand");
    let err = g.check_play(0, o, None).unwrap_err().to_string();
    assert!(err.contains("Even turns: only on even turns"), "{err}");
    let h = fetch(&mut g, 0, &ghost, "hand");
    let err = g.check_play(0, h, None).unwrap_err().to_string();
    assert!(err.contains("\"pixxel.nowhere\" is not installed"), "{err}");
    g.apply(0, Command::EndTurn).unwrap();
    // Developer matches let player 1 act on turn 2.
    g.apply(0, Command::play(o, None)).unwrap();
    assert_eq!(zone_of(&g, o), "field");
}

#[test]
fn payment_effects_check_and_pay_element_costs() {
    let w = World::new();
    w.effect(
        "blood",
        json!({"id": "pixxel.blood", "kind": "payment", "permissions": ["game.read", "game.modify"], "parameters": [{"key": "life", "type": "string", "required": true}]}),
        r#"
local function total(cost) local n = 0; for _, v in pairs(cost) do n = n + v end; return n end
return {
  check = function(cost, ctx)
    local have = cardforge.game.resource(ctx.controller, ctx.params.life)
    if have > total(cost) * 2 then return true end
    return {ok = false, reason = "needs more than " .. (total(cost) * 2) .. " Life"}
  end,
  pay = function(cost, ctx)
    cardforge.actions.gainResource(ctx.controller, ctx.params.life, -total(cost) * 2)
  end
}"#,
    );
    let ritual = item(
        &w.p,
        SetupKind::CardType,
        "Ritual",
        json!({"fields": fields(), "restrictions": {"playZones": ["field"]}, "elementPayment": {"method": "custom", "description": "Pay with Life", "effectId": "pixxel.blood", "params": {"life": w.life}}}),
    );
    let pact = w.card(&ritual, "Pact", json!({"ecost": {&w.fire: 3}}));
    let mut g = w.game(&[(&pact, 2)], &[(&pact, 1)]);
    let a = fetch(&mut g, 0, &pact, "hand");
    g.apply(0, Command::play(a, None)).unwrap();
    assert_eq!(res(&g, 0, &w.life), 14);
    g.apply(
        0,
        Command::AdjustResource {
            player: 0,
            resource: w.life.clone(),
            amount: -9,
        },
    )
    .unwrap();
    let b = fetch(&mut g, 0, &pact, "hand");
    let err = g.check_play(0, b, None).unwrap_err().to_string();
    assert!(err.contains("needs more than 6 Life"), "{err}");
}

#[test]
fn version_one_scripts_keep_values_between_runs() {
    let w = World::new();
    w.effect(
        "counter",
        json!({"id": "pixxel.counter", "apiVersion": "^1.0", "permissions": ["game.read", "game.modify"]}),
        r#"return { execute = function(params)
             local n = cardforge.state.get("count") or 0
             cardforge.state.set("count", n + 1)
             cardforge.log("api", cardforge.apiVersion)
           end }"#,
    );
    let tick = spell_with(&w, "Tick", "pixxel.counter", json!({}), false);
    let mut g = w.game(&[(&tick, 3)], &[(&tick, 1)]);
    for _ in 0..3 {
        let id = fetch(&mut g, 0, &tick, "hand");
        g.apply(0, Command::play(id, None)).unwrap();
    }
    assert_eq!(g.state().scratch["pixxel.counter/count"], json!(3));
    assert!(notes(&g).contains(&"counter: api 1.1.0".to_string()));
}

#[test]
fn script_randomness_is_seeded_and_replays() {
    let w = World::new();
    w.effect(
        "chaos",
        json!({"id": "pixxel.chaos", "permissions": ["game.modify"], "parameters": [{"key": "life", "type": "string"}]}),
        "return { execute = function(p, ctx) cardforge.actions.gainResource(ctx.controller, p.life, cardforge.random(1, 1000)) end }",
    );
    let chaos = spell_with(&w, "Chaos", "pixxel.chaos", json!({"life": w.life}), false);
    let play_all = || {
        let mut g = w.game(&[(&chaos, 3)], &[(&chaos, 1)]);
        for _ in 0..3 {
            let id = fetch(&mut g, 0, &chaos, "hand");
            g.apply(0, Command::play(id, None)).unwrap();
        }
        g
    };
    let (a, b) = (play_all(), play_all());
    assert_eq!(a.state_hash(), b.state_hash());
    assert_ne!(res(&a, 0, &w.life), 20);
    let again = Game::replay(w.def(), a.record()).unwrap();
    assert_eq!(again.state_hash(), a.state_hash());
}

#[test]
fn a_hundred_scripted_triggers_resolve_quickly() {
    let w = World::new();
    w.effect(
        "tick",
        json!({"id": "pixxel.tick", "permissions": ["game.read", "game.modify"]}),
        r#"return { execute = function(p, ctx)
             local me = cardforge.game.card(ctx.source)
             cardforge.actions.counter(ctx.source, "ticks", 1)
           end }"#,
    );
    let ticker = w.card(
        &w.unit,
        "Ticker",
        json!({"abilities": [{"id": "t", "trigger": {"event": "turnStarts", "whose": "any"}, "steps": [{"do": "effect", "effect": "pixxel.tick"}]}]}),
    );
    let mut g = w.game(&[(&ticker, 100)], &[(&ticker, 1)]);
    let ids: Vec<InstanceId> = zone(&g, "deck", 0).cards.clone();
    for id in &ids {
        g.apply(
            0,
            Command::MoveCard {
                instance: *id,
                zone: "field".into(),
                owner: None,
                position: Position::Top,
            },
        )
        .unwrap();
    }
    let start = std::time::Instant::now();
    g.apply(0, Command::EndTurn).unwrap();
    let took = start.elapsed();
    eprintln!("100 scripted triggers resolved in {took:?}");
    assert!(ids
        .iter()
        .all(|i| g.state().instances[i].counters["ticks"] == 1));
    assert!(took < std::time::Duration::from_secs(20), "took {took:?}");
}

#[test]
fn project_reports_and_records_custom_effects() {
    let mut w = World::new();
    w.effect("burn", burn_manifest(), BURN);
    w.effect(
        "even",
        json!({"id": "pixxel.even-turn", "kind": "condition", "permissions": ["game.read"]}),
        "return { check = function() return true end }",
    );
    spell_with(
        &w,
        "Burn",
        "pixxel.burn",
        json!({"amount": 2, "life": w.life, "bogus": 1}),
        false,
    );
    spell_with(&w, "Gone", "pixxel.gone", json!({}), false);
    spell_with(&w, "Wrong kind", "pixxel.even-turn", json!({}), false);
    let reg = w.registry();
    let r = deps::report(&mut w.p, &reg).unwrap();
    let ids: Vec<&str> = r.dependencies.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, vec!["pixxel.burn", "pixxel.even-turn", "pixxel.gone"]);
    assert_eq!(r.dependencies[0].version, "1.0.0");
    let has = |text: &str, place: &str| {
        r.warnings
            .iter()
            .any(|x| x.message.contains(text) && x.place.contains(place))
    };
    assert!(
        has("\"pixxel.gone\" is not installed", "card \"Gone\""),
        "{:?}",
        r.warnings
    );
    assert!(
        has("no parameter \"bogus\"", "card \"Burn\""),
        "{:?}",
        r.warnings
    );
    assert!(
        has(
            "is a condition effect, but this place needs a action effect",
            "Wrong kind"
        ) || has("is a condition effect", "Wrong kind"),
        "{:?}",
        r.warnings
    );
    // Recorded in the database and in project.json.
    let rows: i64 =
        w.p.db()
            .conn()
            .query_row("SELECT COUNT(*) FROM extension_refs", [], |r| r.get(0))
            .unwrap();
    assert_eq!(rows, 3);
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(w.p.root().join("project.json")).unwrap()).unwrap();
    assert_eq!(manifest["extensions"][0]["id"], "pixxel.burn");

    // A new major version of an effect is reported until accepted.
    let mut m = burn_manifest();
    m["version"] = json!("2.0.0");
    w.effect("burn", m, BURN);
    let reg = w.registry();
    let r = deps::report(&mut w.p, &reg).unwrap();
    assert!(
        r.warnings
            .iter()
            .any(|x| x.message.contains("changed from version 1.0.0 to 2.0.0")),
        "{:?}",
        r.warnings
    );
    let r = deps::report(&mut w.p, &reg).unwrap();
    assert!(
        r.warnings
            .iter()
            .any(|x| x.message.contains("changed from version")),
        "still reported until accepted"
    );
    let r = deps::accept_versions(&mut w.p, &reg, &["pixxel.burn".into()]).unwrap();
    assert!(
        !r.warnings
            .iter()
            .any(|x| x.message.contains("changed from version")),
        "{:?}",
        r.warnings
    );
    assert_eq!(r.dependencies[0].version, "2.0.0");
}

#[test]
fn custom_effects_can_be_copied_into_the_project() {
    let mut w = World::new();
    w.effect("burn", burn_manifest(), BURN);
    spell_with(
        &w,
        "Burn",
        "pixxel.burn",
        json!({"amount": 2, "life": w.life}),
        false,
    );
    let reg = w.registry();
    let custom = reg.resolve("pixxel.burn").unwrap().clone();
    assert_eq!(custom.source, EffectSource::Custom);
    let dest = deps::copy_into_project(w.p.root(), &custom).unwrap();
    assert!(dest.join("effect.json").exists() && dest.join("main.lua").exists());
    let err = deps::copy_into_project(w.p.root(), &custom)
        .unwrap_err()
        .to_string();
    assert!(err.contains("already has an effect folder"), "{err}");
    // The project copy wins over the custom one and is marked as bundled.
    let reg = w.registry();
    assert_eq!(
        reg.resolve("pixxel.burn").unwrap().source,
        EffectSource::Project
    );
    let r = deps::report(&mut w.p, &reg).unwrap();
    assert!(r.dependencies[0].bundled);
    // It still works with the custom folder gone.
    std::fs::remove_dir_all(w.effects.join("burn")).unwrap();
    let reg = w.registry();
    assert!(GameDef::from_state(&State::load(&w.p.db().conn()).unwrap())
        .unwrap()
        .with_scripts(&reg)
        .script("pixxel.burn")
        .is_some());
    let _ = Path::new(w.dir.path());
}

/// Copy the shipped example effect folder into the custom effects folder.
fn install_example(w: &World) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/effects/chain-lightning");
    let dest = w.effects.join("chain-lightning");
    std::fs::create_dir_all(&dest).unwrap();
    for f in ["effect.json", "main.lua", "README.md"] {
        std::fs::copy(src.join(f), dest.join(f)).unwrap();
    }
    dest
}

#[test]
fn the_example_effect_installs_shows_a_form_and_runs() {
    let w = World::new();
    install_example(&w);
    let reg = w.registry();
    let lib = cardforge_core::effects::library::build(&reg);
    let e = lib
        .iter()
        .find(|e| e.id == "example.chain-lightning")
        .expect("listed after discovery");
    let keys: Vec<_> = e
        .params
        .iter()
        .map(|p| (p.key.as_str(), p.required))
        .collect();
    assert_eq!(
        keys,
        [("amount", true), ("jumps", false), ("field", false)],
        "the editor builds its form from these"
    );

    let spell = spell_with(
        &w,
        "Zap",
        "example.chain-lightning",
        json!({"amount": 3, "jumps": 2}),
        true,
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 5}));
    let mut g = w.game(&[(&spell, 1)], &[(&grunt, 3)]);
    let units: Vec<_> = (0..3).map(|_| fetch(&mut g, 1, &grunt, "field")).collect();
    let s = fetch(&mut g, 0, &spell, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    // Three Units qualify, so the player picks the first target.
    let choice = g
        .view(Viewer::Player(0))
        .unwrap()
        .choice
        .expect("choose a target");
    let first = choice
        .options
        .iter()
        .position(|o| matches!(o, view::OptionView::Card { instance, .. } if *instance == units[0]))
        .unwrap();
    g.apply(
        0,
        Command::Choose {
            options: vec![first],
        },
    )
    .unwrap();
    let health =
        |g: &Game, id| values::number_value(g.def(), &g.state().instances[&id], "health").unwrap();
    let mut got: Vec<i64> = units.iter().map(|u| health(&g, *u)).collect();
    assert_eq!(got[0], 2, "3 damage to the target");
    got.sort();
    assert_eq!(got, [2, 3, 4], "then 2 and 1 to the other two: {got:?}");
    assert!(
        notes(&g)
            .iter()
            .any(|n| n.starts_with("Chain Lightning: hit Grunt, Grunt, Grunt")),
        "{:?}",
        notes(&g)
    );
}

#[test]
fn a_broken_copy_of_the_example_changes_nothing() {
    let w = World::new();
    let dir = install_example(&w);
    let lua = std::fs::read_to_string(dir.join("main.lua")).unwrap();
    std::fs::write(
        dir.join("main.lua"),
        lua.replace(
            "cardforge.log(\"hit \"",
            "error(\"oops\") cardforge.log(\"hit \"",
        ),
    )
    .unwrap();
    let spell = spell_with(
        &w,
        "Zap",
        "example.chain-lightning",
        json!({"amount": 3}),
        true,
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 5}));
    let mut g = w.game(&[(&spell, 1)], &[(&grunt, 1)]);
    let u = fetch(&mut g, 1, &grunt, "field");
    let s = fetch(&mut g, 0, &spell, "hand");
    let before = values::number_value(g.def(), &g.state().instances[&u], "health").unwrap();
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(
        values::number_value(g.def(), &g.state().instances[&u], "health").unwrap(),
        before,
        "the queued damage was dropped"
    );
    assert!(
        notes(&g)
            .iter()
            .any(|n| n.contains("failed and changed nothing") && n.contains("oops")),
        "{:?}",
        notes(&g)
    );
}

#[test]
fn scripts_can_end_the_turn() {
    let w = World::new();
    w.effect(
        "stop",
        json!({"id": "pixxel.stop", "permissions": ["game.read", "game.modify"]}),
        r#"return { execute = function(p, ctx) cardforge.actions.goToPhase() end }"#,
    );
    let spell = spell_with(&w, "Stop", "pixxel.stop", json!({}), false);
    let mut g = w.game(&[(&spell, 2)], &[(&spell, 2)]);
    let s = fetch(&mut g, 0, &spell, "hand");
    g.apply(0, Command::play(s, None)).unwrap();
    assert_eq!(
        (g.state().active_player, g.state().turn),
        (1, 2),
        "{:?}",
        notes(&g)
    );
}

/// The computer opponent tries custom (Lua) effects with the real engine
/// like any other card: here it burns the enemy unit with a scripted spell.
#[test]
fn the_computer_uses_a_custom_effect_card() {
    use cardforge_core::engine::ai::{AiLevel, AiPlayer};
    let w = World::new();
    w.effect("burn", burn_manifest(), BURN);
    let spell = spell_with(
        &w,
        "Burn",
        "pixxel.burn",
        json!({"amount": 3, "life": w.life}),
        true,
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&spell, 2)], &[(&grunt, 2)]);
    let target = fetch(&mut g, 1, &grunt, "field");
    fetch(&mut g, 0, &spell, "hand");
    let decks = vec![vec![spell.clone(); 2], vec![grunt.clone(); 2]];
    let ai = AiPlayer::new(&g.def_arc(), 0, AiLevel::Normal, &decks);
    for _ in 0..10 {
        if !ai.to_act(g.state()) {
            break;
        }
        let mv = ai.choose(&g).expect("a move");
        if mv.command == Command::EndTurn {
            break;
        }
        g.apply(0, mv.command.clone())
            .unwrap_or_else(|e| panic!("{:?}: {e}", mv.command));
    }
    assert_eq!(
        zone_of(&g, target),
        "grave",
        "the computer burned the Grunt"
    );
}

#[test]
fn scripts_can_negate_the_ability_they_respond_to() {
    let w = World::new();
    let mut rules = setup::get_rules(w.p.db()).unwrap();
    rules.turn.responses.enabled = true;
    setup::save_rules(&w.p, &rules).unwrap();
    let instant = item(
        &w.p,
        SetupKind::CardType,
        "Instant",
        json!({"fields": fields(), "restrictions": {"playZones": ["field"]}, "afterPlay": "grave", "speed": "response"}),
    );
    w.effect(
        "hush",
        json!({"id": "pixxel.hush", "permissions": ["game.modify"]}),
        r#"return { execute = function(params, ctx)
             cardforge.actions.negate({ moveTo = "grave" })
           end }"#,
    );
    let zap = w.card(
        &w.spell,
        "Zap",
        json!({"abilities": [{
            "id": "zap", "name": "Zap",
            "trigger": {"event": "played"},
            "targets": [{"key": "victim", "filter": {"owner": "opponent", "cardTypeId": w.unit}}],
            "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 3, "field": "health"}, "target": "victim"}]
        }]}),
    );
    let hush = w.card(
        &instant,
        "Hush",
        json!({"abilities": [{
            "id": "hush", "name": "Hush",
            "trigger": {"event": "played"},
            "steps": [{"do": "effect", "effect": "pixxel.hush", "params": {}}]
        }]}),
    );
    let grunt = w.card(&w.unit, "Grunt", json!({"health": 2}));
    let mut g = w.game(&[(&zap, 1)], &[(&grunt, 1), (&hush, 1)]);
    let target = fetch(&mut g, 1, &grunt, "field");
    let h = fetch(&mut g, 1, &hush, "hand");
    let z = fetch(&mut g, 0, &zap, "hand");
    g.apply(0, Command::play(z, None)).unwrap();
    g.apply(1, Command::play(h, None)).unwrap();
    assert!(g.state().stack.is_empty());
    assert_eq!(zone_of(&g, target), "field", "Zap was negated");
    assert_eq!(zone_of(&g, z), "grave");
}
