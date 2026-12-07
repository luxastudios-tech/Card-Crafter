//! Lua sandbox restrictions. Every escape attempt must fail.

use cardforge_core::scripting::api::{self, Action, TestState};
use cardforge_core::scripting::{Limits, Permissions, Sandbox, ScriptError};
use std::time::Duration;

fn sb() -> Sandbox {
    Sandbox::new(Limits::default()).unwrap()
}

fn perms(p: &[&str]) -> Permissions {
    p.iter().map(|s| s.to_string()).collect()
}

/// Run a chunk; the value is rendered to text while the Lua state is alive.
fn run(src: &str) -> Result<String, ScriptError> {
    let s = sb();
    api::run_chunk_with_api(
        &s,
        "test",
        src,
        &perms(&["game.read", "game.modify"]),
        &TestState::new(),
    )
    .map(|r| match r.0 {
        mlua::Value::String(s) => s.to_str().unwrap().to_string(),
        other => format!("{other:?}"),
    })
}

fn run_str(src: &str) -> String {
    run(src).unwrap()
}

#[test]
fn basic_lua_works() {
    assert_eq!(
        run_str("return string.upper('ok') .. tostring(1 + 2)"),
        "OK3"
    );
    assert_eq!(
        run_str("local t = {3,1,2}; table.sort(t); return table.concat(t, ',')"),
        "1,2,3"
    );
    assert_eq!(run_str("return ('abc'):rep(2)"), "abcabc");
    assert_eq!(run_str("return tostring(math.floor(3.7))"), "3");
    assert_eq!(
        run_str("local co = coroutine.wrap(function() coroutine.yield('y') end); return co()"),
        "y"
    );
}

#[test]
fn dangerous_globals_are_absent() {
    for name in [
        "io",
        "os",
        "package",
        "require",
        "debug",
        "load",
        "loadstring",
        "dofile",
        "loadfile",
        "collectgarbage",
        "rawset",
        "rawget",
        "_G",
    ] {
        assert_eq!(
            run_str(&format!("return type({name})")),
            "nil",
            "{name} must not be reachable"
        );
    }
    assert_eq!(run_str("return type(string.dump)"), "nil");
    assert_eq!(run_str("return type(math.random)"), "nil");
}

#[test]
fn cannot_open_files_or_run_commands() {
    for src in [
        "return io.open('x.txt', 'w')",
        "return os.execute('echo hacked')",
        "return os.remove('important')",
        "return require('socket')",
        "return package.loadlib('evil.dll', 'f')",
        "return dofile('C:/Windows/win.ini')",
        "return load('return 1')()",
        "return debug.getregistry()",
    ] {
        assert!(run(src).is_err(), "{src} should fail");
    }
}

#[test]
fn bytecode_is_rejected() {
    let s = sb();
    let bytecode = "\x1bLua\x54\x00garbage";
    assert!(matches!(
        s.check_syntax("bc", bytecode),
        Err(ScriptError::Syntax { .. })
    ));
    // Even via an escaped string handed to a loader, there is no loader.
    assert!(run("return load(\"\\27Lua\")").is_err());
}

#[test]
fn infinite_loop_hits_instruction_limit() {
    assert_eq!(
        run("while true do end").unwrap_err(),
        ScriptError::InstructionLimit
    );
}

#[test]
fn pcall_cannot_swallow_limit() {
    let src = "while true do pcall(function() while true do end end) end";
    assert_eq!(run(src).unwrap_err(), ScriptError::InstructionLimit);
    let src = "local ok = pcall(function() while true do end end); return 'escaped'";
    assert_eq!(run(src).unwrap_err(), ScriptError::InstructionLimit);
    let src = "xpcall(function() while true do end end, function() end); return 'escaped'";
    assert_eq!(run(src).unwrap_err(), ScriptError::InstructionLimit);
}

#[test]
fn coroutine_loop_is_limited_too() {
    let src = "local co = coroutine.create(function() while true do end end); coroutine.resume(co); return 'escaped'";
    assert!(run(src).is_err());
}

#[test]
fn wall_clock_limit_applies() {
    let s = Sandbox::new(Limits {
        instructions: u64::MAX,
        wall_clock: Duration::from_millis(50),
        ..Limits::default()
    })
    .unwrap();
    let r = api::run_chunk_with_api(&s, "t", "while true do end", &perms(&[]), &TestState::new());
    assert_eq!(r.unwrap_err(), ScriptError::TimeLimit);
}

#[test]
fn memory_limit_stops_huge_allocations() {
    assert_eq!(
        run("local s = string.rep('x', 1024 * 1024 * 1024); return #s").unwrap_err(),
        ScriptError::MemoryLimit
    );
    let src = "local t = {} for i = 1, 1e9 do t[i] = {i, i, i} end";
    let e = run(src).unwrap_err();
    assert!(
        matches!(e, ScriptError::MemoryLimit | ScriptError::InstructionLimit),
        "{e:?}"
    );
    let src = "local ok = pcall(string.rep, 'x', 1024*1024*1024); return 'escaped'";
    assert_eq!(run(src).unwrap_err(), ScriptError::MemoryLimit);
}

#[test]
fn sandbox_recovers_after_limit() {
    let s = sb();
    let p = perms(&[]);
    assert!(api::run_chunk_with_api(&s, "a", "while true do end", &p, &TestState::new()).is_err());
    let (v, _, _) =
        api::run_chunk_with_api(&s, "b", "return 'fine'", &p, &TestState::new()).unwrap();
    assert_eq!(v.as_string().unwrap().to_str().unwrap(), "fine");
    drop(v);
}

#[test]
fn api_and_libraries_are_read_only() {
    for src in [
        "cardforge.log = nil",
        "cardforge.state.set = function() end",
        "string.upper = function() return 'pwned' end",
        "math.pi = 3",
        "setmetatable(cardforge, {})",
        "getmetatable('').__index = {}",
    ] {
        assert!(run(src).is_err(), "{src} should fail");
    }
    assert_eq!(
        run_str("return tostring(getmetatable(cardforge))"),
        "locked"
    );
    assert_eq!(run_str("return tostring(getmetatable(''))"), "false");
}

#[test]
fn effects_do_not_share_globals() {
    let s = sb();
    let p = perms(&[]);
    api::run_chunk_with_api(
        &s,
        "a",
        "leaked = 'secret'; string_backup = string",
        &p,
        &TestState::new(),
    )
    .unwrap();
    let (v, _, _) =
        api::run_chunk_with_api(&s, "b", "return type(leaked)", &p, &TestState::new()).unwrap();
    assert_eq!(v.as_string().unwrap().to_str().unwrap(), "nil");
    drop(v);
}

#[test]
fn gc_finalizers_are_refused() {
    assert!(run("setmetatable({}, { __gc = function() while true do end end })").is_err());
    assert!(run("setmetatable({}, { __index = function() return 1 end })").is_ok());
}

#[test]
fn pathological_patterns_are_refused() {
    assert!(
        run("return string.find(string.rep('a', 20000), 'a')").is_err(),
        "subject too long"
    );
    assert!(
        run("return ('a'):find(string.rep('a', 200))").is_err(),
        "pattern too long"
    );
    assert!(
        run("return string.rep('a', 5000):find('.-.-.-.-b')").is_err(),
        "too many repetitions"
    );
    assert!(
        run("return ('a'):rep(5000):match('.-.-.-b')").is_err(),
        "method syntax is limited too"
    );
    assert_eq!(run_str("return (string.match('card-42', '%d+'))"), "42");
}

#[test]
fn permissions_are_enforced() {
    let s = sb();
    let mut state = TestState::new();
    state.insert("hp".into(), 10.into());
    let r = api::run_chunk_with_api(
        &s,
        "t",
        "return cardforge.state.get('hp')",
        &perms(&[]),
        &state,
    );
    assert_eq!(
        r.unwrap_err(),
        ScriptError::PermissionDenied {
            permission: "game.read".into()
        }
    );
    let r = api::run_chunk_with_api(
        &s,
        "t",
        "cardforge.state.set('hp', 1)",
        &perms(&["game.read"]),
        &state,
    );
    assert_eq!(
        r.unwrap_err(),
        ScriptError::PermissionDenied {
            permission: "game.modify".into()
        }
    );
    let r = api::run_chunk_with_api(
        &s,
        "t",
        "return pcall(cardforge.state.set, 'hp', 1)",
        &perms(&["game.read"]),
        &state,
    );
    assert!(
        r.is_err() || r.unwrap().1.is_empty(),
        "no action recorded without permission"
    );
}

#[test]
fn effect_runs_and_requests_actions_without_mutating_state() {
    let s = sb();
    let mut state = TestState::new();
    state.insert("hp".into(), 10.into());
    let src = r#"
        return {
          execute = function(params)
            local hp = cardforge.state.get("hp")
            cardforge.log("dealing", params.amount)
            cardforge.state.set("hp", hp - params.amount)
          end
        }
    "#;
    let run = api::run_effect(
        &s,
        "test.damage",
        src,
        &perms(&["game.read", "game.modify"]),
        &serde_json::json!({ "amount": 3 }),
        &state,
        42,
    )
    .unwrap();
    assert_eq!(
        run.actions,
        vec![Action::SetValue {
            key: "hp".into(),
            value: 7.into()
        }]
    );
    assert_eq!(run.logs, vec!["dealing 3".to_string()]);
    assert_eq!(state["hp"], 10, "scripts never mutate state directly");
    api::apply(&mut state, &run.actions);
    assert_eq!(state["hp"], 7);
}

#[test]
fn failed_effect_produces_no_actions() {
    let s = sb();
    let src = "return { execute = function() cardforge.state.set('hp', 0); error('boom') end }";
    let r = api::run_effect(
        &s,
        "t",
        src,
        &perms(&["game.modify"]),
        &serde_json::json!({}),
        &TestState::new(),
        1,
    );
    match r.unwrap_err() {
        ScriptError::Runtime { message } => assert!(message.contains("boom"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn effect_must_return_execute_function() {
    let s = sb();
    let r = api::run_effect(
        &s,
        "t",
        "return 5",
        &perms(&[]),
        &serde_json::json!({}),
        &TestState::new(),
        1,
    );
    assert!(matches!(r.unwrap_err(), ScriptError::InvalidEffect { .. }));
}

#[test]
fn random_is_seeded_and_deterministic() {
    let s = sb();
    let src = "return { execute = function() for i = 1, 5 do cardforge.log(cardforge.random(1, 6)) end end }";
    let a = api::run_effect(
        &s,
        "t",
        src,
        &perms(&[]),
        &serde_json::json!({}),
        &TestState::new(),
        99,
    )
    .unwrap();
    let b = api::run_effect(
        &s,
        "t",
        src,
        &perms(&[]),
        &serde_json::json!({}),
        &TestState::new(),
        99,
    )
    .unwrap();
    let c = api::run_effect(
        &s,
        "t",
        src,
        &perms(&[]),
        &serde_json::json!({}),
        &TestState::new(),
        100,
    )
    .unwrap();
    assert_eq!(a.logs, b.logs);
    assert_ne!(a.logs, c.logs);
    assert!(a
        .logs
        .iter()
        .all(|v| (1..=6).contains(&v.parse::<i64>().unwrap())));
}

#[test]
fn syntax_errors_are_reported_with_location() {
    let s = sb();
    match s
        .check_syntax("my.effect/main.lua", "return {")
        .unwrap_err()
    {
        ScriptError::Syntax { message } => {
            assert!(message.contains("my.effect/main.lua"), "{message}")
        }
        other => panic!("{other:?}"),
    }
}
