//! The `cardforge` scripting API, version 1 (proof of concept).
//!
//! Phase 1 exposes a deliberately small surface against an in-memory key/value
//! test state. Phase 5 replaces the state with the real game engine while
//! keeping the same rules: scripts read through the API and *request* changes,
//! which the engine validates and applies after the script succeeds.

use super::{Permissions, Sandbox, ScriptError, API_VERSION};
use mlua::{LuaSerdeExt, MultiValue, Table, Value};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

const MAX_LOG_ENTRIES: usize = 200;
const MAX_LOG_CHARS: usize = 1000;
const MAX_ACTIONS: usize = 1000;

/// A change requested by a script.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    SetValue {
        key: String,
        value: serde_json::Value,
    },
}

/// Result of a successful effect run.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectRun {
    pub actions: Vec<Action>,
    pub logs: Vec<String>,
    pub instructions_used: u64,
}

/// The test game state used by the proof of concept.
pub type TestState = BTreeMap<String, serde_json::Value>;

struct Session {
    state: TestState,
    actions: RefCell<Vec<Action>>,
    logs: RefCell<Vec<String>>,
    rng: Cell<u64>,
}

/// Deterministic xorshift64* generator (seeded by the engine).
fn next_random(state: &Cell<u64>) -> u64 {
    let mut x = state.get().max(1);
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    state.set(x);
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn build_api(sb: &Sandbox, perms: &Permissions, session: Rc<Session>) -> mlua::Result<Table> {
    let lua = sb.lua();
    let api = lua.create_table()?;
    api.raw_set("apiVersion", API_VERSION)?;

    let s = session.clone();
    api.raw_set(
        "log",
        lua.create_function(move |_, args: MultiValue| {
            let mut logs = s.logs.borrow_mut();
            if logs.len() >= MAX_LOG_ENTRIES {
                return Ok(());
            }
            let parts: Vec<String> = args
                .iter()
                .map(|v| match v {
                    Value::String(s) => s.to_string_lossy(),
                    Value::Integer(i) => i.to_string(),
                    Value::Number(n) => n.to_string(),
                    Value::Boolean(b) => b.to_string(),
                    Value::Nil => "nil".into(),
                    other => format!("<{}>", other.type_name()),
                })
                .collect();
            logs.push(parts.join(" ").chars().take(MAX_LOG_CHARS).collect());
            Ok(())
        })?,
    )?;

    let s = session.clone();
    api.raw_set(
        "random",
        lua.create_function(move |_, (lo, hi): (i64, i64)| {
            if hi < lo {
                return Err(mlua::Error::RuntimeError(
                    "random: max is less than min".into(),
                ));
            }
            let span = (hi - lo) as u64 + 1;
            Ok(lo + (next_random(&s.rng) % span) as i64)
        })?,
    )?;

    let state = lua.create_table()?;
    let denier = sb.denier();
    let can_read = perms.contains("game.read");
    let s = session.clone();
    state.raw_set(
        "get",
        lua.create_function(move |lua, key: String| {
            if !can_read {
                return Err(denier.deny("game.read"));
            }
            match s.state.get(&key) {
                Some(v) => lua.to_value(v),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    let denier = sb.denier();
    let can_modify = perms.contains("game.modify");
    let s = session;
    state.raw_set(
        "set",
        lua.create_function(move |lua, (key, value): (String, Value)| {
            if !can_modify {
                return Err(denier.deny("game.modify"));
            }
            let v: serde_json::Value = match value {
                Value::Boolean(_) | Value::Integer(_) | Value::Number(_) | Value::String(_) => {
                    lua.from_value(value)?
                }
                other => {
                    return Err(mlua::Error::RuntimeError(format!(
                        "state.set: value must be a number, string or boolean, not {}",
                        other.type_name()
                    )))
                }
            };
            let mut actions = s.actions.borrow_mut();
            if actions.len() >= MAX_ACTIONS {
                return Err(mlua::Error::RuntimeError(
                    "too many actions requested".into(),
                ));
            }
            actions.push(Action::SetValue { key, value: v });
            Ok(())
        })?,
    )?;
    api.raw_set("state", sb.freeze(state)?)?;
    sb.freeze(api)
}

/// Load and execute an effect script: `return { execute = function(params) ... end }`.
/// Nothing is applied to `state`; the caller applies the returned actions.
pub fn run_effect(
    sb: &Sandbox,
    chunk_name: &str,
    source: &str,
    perms: &Permissions,
    params: &serde_json::Value,
    state: &TestState,
    seed: u64,
) -> Result<EffectRun, ScriptError> {
    let session = Rc::new(Session {
        state: state.clone(),
        actions: RefCell::new(Vec::new()),
        logs: RefCell::new(Vec::new()),
        rng: Cell::new(seed),
    });
    let api = build_api(sb, perms, session.clone()).map_err(super::runtime)?;
    let effect = sb.load_effect(chunk_name, source, api)?;
    let mut used = sb.instructions_used();
    let exec: mlua::Function = effect.raw_get("execute").map_err(super::runtime)?;
    let lua_params = sb.lua().to_value(params).map_err(super::runtime)?;
    sb.call_limited(&exec, MultiValue::from_vec(vec![lua_params]))?;
    used += sb.instructions_used();
    let actions = session.actions.borrow().clone();
    let logs = session.logs.borrow().clone();
    Ok(EffectRun {
        actions,
        logs,
        instructions_used: used,
    })
}

/// Run a bare chunk with the API available (tests and diagnostics).
pub fn run_chunk_with_api(
    sb: &Sandbox,
    chunk_name: &str,
    source: &str,
    perms: &Permissions,
    state: &TestState,
) -> Result<(Value, Vec<Action>, Vec<String>), ScriptError> {
    let session = Rc::new(Session {
        state: state.clone(),
        actions: RefCell::new(Vec::new()),
        logs: RefCell::new(Vec::new()),
        rng: Cell::new(1),
    });
    let api = build_api(sb, perms, session.clone()).map_err(super::runtime)?;
    let v = sb.run_chunk(chunk_name, source, api)?;
    let actions = session.actions.borrow().clone();
    let logs = session.logs.borrow().clone();
    Ok((v, actions, logs))
}

/// Apply actions to the test state (the engine's job in later phases).
pub fn apply(state: &mut TestState, actions: &[Action]) {
    for a in actions {
        match a {
            Action::SetValue { key, value } => {
                state.insert(key.clone(), value.clone());
            }
        }
    }
}
