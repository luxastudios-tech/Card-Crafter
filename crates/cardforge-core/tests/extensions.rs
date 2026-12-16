//! Extension discovery and manifest validation.

use cardforge_core::extensions::{self, EffectSource, EffectStatus, Registry};
use cardforge_core::scripting::{api, Limits, Sandbox};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/effects")
}

fn official() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../builtin/effects")
}

fn registry() -> Registry {
    let sb = Sandbox::new(Limits::default()).unwrap();
    extensions::discover(
        &[
            (EffectSource::Official, official()),
            (EffectSource::Project, fixtures().join("project")),
            (EffectSource::Custom, fixtures().join("custom")),
        ],
        &sb,
    )
}

fn by_folder<'a>(r: &'a Registry, name: &str) -> &'a extensions::DiscoveredEffect {
    r.effects
        .iter()
        .find(|e| e.folder.file_name().unwrap() == name)
        .unwrap_or_else(|| panic!("{name} not discovered"))
}

fn errors(r: &Registry, name: &str) -> String {
    by_folder(r, name).errors.join(" | ")
}

#[test]
fn official_effect_is_valid() {
    let r = registry();
    let e = by_folder(&r, "debug-log");
    assert_eq!(e.status, EffectStatus::Valid, "{:?}", e.errors);
    assert!(e.active);
    assert_eq!(e.source, EffectSource::Official);
}

#[test]
fn good_custom_effect_is_valid() {
    let r = registry();
    let e = by_folder(&r, "good-chain");
    assert_eq!(e.status, EffectStatus::Valid, "{:?}", e.errors);
    let m = e.manifest.as_ref().unwrap();
    assert_eq!(m.parameters.len(), 3);
    assert_eq!(m.permissions, vec!["game.read", "game.modify"]);
}

#[test]
fn broken_effects_are_listed_with_reasons() {
    let r = registry();
    let cases = [
        ("bad-json", "effect.json"),
        ("missing-entry", "not found"),
        ("syntax-error", "syntax error"),
        ("reserved-ns", "reserved"),
        ("traversal", "relative path inside"),
        ("no-manifest", "not found"),
        ("no-execute", "no execute function"),
    ];
    for (folder, expected) in cases {
        let e = by_folder(&r, folder);
        assert_eq!(e.status, EffectStatus::Invalid, "{folder}");
        assert!(!e.active, "{folder} must not be active");
        let msg = errors(&r, folder);
        assert!(
            msg.contains(expected),
            "{folder}: expected \"{expected}\" in \"{msg}\""
        );
    }
}

#[test]
fn manifest_field_rules_are_checked() {
    let r = registry();
    let msg = errors(&r, "bad-params");
    for expected in [
        "semantic version",
        "unknown permission",
        "default must be an integer",
        "declared twice",
        "non-empty choices",
        "min is greater than max",
    ] {
        assert!(
            msg.contains(expected),
            "expected \"{expected}\" in \"{msg}\""
        );
    }
}

#[test]
fn future_api_is_incompatible_not_invalid() {
    let r = registry();
    let e = by_folder(&r, "future-api");
    assert_eq!(e.status, EffectStatus::Incompatible);
    assert!(errors(&r, "future-api").contains("needs scripting API ^2.0"));
    assert!(!e.active);
}

#[test]
fn duplicate_ids_resolve_by_source_then_version_and_are_reported() {
    let r = registry();
    // pixxel.chain-lightning exists in project (1.1.0) and custom (1.2.0, 1.0.0).
    let active = r.resolve("pixxel.chain-lightning").unwrap();
    assert_eq!(
        active.source,
        EffectSource::Project,
        "project-bundled copy beats global custom"
    );
    let c = r
        .conflicts
        .iter()
        .find(|c| c.id == "pixxel.chain-lightning")
        .unwrap();
    assert_eq!(c.folders.len(), 3);
    assert_eq!(
        r.available()
            .filter(|e| e.id.as_deref() == Some("pixxel.chain-lightning"))
            .count(),
        1
    );
}

#[test]
fn highest_version_wins_within_one_source() {
    let sb = Sandbox::new(Limits::default()).unwrap();
    let r = extensions::discover(&[(EffectSource::Custom, fixtures().join("custom"))], &sb);
    let e = r.resolve("pixxel.chain-lightning").unwrap();
    assert_eq!(e.version.as_deref(), Some("1.2.0"));
}

#[test]
fn missing_source_folder_is_empty_not_an_error() {
    let sb = Sandbox::new(Limits::default()).unwrap();
    let r = extensions::discover(
        &[(EffectSource::Custom, PathBuf::from("/definitely/not/here"))],
        &sb,
    );
    assert!(r.effects.is_empty());
}

#[test]
fn replaces_alias_resolves_old_ids() {
    let d = tempfile::tempdir().unwrap();
    let off = d.path().join("official/chain");
    std::fs::create_dir_all(&off).unwrap();
    std::fs::write(
        off.join("effect.json"),
        r#"{ "manifestVersion": 1, "id": "cardforge.chain-lightning", "name": "Chain Lightning", "version": "2.0.0",
             "apiVersion": "^1.0", "entry": "main.lua", "replaces": ["pixxel.chain-lightning"] }"#,
    )
    .unwrap();
    std::fs::write(off.join("main.lua"), "return { execute = function() end }").unwrap();
    let sb = Sandbox::new(Limits::default()).unwrap();
    let r = extensions::discover(&[(EffectSource::Official, d.path().join("official"))], &sb);
    assert_eq!(
        r.resolve("pixxel.chain-lightning").unwrap().id.as_deref(),
        Some("cardforge.chain-lightning")
    );
}

#[test]
fn reload_picks_up_newly_installed_effect() {
    let d = tempfile::tempdir().unwrap();
    let sb = Sandbox::new(Limits::default()).unwrap();
    let src = [(EffectSource::Custom, d.path().to_path_buf())];
    assert!(extensions::discover(&src, &sb).effects.is_empty());
    let f = d.path().join("new-effect");
    std::fs::create_dir(&f).unwrap();
    std::fs::write(f.join("effect.json"), r#"{ "manifestVersion": 1, "id": "me.new", "name": "New", "version": "0.1.0", "apiVersion": "^1.0", "entry": "main.lua" }"#).unwrap();
    std::fs::write(f.join("main.lua"), "return { execute = function() end }").unwrap();
    let r = extensions::discover(&src, &sb);
    assert_eq!(r.counts(), (1, 0, 0));
}

#[test]
fn discovered_effect_runs_in_the_sandbox() {
    let r = registry();
    let e = r.resolve("cardforge.debug-log").unwrap();
    let m = e.manifest.as_ref().unwrap();
    let src = std::fs::read_to_string(e.folder.join(&m.entry)).unwrap();
    let sb = Sandbox::new(Limits::default()).unwrap();
    let perms = m.permissions.iter().cloned().collect();
    let out = api::run_effect(
        &sb,
        &m.id,
        &src,
        &perms,
        &serde_json::json!({"message": "hi"}),
        &Default::default(),
        1,
    )
    .unwrap();
    assert_eq!(out.logs, vec!["hi".to_string()]);
}

#[test]
fn condition_effects_cannot_ask_to_modify_the_game() {
    let d = tempfile::tempdir().unwrap();
    let sb = Sandbox::new(Limits::default()).unwrap();
    let write = |folder: &str, manifest: &str, lua: &str| {
        let f = d.path().join(folder);
        std::fs::create_dir(&f).unwrap();
        std::fs::write(f.join("effect.json"), manifest).unwrap();
        std::fs::write(f.join("main.lua"), lua).unwrap();
    };
    write(
        "greedy",
        r#"{ "manifestVersion": 1, "id": "me.greedy", "name": "Greedy", "version": "1.0.0", "apiVersion": "^1.1", "entry": "main.lua", "kind": "condition", "permissions": ["game.read", "game.modify"] }"#,
        "return { check = function() return true end }",
    );
    write(
        "payer",
        r#"{ "manifestVersion": 1, "id": "me.payer", "name": "Payer", "version": "1.0.0", "apiVersion": "^1.1", "entry": "main.lua", "kind": "payment", "permissions": ["game.read", "game.modify"] }"#,
        "return { check = function() return true end, pay = function() end }",
    );
    let r = extensions::discover(&[(EffectSource::Custom, d.path().to_path_buf())], &sb);
    assert!(
        errors(&r, "greedy").contains("remove the \"game.modify\" permission"),
        "{}",
        errors(&r, "greedy")
    );
    assert_eq!(
        by_folder(&r, "payer").status,
        EffectStatus::Valid,
        "{}",
        errors(&r, "payer")
    );
}

#[test]
fn effect_library_lists_builtins_then_usable_lua_effects() {
    use cardforge_core::effects::library::{build, LibrarySource};
    let r = registry();
    let lib = build(&r);
    assert_eq!(lib[0].id, "cardforge.damage");
    assert!(
        lib.iter()
            .take_while(|e| e.source == LibrarySource::Builtin)
            .count()
            >= 20
    );
    let damage = &lib[0];
    assert_eq!(damage.targets, "cardsOrPlayers");
    let amount = damage.params.iter().find(|p| p.key == "amount").unwrap();
    assert!(amount.required && amount.kind == "integer" && amount.min == Some(0.0));
    // The project copy wins over the custom one with the same id.
    let chain: Vec<_> = lib
        .iter()
        .filter(|e| e.id == "pixxel.chain-lightning")
        .collect();
    assert_eq!(chain.len(), 1);
    assert_eq!(chain[0].source, LibrarySource::Project);
    assert!(lib
        .iter()
        .any(|e| e.id == "cardforge.debug-log" && e.source == LibrarySource::Official));
    // Broken effects are not offered.
    assert!(!lib
        .iter()
        .any(|e| e.id.contains("future") || e.id.starts_with("bad")));
    // Lua parameters map onto editor kinds.
    let sb = Sandbox::new(Limits::default()).unwrap();
    let custom_only =
        extensions::discover(&[(EffectSource::Custom, fixtures().join("custom"))], &sb);
    let lib = build(&custom_only);
    let chain = lib
        .iter()
        .find(|e| e.id == "pixxel.chain-lightning")
        .unwrap();
    assert_eq!(chain.source, LibrarySource::Custom);
    assert_eq!(chain.targets, "cardsOrPlayers");
    let element = chain.params.iter().find(|p| p.key == "element").unwrap();
    assert_eq!(
        (element.kind.as_str(), element.options.len()),
        ("choice", 2)
    );
    let jumps = chain.params.iter().find(|p| p.key == "jumps").unwrap();
    assert_eq!((jumps.min, jumps.max), (Some(1.0), Some(5.0)));
}
