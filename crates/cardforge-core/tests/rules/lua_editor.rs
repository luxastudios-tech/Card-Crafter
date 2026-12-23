//! Writing custom effects inside Homebrew: starters, saving safely, and
//! trying unsaved code on a pretend board.

use crate::world::*;
use cardforge_core::engine::tryout::{self, ScriptTrial, TryScript};
use cardforge_core::engine::*;
use cardforge_core::extensions::authoring::{self, EffectDraft, Places, SaveEffect};
use cardforge_core::extensions::starters::starters;
use cardforge_core::extensions::{self, EffectManifest, EffectSource, Registry};
use cardforge_core::scripting::{Limits, Sandbox};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn details(id: &str, extra: Value) -> Value {
    let mut m = json!({"manifestVersion": 1, "id": id, "name": "Test", "version": "1.0.0",
        "apiVersion": "^1.1", "entry": "main.lua", "permissions": ["game.read", "game.modify"]});
    for (k, v) in extra.as_object().unwrap() {
        m[k] = v.clone();
    }
    m
}

fn filled() -> World {
    let w = World::new();
    for (name, power) in [("Ant", 1), ("Bear", 2), ("Cat", 3), ("Dog", 4)] {
        w.card(&w.unit, name, json!({"power": power}));
    }
    w.card(&w.spell, "Bolt", json!({}));
    w
}

fn try_it(w: &World, manifest: Value, code: &str, ask: Value) -> Result<ScriptTrial, String> {
    let m: EffectManifest = serde_json::from_value(manifest).unwrap();
    let mut ask: TryScript = serde_json::from_value(ask).unwrap();
    ask.seed = 5;
    tryout::try_script(
        w.def().as_ref().clone(),
        Script::from_manifest(&m, code.into()),
        &ask,
    )
    .map_err(|e| e.to_string())
}

fn act(code: &str) -> String {
    format!("return {{ execute = function(params, ctx)\n{code}\nend }}")
}

#[test]
fn every_starter_is_valid_and_works() {
    let w = filled();
    let sandbox = Sandbox::new(Limits::default()).unwrap();
    for mut s in starters(Some(&w.def())) {
        assert!(!s.code.contains("{{"), "{}: {}", s.id, s.code);
        s.manifest["id"] = json!(format!("me.{}", s.id));
        let problems = authoring::check(&s.manifest, &s.code, EffectSource::Custom, &sandbox);
        assert!(problems.is_empty(), "{}: {problems:?}", s.id);
        for target in ["theirCard", "none"] {
            let t = try_it(
                &w,
                s.manifest.clone(),
                &s.code,
                json!({"target": target, "params": defaults(&s.manifest)}),
            )
            .unwrap();
            assert_eq!(t.error, None, "{} on {target}", s.id);
            assert!(t.instructions < t.instruction_limit);
        }
    }
    // Usable names without a project too.
    assert!(starters(None).iter().all(|s| !s.code.contains("{{")));
}

fn defaults(m: &Value) -> Value {
    m["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["key"].as_str().unwrap().to_string(), p["default"].clone()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

#[test]
fn a_test_run_shows_what_changed_and_what_was_asked_for() {
    let w = filled();
    let t = try_it(
        &w,
        details("me.hit", json!({})),
        &act("cardforge.log('hello')\ncardforge.actions.modify(ctx.targets, 'power', 5)\nerror('stop')"),
        json!({"target": "yourCard", "params": {}}),
    )
    .unwrap();
    assert!(t.error.unwrap().message.contains("stop"));
    assert_eq!(t.logs, ["hello"]);
    assert_eq!(t.requests.len(), 1, "the request made before it failed");
    assert_eq!(t.before, t.after);

    let t = try_it(
        &w,
        details("me.hit", json!({"parameters": [{"key": "res", "type": "string"}]})),
        &act("cardforge.log('hello')\ncardforge.actions.modify(ctx.targets, 'power', 5)\ncardforge.actions.gainResource(0, params.res, 2)"),
        json!({"target": "yourCard", "params": {"res": w.mana}}),
    )
    .unwrap();
    assert_eq!(t.error, None);
    assert_eq!(t.requests.len(), 2);
    let field = |v: &MatchView| -> Vec<i64> {
        v.zones
            .iter()
            .find(|z| z.zone == "field" && z.owner == Some(0))
            .unwrap()
            .cards
            .as_ref()
            .unwrap()
            .iter()
            .map(|c| c.values["power"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(field(&t.before), [1, 2, 3]);
    assert_eq!(field(&t.after), [1, 7, 3]);
    assert!(!t.happened.is_empty());
    assert!(!t.happened.iter().any(|l| l.contains("hello")));
}

#[test]
fn errors_say_which_line_and_endless_code_is_stopped() {
    let w = filled();
    let m = || details("me.bad", json!({}));
    let t = try_it(
        &w,
        m(),
        &act("cardforge.log('one')\nlocal x = nil\nx.y = 1"),
        json!({}),
    )
    .unwrap();
    let e = t.error.unwrap();
    assert_eq!(e.line, Some(4), "{e:?}");
    assert!(e.message.contains("attempt to index"), "{e:?}");
    assert_eq!(t.logs, ["one"]);

    let t = try_it(&w, m(), "return {\n execute = function(\n}", json!({})).unwrap();
    assert_eq!(t.error.unwrap().line, Some(3));

    let t = try_it(&w, m(), &act("while true do end"), json!({"times": 10})).unwrap();
    assert!(t.error.unwrap().message.contains("instruction limit"));
}

#[test]
fn state_lasts_between_repeated_test_runs_and_checks_answer() {
    let w = filled();
    let t = try_it(
        &w,
        details("me.count", json!({})),
        &act("local n = (cardforge.state.get('n') or 0) + 1\ncardforge.state.set('n', n)\ncardforge.log(n)"),
        json!({"times": 3}),
    )
    .unwrap();
    assert_eq!(t.logs, ["1", "2", "3"]);

    let t = try_it(
        &w,
        details("me.no", json!({"kind": "condition", "permissions": []})),
        "return { check = function() return 'not today' end }",
        json!({}),
    )
    .unwrap();
    assert_eq!(
        (t.allowed, t.reason.as_deref()),
        (Some(false), Some("not today"))
    );
}

#[test]
fn the_pretend_board_is_quiet_and_needs_a_card() {
    let w = World::new();
    assert!(try_it(&w, details("me.x", json!({})), &act(""), json!({}))
        .unwrap_err()
        .contains("at least one card"));
    // Abilities and mulligans do not run while the board is laid out, but
    // do afterwards.
    w.card(
        &w.unit,
        "Loud",
        json!({"power": 1, "abilities": [
            {"id": "a", "trigger": {"event": "entersZone", "zone": "field", "source": {"who": "this"}}, "steps": [counts("came", json!(1))]},
        ]}),
    );
    let g = tryout::board(&w.def(), &Default::default(), 1).unwrap();
    assert!(g.state().log.is_empty());
    assert_eq!(zone(&g, "field", 0).cards.len(), 1);
    assert_eq!(zone(&g, "hand", 1).cards.len(), 3);
    let mut g = g;
    let id = zone(&g, "hand", 0).cards[0];
    g.apply(
        0,
        Command::MoveCard {
            instance: id,
            zone: "field".into(),
            owner: None,
            position: Position::Top,
        },
    )
    .unwrap();
    assert_eq!(counter(&g, id, "came"), 1);
}

struct Desk {
    _dir: tempfile::TempDir,
    places: Places,
    sandbox: Sandbox,
}

impl Desk {
    fn new() -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let places = Places {
            custom: root.join("CustomEffects"),
            project: Some(root.join("game/effects")),
        };
        Desk {
            _dir: dir,
            places,
            sandbox: Sandbox::new(Limits::default()).unwrap(),
        }
    }

    fn registry(&self) -> Registry {
        extensions::discover(
            &[
                (EffectSource::Project, self.places.project.clone().unwrap()),
                (EffectSource::Custom, self.places.custom.clone()),
            ],
            &self.sandbox,
        )
    }

    fn save(&self, ask: Value) -> Result<PathBuf, String> {
        let ask: SaveEffect = serde_json::from_value(ask).unwrap();
        authoring::save(&self.places, &self.registry(), &ask, &self.sandbox)
            .map_err(|e| e.to_string())
    }

    fn open(&self, folder: &Path) -> EffectDraft {
        authoring::open(&self.places, &self.registry(), folder, &self.sandbox).unwrap()
    }
}

#[test]
fn saving_never_loses_or_replaces_other_work() {
    let d = Desk::new();
    let good = act("");
    let folder = d
        .save(json!({"manifest": details("me.first", json!({"x-note": "kept"})), "code": good}))
        .unwrap();
    let open = d.open(&folder);
    assert!(open.mine && open.problems.is_empty() && open.earlier.is_empty());
    assert_eq!(open.manifest["x-note"], "kept");

    // The same id cannot be made twice, in either place.
    for project in [false, true] {
        let e = d
            .save(json!({"manifest": details("me.first", json!({})), "code": good, "inProject": project}))
            .unwrap_err();
        assert!(e.contains("already installed"), "{e}");
    }

    let change = |code: &str, extra: Value| {
        let mut v = json!({"folder": folder, "manifest": details("me.first", json!({"version": "1.0.1"})),
            "code": code, "stamp": d.open(&folder).stamp});
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        d.save(v)
    };
    // Broken code is only saved on purpose.
    assert!(change("return {", json!({}))
        .unwrap_err()
        .contains("syntax"));
    change("return {", json!({"unfinished": true})).unwrap();
    assert_eq!(d.open(&folder).problems.len(), 1);
    assert!(change(&good, json!({"stamp": "old"}))
        .unwrap_err()
        .contains("changed outside"));
    assert!(
        change(&good, json!({"manifest": details("me.other", json!({}))}))
            .unwrap_err()
            .contains("keeps its id")
    );
    change(&act("-- third"), json!({})).unwrap();

    // Both earlier versions can be read back, newest first.
    let open = d.open(&folder);
    assert_eq!(open.earlier.len(), 2);
    assert!(!open.earlier[0].saved_at.is_empty());
    let (m, code) = authoring::read_earlier(&d.places, &folder, &open.earlier[1].id).unwrap();
    assert_eq!((m["version"].as_str(), code), (Some("1.0.0"), good.clone()));
    assert!(m.get("x-replacedAt").is_none());
    assert!(authoring::read_earlier(&d.places, &folder, "../me.first").is_err());
    // Backups are not effects.
    assert_eq!(d.registry().effects.len(), 1);

    for _ in 0..25 {
        let n = d.open(&folder).stamp;
        change(&act(&format!("-- {n}")), json!({})).unwrap();
    }
    assert_eq!(d.open(&folder).earlier.len(), 20);
}

#[test]
fn other_peoples_effects_are_taken_over_on_purpose_only() {
    let d = Desk::new();
    let theirs = d.places.custom.join("friend");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(
        theirs.join("effect.json"),
        details("friend.fx", json!({})).to_string(),
    )
    .unwrap();
    std::fs::write(theirs.join("main.lua"), act("")).unwrap();
    let open = d.open(&theirs);
    assert!(!open.mine);
    let ask = json!({"folder": theirs, "manifest": open.manifest, "code": act("-- mine"), "stamp": open.stamp});
    assert!(d
        .save(ask.clone())
        .unwrap_err()
        .contains("was not made here"));
    let mut own = ask;
    own["takeOver"] = json!(true);
    d.save(own).unwrap();
    assert!(d.open(&theirs).mine);
    assert_eq!(d.open(&theirs).earlier.len(), 1);
}

#[test]
fn only_effect_folders_can_be_saved_to() {
    let d = Desk::new();
    let outside = d.places.custom.parent().unwrap().join("elsewhere");
    for f in [&outside, &d.places.custom.join("in/side")] {
        std::fs::create_dir_all(f).unwrap();
        std::fs::write(
            f.join("effect.json"),
            details("me.x", json!({})).to_string(),
        )
        .unwrap();
        std::fs::write(f.join("main.lua"), act("")).unwrap();
        let e = d
            .save(json!({"folder": f, "manifest": details("me.x", json!({})), "code": act(""), "takeOver": true}))
            .unwrap_err();
        assert!(
            e.contains("cannot be changed") || e.contains("can be changed here"),
            "{e}"
        );
    }
    for (field, value) in [("entry", "../evil.lua"), ("id", "cardforge.mine")] {
        assert!(d
            .save(json!({"manifest": details("me.x", json!({field: value})), "code": act("")}))
            .is_err());
    }
    #[cfg(unix)]
    {
        let link = d.places.custom.join("link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        assert!(d
            .save(json!({"folder": link, "manifest": details("me.x", json!({})), "code": act(""), "takeOver": true}))
            .is_err());
    }
}
