//! Custom (Lua) effects in a match: scripting API 1.1.
//!
//! A script never touches the match. It reads a per-player view (the
//! controller's, so hidden cards stay hidden) through `cardforge.game`,
//! and queues actions through `cardforge.actions`. The engine applies the
//! queued actions only if the whole script succeeded, through the same
//! built-in effects abilities use, so a script can do nothing a built-in
//! effect cannot. Randomness comes from the match's seeded generator.
//!
//! One Lua state is created per command, the first time a script runs, and
//! each run gets a fresh environment.

use super::def::GameDef;
use super::types::*;
use super::view::{self, Viewer};
use crate::extensions::manifest::{check_value, EffectKind, ParameterSpec};
use crate::extensions::EffectManifest;
use crate::scripting::{Limits, Permissions, Sandbox, ScriptError};
use mlua::serde::SerializeOptions;
use mlua::{Lua, LuaSerdeExt, MultiValue, Table, Value as LuaValue};
use serde_json::{json, Map, Value};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

const MAX_LOG_ENTRIES: usize = 200;
const MAX_LOG_CHARS: usize = 1000;
const MAX_ACTIONS: usize = 1000;
/// Key under which an attach action's host is passed to the built-in effect.
pub(crate) const ONTO_KEY: &str = "__onto";

/// A custom effect's manifest details and source, loaded into the game
/// definition so matches replay without reading files again.
#[derive(Debug, Clone)]
pub struct Script {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: EffectKind,
    pub permissions: Permissions,
    pub parameters: Vec<ParameterSpec>,
    pub entry: String,
    pub source: String,
}

impl Script {
    pub fn from_manifest(m: &EffectManifest, source: String) -> Script {
        Script {
            id: m.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            kind: m.kind,
            permissions: m.permissions.iter().cloned().collect(),
            parameters: m.parameters.clone(),
            entry: m.entry.clone(),
            source,
        }
    }

    /// Parameters with defaults filled in, checked against the manifest.
    pub fn prepare_params(&self, given: &Map<String, Value>) -> Result<Map<String, Value>, String> {
        let mut out = Map::new();
        for p in &self.parameters {
            match given
                .get(&p.key)
                .filter(|v| !v.is_null())
                .or(p.default.as_ref())
            {
                Some(v) => {
                    check_value(p, v).map_err(|e| format!("parameter \"{}\" {e}", p.key))?;
                    out.insert(p.key.clone(), v.clone());
                }
                None if p.required => return Err(format!("parameter \"{}\" is required", p.key)),
                None => {}
            }
        }
        Ok(out)
    }
}

/// The match's Lua state, created on first use.
#[derive(Default)]
pub(crate) struct LuaHost {
    cell: OnceCell<Result<Sandbox, String>>,
    /// Set by test runs: keeps what the latest run logged and asked for,
    /// also when it failed.
    trace: Option<RefCell<Option<Rc<Session>>>>,
}

/// What a traced run did before it ended (or failed).
#[derive(Debug, Default)]
pub(crate) struct Trace {
    pub logs: Vec<String>,
    pub actions: Vec<QueuedAction>,
    pub instructions: u64,
}

impl LuaHost {
    pub(crate) fn traced() -> LuaHost {
        LuaHost {
            trace: Some(RefCell::default()),
            ..Default::default()
        }
    }

    pub(crate) fn trace(&self) -> Trace {
        let Some(s) = self.trace.as_ref().and_then(|t| t.borrow_mut().take()) else {
            return Trace::default();
        };
        let out = Trace {
            logs: s.logs.borrow().clone(),
            actions: s.actions.borrow().clone(),
            instructions: self.get().map(|sb| sb.instructions_used()).unwrap_or(0),
        };
        out
    }

    fn get(&self) -> Result<&Sandbox, String> {
        self.cell
            .get_or_init(|| Sandbox::new(Limits::deterministic()).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|e| e.clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Call {
    /// Action effect: `execute(params, ctx)`.
    Execute,
    /// Condition effect: `check(params, ctx)`.
    Check,
    /// Payment effect: `check(cost, ctx)`.
    PayCheck,
    /// Payment effect: `pay(cost, ctx)`.
    Pay,
}

/// What a script runs with.
#[derive(Debug, Clone, Default)]
pub(crate) struct ScriptCtx {
    pub controller: usize,
    pub source: Option<InstanceId>,
    pub trigger_card: Option<InstanceId>,
    pub trigger_player: Option<usize>,
    /// What the step acts on.
    pub targets: Vec<TargetValue>,
    /// The ability's named target groups.
    pub groups: BTreeMap<String, Vec<TargetValue>>,
    /// Element cost being paid (payment effects).
    pub cost: Vec<(String, i64)>,
    /// Cards the player chose to pay with (payment effects).
    pub payment: Vec<InstanceId>,
    /// The stack entry the running ability responds to (`actions.negate`).
    pub responds_to: Option<u32>,
}

/// An action a script asked for: a built-in effect on some targets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QueuedAction {
    pub effect: &'static str,
    pub params: Map<String, Value>,
    pub targets: Vec<TargetValue>,
    /// For attach: the card to attach to.
    pub onto: Option<InstanceId>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Outcome {
    pub actions: Vec<QueuedAction>,
    pub scratch: Vec<(String, Value)>,
    pub logs: Vec<String>,
    /// For checks: the answer and an optional reason.
    pub verdict: Option<(bool, Option<String>)>,
}

struct Session {
    controller: usize,
    view: Option<Value>,
    prefix: String,
    scratch: BTreeMap<String, Value>,
    writes: RefCell<Vec<(String, Value)>>,
    actions: RefCell<Vec<QueuedAction>>,
    logs: RefCell<Vec<String>>,
    rng: Cell<u64>,
}

fn next_random(state: &Cell<u64>) -> u64 {
    let mut x = state.get().max(1);
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    state.set(x);
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn rt(msg: impl Into<String>) -> mlua::Error {
    mlua::Error::RuntimeError(msg.into())
}

fn opts() -> SerializeOptions {
    SerializeOptions::new()
        .serialize_none_to_null(false)
        .serialize_unit_to_null(false)
}

fn to_lua(lua: &Lua, v: &Value) -> mlua::Result<LuaValue> {
    lua.to_value_with(v, opts())
}

fn target_json(t: &TargetValue) -> Value {
    match t {
        TargetValue::Card { instance } => json!({"kind": "card", "id": instance}),
        TargetValue::Player { player } => json!({"kind": "player", "id": player}),
    }
}

/// Read card or player targets from a script argument: a card number, a
/// `{kind, id}` table, or a list of those.
fn parse_targets(v: &LuaValue, out: &mut Vec<TargetValue>, depth: usize) -> mlua::Result<()> {
    match v {
        LuaValue::Integer(i) if *i >= 0 => out.push(TargetValue::Card {
            instance: *i as InstanceId,
        }),
        LuaValue::Number(n) if *n >= 0.0 && n.fract() == 0.0 => out.push(TargetValue::Card {
            instance: *n as InstanceId,
        }),
        LuaValue::Table(t) => {
            let kind: Option<String> = t.raw_get("kind")?;
            match kind.as_deref() {
                Some("card") => out.push(TargetValue::Card {
                    instance: t.raw_get::<i64>("id")?.max(0) as InstanceId,
                }),
                Some("player") => out.push(TargetValue::Player {
                    player: t.raw_get::<i64>("id")?.max(0) as usize,
                }),
                Some(other) => return Err(rt(format!("unknown target kind \"{other}\""))),
                None if depth < 2 => {
                    for item in t.clone().sequence_values::<LuaValue>() {
                        parse_targets(&item?, out, depth + 1)?;
                    }
                }
                None => {
                    return Err(rt(
                        "targets can be a card number, {kind, id} or a list of those",
                    ))
                }
            }
        }
        LuaValue::Nil => {}
        other => return Err(rt(format!("a target cannot be a {}", other.type_name()))),
    }
    Ok(())
}

fn parse_player(v: &LuaValue) -> mlua::Result<TargetValue> {
    match v {
        LuaValue::Integer(i) if *i >= 0 => Ok(TargetValue::Player {
            player: *i as usize,
        }),
        LuaValue::Table(t) if t.raw_get::<Option<String>>("kind")?.as_deref() == Some("player") => {
            Ok(TargetValue::Player {
                player: t.raw_get::<i64>("id")?.max(0) as usize,
            })
        }
        _ => Err(rt("expected a player number")),
    }
}

fn duration(lua: &Lua, v: &LuaValue) -> mlua::Result<Option<Value>> {
    Ok(match v {
        LuaValue::Nil => None,
        LuaValue::String(s) => Some(json!({"type": s.to_str()?.to_string()})),
        LuaValue::Table(_) => Some(lua.from_value(v.clone())?),
        _ => return Err(rt("a duration is a name such as \"endOfTurn\" or a table such as {type = \"turns\", turns = 2}")),
    })
}

fn table_map(lua: &Lua, v: &LuaValue) -> mlua::Result<Map<String, Value>> {
    match v {
        LuaValue::Nil => Ok(Map::new()),
        LuaValue::Table(_) => match lua.from_value::<Value>(v.clone())? {
            Value::Object(m) => Ok(m),
            Value::Array(a) if a.is_empty() => Ok(Map::new()),
            _ => Err(rt("expected a table of named options")),
        },
        _ => Err(rt("expected a table of named options")),
    }
}

/// Run one call of a custom effect. Nothing in the match changes here.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    host: &LuaHost,
    def: &GameDef,
    s: &MatchState,
    script: &Script,
    call: Call,
    params: &Map<String, Value>,
    ctx: &ScriptCtx,
    seed: u64,
) -> Result<Outcome, String> {
    let expected = match call {
        Call::Execute => EffectKind::Action,
        Call::Check => EffectKind::Condition,
        Call::PayCheck | Call::Pay => EffectKind::Payment,
    };
    if script.kind != expected {
        return Err(format!(
            "\"{}\" is a {} effect, but this place needs a {} effect",
            script.name,
            script.kind.word(),
            expected.word()
        ));
    }
    let params = script.prepare_params(params)?;
    let sb = host.get()?;
    let can_read = script.permissions.contains("game.read");
    let can_modify = script.permissions.contains("game.modify") && call != Call::PayCheck;
    let prefix = format!("{}/", script.id);
    let session = Rc::new(Session {
        controller: ctx.controller,
        view: if can_read {
            let mut v =
                serde_json::to_value(view::build_board(def, s, Viewer::Player(ctx.controller)))
                    .unwrap_or(Value::Null);
            if let Some(o) = v.as_object_mut() {
                o.remove("log");
            }
            Some(v)
        } else {
            None
        },
        scratch: s
            .scratch
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        prefix,
        writes: RefCell::new(vec![]),
        actions: RefCell::new(vec![]),
        logs: RefCell::new(vec![]),
        rng: Cell::new(seed),
    });
    if let Some(t) = &host.trace {
        *t.borrow_mut() = Some(session.clone());
    }
    let api = build_api(sb, session.clone(), can_read, can_modify)
        .map_err(|e| format!("could not prepare the script: {e}"))?;
    let chunk = format!("{}/{}", script.id, script.entry);
    let module = sb
        .load_module(&chunk, &script.source, api, script.kind.functions())
        .map_err(|e| e.to_string())?;
    let lua = sb.lua();
    let mut ctx_json = json!({
        "controller": ctx.controller,
        "effect": script.id,
        "targets": ctx.targets.iter().map(target_json).collect::<Vec<_>>(),
        "groups": ctx.groups.iter().map(|(k, v)| (k.clone(), Value::Array(v.iter().map(target_json).collect()))).collect::<Map<String, Value>>(),
    });
    let o = ctx_json.as_object_mut().expect("object");
    if let Some(x) = ctx.source {
        o.insert("source".into(), json!(x));
    }
    if let Some(x) = ctx.trigger_card {
        o.insert("trigger".into(), json!(x));
    }
    if let Some(x) = ctx.trigger_player {
        o.insert("triggerPlayer".into(), json!(x));
    }
    let first = if matches!(call, Call::PayCheck | Call::Pay) {
        o.insert("params".into(), Value::Object(params.clone()));
        o.insert("payment".into(), json!(ctx.payment));
        Value::Object(
            ctx.cost
                .iter()
                .map(|(e, n)| (e.clone(), json!(n)))
                .collect(),
        )
    } else {
        Value::Object(params)
    };
    let err = |e: mlua::Error| format!("could not prepare the script: {e}");
    let args = MultiValue::from_vec(vec![
        to_lua(lua, &first).map_err(err)?,
        to_lua(lua, &ctx_json).map_err(err)?,
    ]);
    let name = match call {
        Call::Execute => "execute",
        Call::Check | Call::PayCheck => "check",
        Call::Pay => "pay",
    };
    let f: mlua::Function = module.raw_get(name).map_err(|e| e.to_string())?;
    let result = sb
        .call_limited(&f, args)
        .map_err(|e: ScriptError| e.to_string())?;
    let verdict = if matches!(call, Call::Check | Call::PayCheck) {
        // call_limited keeps only the first value; a reason comes from a
        // table result {ok, reason} or a string (false with a reason).
        match result {
            LuaValue::Boolean(b) => Some((b, None)),
            LuaValue::String(r) => Some((false, Some(r.to_string_lossy()))),
            LuaValue::Table(t) => {
                let ok: bool = t
                    .raw_get::<Option<bool>>("ok")
                    .ok()
                    .flatten()
                    .unwrap_or(false);
                let reason: Option<String> = t.raw_get::<Option<String>>("reason").ok().flatten();
                Some((ok, reason))
            }
            other => {
                return Err(format!(
                    "check must return true or false, not {}",
                    other.type_name()
                ))
            }
        }
    } else {
        None
    };
    let out = Outcome {
        actions: session.actions.borrow().clone(),
        scratch: session.writes.borrow().clone(),
        logs: session.logs.borrow().clone(),
        verdict,
    };
    Ok(out)
}

fn build_api(
    sb: &Sandbox,
    session: Rc<Session>,
    can_read: bool,
    can_modify: bool,
) -> mlua::Result<Table> {
    let lua = sb.lua();
    let api = lua.create_table()?;
    api.raw_set("apiVersion", crate::scripting::API_VERSION)?;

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
                    LuaValue::String(s) => s.to_string_lossy(),
                    LuaValue::Integer(i) => i.to_string(),
                    LuaValue::Number(n) => n.to_string(),
                    LuaValue::Boolean(b) => b.to_string(),
                    LuaValue::Nil => "nil".into(),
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
                return Err(rt("random: max is less than min"));
            }
            let span = (hi as i128 - lo as i128 + 1) as u128;
            Ok((lo as i128 + (next_random(&s.rng) as u128 % span) as i128) as i64)
        })?,
    )?;

    // ---------------------------------------------------------------- state (1.0)
    let state = lua.create_table()?;
    let (d, s) = (sb.denier(), session.clone());
    state.raw_set(
        "get",
        lua.create_function(move |lua, key: String| {
            if !can_read {
                return Err(d.deny("game.read"));
            }
            let full = format!("{}{key}", s.prefix);
            let v = s
                .writes
                .borrow()
                .iter()
                .rev()
                .find(|(k, _)| *k == full)
                .map(|(_, v)| v.clone())
                .or_else(|| s.scratch.get(&full).cloned());
            match v {
                Some(v) => to_lua(lua, &v),
                None => Ok(LuaValue::Nil),
            }
        })?,
    )?;
    let (d, s) = (sb.denier(), session.clone());
    state.raw_set(
        "set",
        lua.create_function(move |lua, (key, value): (String, LuaValue)| {
            if !can_modify {
                return Err(d.deny("game.modify"));
            }
            let v: Value = match value {
                LuaValue::Boolean(_)
                | LuaValue::Integer(_)
                | LuaValue::Number(_)
                | LuaValue::String(_) => lua.from_value(value)?,
                other => {
                    return Err(rt(format!(
                        "state.set: value must be a number, string or boolean, not {}",
                        other.type_name()
                    )))
                }
            };
            if key.len() > 100 {
                return Err(rt("state.set: keys can be at most 100 characters"));
            }
            let mut w = s.writes.borrow_mut();
            if w.len() >= MAX_ACTIONS {
                return Err(rt("too many actions requested"));
            }
            w.push((format!("{}{key}", s.prefix), v));
            Ok(())
        })?,
    )?;
    api.raw_set("state", sb.freeze(state)?)?;

    // ---------------------------------------------------------------- game (1.1, read)
    let game = lua.create_table()?;
    let reader = |f: ReadFn| {
        let (d, s) = (sb.denier(), session.clone());
        lua.create_function(move |lua, args: MultiValue| {
            if !can_read {
                return Err(d.deny("game.read"));
            }
            let view = s
                .view
                .as_ref()
                .ok_or_else(|| rt("the game cannot be read here"))?;
            f(lua, view, args)
        })
    };
    let arg_int = |args: &MultiValue, i: usize| -> Option<i64> {
        match args.get(i) {
            Some(LuaValue::Integer(n)) => Some(*n),
            Some(LuaValue::Number(n)) => Some(*n as i64),
            _ => None,
        }
    };
    let arg_str = |args: &MultiValue, i: usize| -> Option<String> {
        match args.get(i) {
            Some(LuaValue::String(s)) => s.to_str().ok().map(|x| x.to_string()),
            _ => None,
        }
    };
    fn find_card(view: &Value, id: i64) -> Option<&Value> {
        view["zones"]
            .as_array()?
            .iter()
            .filter_map(|z| z["cards"].as_array())
            .flatten()
            .find(|c| c["instance"].as_i64() == Some(id))
    }
    game.raw_set("view", reader(Box::new(|lua, v, _| to_lua(lua, v)))?)?;
    let me = session.controller;
    game.raw_set(
        "me",
        reader(Box::new(move |_, _, _| Ok(LuaValue::Integer(me as i64))))?,
    )?;
    game.raw_set(
        "turn",
        reader(Box::new(|_, v, _| {
            Ok(LuaValue::Integer(v["turn"].as_i64().unwrap_or(0)))
        }))?,
    )?;
    game.raw_set(
        "activePlayer",
        reader(Box::new(|_, v, _| {
            Ok(LuaValue::Integer(v["activePlayer"].as_i64().unwrap_or(0)))
        }))?,
    )?;
    game.raw_set(
        "phase",
        reader(Box::new(|lua, v, _| to_lua(lua, &v["phase"]["id"])))?,
    )?;
    game.raw_set(
        "card",
        reader(Box::new(move |lua, v, args| {
            match arg_int(&args, 0).and_then(|id| find_card(v, id)) {
                Some(c) => to_lua(lua, c),
                None => Ok(LuaValue::Nil),
            }
        }))?,
    )?;
    game.raw_set(
        "value",
        reader(Box::new(move |lua, v, args| {
            let (Some(id), Some(field)) = (arg_int(&args, 0), arg_str(&args, 1)) else {
                return Ok(LuaValue::Nil);
            };
            match find_card(v, id).and_then(|c| c["values"].get(&field)) {
                Some(x) => to_lua(lua, x),
                None => Ok(LuaValue::Nil),
            }
        }))?,
    )?;
    game.raw_set(
        "hasKeyword",
        reader(Box::new(move |_, v, args| {
            let (Some(id), Some(kw)) = (arg_int(&args, 0), arg_str(&args, 1)) else {
                return Ok(LuaValue::Boolean(false));
            };
            let has = find_card(v, id)
                .and_then(|c| c["keywords"].as_array())
                .is_some_and(|k| k.iter().any(|x| x["id"].as_str() == Some(kw.as_str())));
            Ok(LuaValue::Boolean(has))
        }))?,
    )?;
    let zones_of = move |v: &Value, args: &MultiValue| -> Vec<Value> {
        let zone = arg_str(args, 0).unwrap_or_default();
        let owner = arg_int(args, 1);
        v["zones"]
            .as_array()
            .map(|z| {
                z.iter()
                    .filter(|z| {
                        z["zone"].as_str() == Some(zone.as_str())
                            && (owner.is_none()
                                || z["owner"].as_i64() == owner
                                || z["owner"].is_null())
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    };
    game.raw_set(
        "cards",
        reader(Box::new(move |lua, v, args| {
            let zones = zones_of(v, &args);
            if zones.iter().all(|z| z["cards"].is_null()) {
                return Ok(LuaValue::Nil);
            }
            let cards: Vec<Value> = zones
                .iter()
                .filter_map(|z| z["cards"].as_array())
                .flatten()
                .cloned()
                .collect();
            to_lua(lua, &Value::Array(cards))
        }))?,
    )?;
    game.raw_set(
        "count",
        reader(Box::new(move |_, v, args| {
            Ok(LuaValue::Integer(
                zones_of(v, &args)
                    .iter()
                    .map(|z| z["count"].as_i64().unwrap_or(0))
                    .sum(),
            ))
        }))?,
    )?;
    game.raw_set(
        "player",
        reader(Box::new(move |lua, v, args| {
            match arg_int(&args, 0).and_then(|p| v["players"].get(p as usize)) {
                Some(p) => to_lua(lua, p),
                None => Ok(LuaValue::Nil),
            }
        }))?,
    )?;
    for (name, list) in [("resource", "resources"), ("pool", "pools")] {
        game.raw_set(
            name,
            reader(Box::new(move |_, v, args| {
                let (Some(p), Some(id)) = (arg_int(&args, 0), arg_str(&args, 1)) else {
                    return Ok(LuaValue::Nil);
                };
                let n = v["players"]
                    .get(p as usize)
                    .and_then(|x| x[list].as_array())
                    .and_then(|a| a.iter().find(|x| x["id"].as_str() == Some(id.as_str())))
                    .and_then(|x| x["value"].as_i64());
                Ok(n.map(LuaValue::Integer).unwrap_or(LuaValue::Nil))
            }))?,
        )?;
    }
    api.raw_set("game", sb.freeze(game)?)?;

    // ---------------------------------------------------------------- actions (1.1, modify)
    let actions = lua.create_table()?;
    type Builder = fn(&Lua, &MultiValue) -> mlua::Result<ActionArgs>;
    let defs: Vec<(&str, &'static str, Builder)> = vec![
        ("damage", "cardforge.damage", |lua, a| amount_opts(lua, a)),
        ("heal", "cardforge.heal", |lua, a| amount_opts(lua, a)),
        ("modify", "cardforge.modify-value", |lua, a| {
            let mut p = Map::new();
            p.insert(
                "field".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            p.insert(
                "amount".into(),
                lua.from_value(a.get(2).cloned().unwrap_or(LuaValue::Nil))?,
            );
            if let Some(d) = duration(lua, a.get(3).unwrap_or(&LuaValue::Nil))? {
                p.insert("duration".into(), d);
            }
            Ok((cards(a)?, p, None))
        }),
        ("setValue", "cardforge.set-value", |lua, a| {
            let mut p = Map::new();
            p.insert(
                "field".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            p.insert(
                "value".into(),
                lua.from_value(a.get(2).cloned().unwrap_or(LuaValue::Nil))?,
            );
            if let Some(d) = duration(lua, a.get(3).unwrap_or(&LuaValue::Nil))? {
                p.insert("duration".into(), d);
            }
            Ok((cards(a)?, p, None))
        }),
        ("addKeyword", "cardforge.add-keyword", |lua, a| {
            let mut p = Map::new();
            p.insert(
                "keyword".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            p.insert(
                "values".into(),
                Value::Object(table_map(lua, a.get(2).unwrap_or(&LuaValue::Nil))?),
            );
            if let Some(d) = duration(lua, a.get(3).unwrap_or(&LuaValue::Nil))? {
                p.insert("duration".into(), d);
            }
            Ok((cards(a)?, p, None))
        }),
        ("removeKeyword", "cardforge.remove-keyword", |lua, a| {
            let mut p = Map::new();
            p.insert(
                "keyword".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            if let Some(d) = duration(lua, a.get(2).unwrap_or(&LuaValue::Nil))? {
                p.insert("duration".into(), d);
            }
            Ok((cards(a)?, p, None))
        }),
        ("gainResource", "cardforge.modify-resource", |lua, a| {
            player_amount(lua, a, "resource", "add")
        }),
        ("setResource", "cardforge.modify-resource", |lua, a| {
            player_amount(lua, a, "resource", "set")
        }),
        ("gainPool", "cardforge.modify-pool", |lua, a| {
            player_amount(lua, a, "element", "add")
        }),
        ("setPool", "cardforge.modify-pool", |lua, a| {
            player_amount(lua, a, "element", "set")
        }),
        ("draw", "cardforge.draw", |lua, a| {
            let mut p = Map::new();
            if let Some(c) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("count".into(), lua.from_value(c.clone())?);
            }
            Ok((
                vec![parse_player(a.front().unwrap_or(&LuaValue::Nil))?],
                p,
                None,
            ))
        }),
        ("discard", "cardforge.discard", |lua, a| {
            let mut p = Map::new();
            if let Some(c) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("count".into(), lua.from_value(c.clone())?);
            }
            Ok((any_targets(a)?, p, None))
        }),
        ("move", "cardforge.move", |lua, a| {
            let mut p = table_map(lua, a.get(2).unwrap_or(&LuaValue::Nil))?;
            p.insert(
                "to".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            Ok((cards(a)?, p, None))
        }),
        ("destroy", "cardforge.destroy", |_, a| {
            Ok((cards(a)?, Map::new(), None))
        }),
        ("sacrifice", "cardforge.sacrifice", |lua, a| {
            zone_opt(lua, a, "to")
        }),
        ("detach", "cardforge.detach", |lua, a| {
            zone_opt(lua, a, "to")
        }),
        ("shuffle", "cardforge.shuffle", |lua, a| {
            let mut p = Map::new();
            p.insert(
                "zone".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            Ok((
                vec![parse_player(a.front().unwrap_or(&LuaValue::Nil))?],
                p,
                None,
            ))
        }),
        ("createToken", "cardforge.create-token", |lua, a| {
            let mut p = table_map(lua, a.get(2).unwrap_or(&LuaValue::Nil))?;
            p.insert(
                "card".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            Ok((
                vec![parse_player(a.front().unwrap_or(&LuaValue::Nil))?],
                p,
                None,
            ))
        }),
        ("counter", "cardforge.counter", |lua, a| {
            let mut p = Map::new();
            p.insert(
                "name".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            p.insert(
                "amount".into(),
                lua.from_value(a.get(2).cloned().unwrap_or(LuaValue::Nil))?,
            );
            Ok((cards(a)?, p, None))
        }),
        ("tap", "cardforge.tap", |lua, a| {
            let mut p = Map::new();
            if let Some(v) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("mode".into(), lua.from_value(v.clone())?);
            }
            Ok((cards(a)?, p, None))
        }),
        ("turnFace", "cardforge.turn-face", |lua, a| {
            let mut p = Map::new();
            if let Some(v) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("side".into(), lua.from_value(v.clone())?);
            }
            Ok((cards(a)?, p, None))
        }),
        ("flip", "cardforge.flip", |lua, a| {
            let mut p = Map::new();
            if let Some(v) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("side".into(), lua.from_value(v.clone())?);
            }
            Ok((cards(a)?, p, None))
        }),
        ("goToPhase", "cardforge.go-to-phase", |lua, a| {
            let mut p = Map::new();
            if let Some(v) = a.front().filter(|v| !v.is_nil()) {
                p.insert("phase".into(), lua.from_value(v.clone())?);
            }
            Ok((vec![], p, None))
        }),
        ("summon", "cardforge.summon", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("mill", "cardforge.mill", |lua, a| {
            let mut p = table_map(lua, a.get(2).unwrap_or(&LuaValue::Nil))?;
            if let Some(c) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("count".into(), lua.from_value(c.clone())?);
            }
            Ok((
                vec![parse_player(a.front().unwrap_or(&LuaValue::Nil))?],
                p,
                None,
            ))
        }),
        ("extraTurn", "cardforge.extra-turn", |lua, a| {
            let mut p = Map::new();
            if let Some(c) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("count".into(), lua.from_value(c.clone())?);
            }
            Ok((
                vec![parse_player(a.front().unwrap_or(&LuaValue::Nil))?],
                p,
                None,
            ))
        }),
        ("extraPhase", "cardforge.extra-phase", |lua, a| {
            let mut p = Map::new();
            if let Some(v) = a.front().filter(|v| !v.is_nil()) {
                p.insert("phase".into(), lua.from_value(v.clone())?);
            }
            if let Some(c) = a.get(1).filter(|v| !v.is_nil()) {
                p.insert("count".into(), lua.from_value(c.clone())?);
            }
            Ok((vec![], p, None))
        }),
        ("reveal", "cardforge.reveal", |_, a| {
            Ok((cards(a)?, Map::new(), None))
        }),
        ("becomeCopy", "cardforge.become-copy", |lua, a| {
            let mut p = Map::new();
            p.insert(
                "card".into(),
                lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
            );
            Ok((cards(a)?, p, None))
        }),
        ("replace", "cardforge.replace", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("playable", "cardforge.playable", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("protect", "cardforge.protect", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("restrict", "cardforge.restrict", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("trample", "cardforge.trample", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("gainControl", "cardforge.gain-control", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("playCard", "cardforge.play-card", |lua, a| {
            Ok((
                cards(a)?,
                table_map(lua, a.get(1).unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("negate", "cardforge.negate", |lua, a| {
            // Options: { whose = "opponent" | "any", cardType = id, moveTo = zone }.
            Ok((
                vec![],
                table_map(lua, a.front().unwrap_or(&LuaValue::Nil))?,
                None,
            ))
        }),
        ("attach", "cardforge.attach", |_, a| {
            let mut onto = vec![];
            parse_targets(a.get(1).unwrap_or(&LuaValue::Nil), &mut onto, 0)?;
            let Some(TargetValue::Card { instance }) = onto.first().copied() else {
                return Err(rt("attach: give the card to attach to"));
            };
            let mut p = Map::new();
            p.insert("onto".into(), json!(ONTO_KEY));
            Ok((cards(a)?, p, Some(instance)))
        }),
    ];
    for (name, effect, build) in defs {
        let (d, s) = (sb.denier(), session.clone());
        actions.raw_set(
            name,
            lua.create_function(move |lua, args: MultiValue| {
                if !can_modify {
                    return Err(d.deny("game.modify"));
                }
                let (targets, params, onto) =
                    build(lua, &args).map_err(|e| rt(format!("actions.{name}: {}", clean(&e))))?;
                let mut list = s.actions.borrow_mut();
                if list.len() >= MAX_ACTIONS {
                    return Err(rt("too many actions requested"));
                }
                list.push(QueuedAction {
                    effect,
                    params,
                    targets,
                    onto,
                });
                Ok(())
            })?,
        )?;
    }
    api.raw_set("actions", sb.freeze(actions)?)?;
    sb.freeze(api)
}

fn clean(e: &mlua::Error) -> String {
    match e {
        mlua::Error::RuntimeError(m) => m.clone(),
        mlua::Error::CallbackError { cause, .. } => clean(cause),
        other => other.to_string().lines().next().unwrap_or("").to_string(),
    }
}

fn cards(a: &MultiValue) -> mlua::Result<Vec<TargetValue>> {
    let t = any_targets(a)?;
    if t.iter().any(|x| matches!(x, TargetValue::Player { .. })) {
        return Err(rt("this action works on cards, not players"));
    }
    Ok(t)
}

/// Targets, parameters and an optional "onto" card for one queued action.
type ActionArgs = (Vec<TargetValue>, Map<String, Value>, Option<InstanceId>);
/// A read function given the controller's board view.
type ReadFn = Box<dyn Fn(&Lua, &Value, MultiValue) -> mlua::Result<LuaValue>>;

fn any_targets(a: &MultiValue) -> mlua::Result<Vec<TargetValue>> {
    let mut out = vec![];
    parse_targets(a.front().unwrap_or(&LuaValue::Nil), &mut out, 0)?;
    Ok(out)
}

fn amount_opts(lua: &Lua, a: &MultiValue) -> mlua::Result<ActionArgs> {
    let mut p = table_map(lua, a.get(2).unwrap_or(&LuaValue::Nil))?;
    p.insert(
        "amount".into(),
        lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
    );
    Ok((any_targets(a)?, p, None))
}

fn player_amount(lua: &Lua, a: &MultiValue, key: &str, mode: &str) -> mlua::Result<ActionArgs> {
    let mut p = Map::new();
    p.insert(
        key.into(),
        lua.from_value(a.get(1).cloned().unwrap_or(LuaValue::Nil))?,
    );
    p.insert(
        "amount".into(),
        lua.from_value(a.get(2).cloned().unwrap_or(LuaValue::Nil))?,
    );
    p.insert("mode".into(), json!(mode));
    Ok((
        vec![parse_player(a.front().unwrap_or(&LuaValue::Nil))?],
        p,
        None,
    ))
}

fn zone_opt(lua: &Lua, a: &MultiValue, key: &str) -> mlua::Result<ActionArgs> {
    let mut p = Map::new();
    if let Some(z) = a.get(1).filter(|v| !v.is_nil()) {
        p.insert(key.into(), lua.from_value(z.clone())?);
    }
    Ok((cards(a)?, p, None))
}

// ------------------------------------------------------------- applying

use super::effects::Exec;
use super::payment::CustomPay;
use super::{rng, Runner};

impl Runner<'_> {
    /// Run an action effect from an ability step.
    pub(crate) fn run_custom(
        &mut self,
        id: &str,
        params: &Map<String, Value>,
        targets: &[TargetValue],
        ex: &Exec,
    ) {
        let Some(script) = self.def.script(id).cloned() else {
            self.note(format!(
                "Custom effect \"{id}\" is not installed, so it was skipped."
            ));
            return;
        };
        let ctx = ScriptCtx {
            controller: ex.controller,
            source: ex.source,
            trigger_card: ex.trigger_card,
            trigger_player: ex.trigger_player,
            targets: targets.to_vec(),
            groups: ex.targets.clone(),
            responds_to: ex.responds_to,
            ..Default::default()
        };
        let seed = rng::next(&mut self.s.rng);
        match run(
            &self.lua,
            self.def,
            &self.s,
            &script,
            Call::Execute,
            params,
            &ctx,
            seed,
        ) {
            Ok(out) => self.apply_outcome(&script, out, &ctx),
            Err(e) => self.note(format!("{} failed and changed nothing: {e}", script.name)),
        }
    }

    pub(crate) fn run_custom_payment(&mut self, player: usize, c: &CustomPay) {
        let Some(script) = self.def.script(&c.effect_id).cloned() else {
            return;
        };
        let ctx = ScriptCtx {
            controller: player,
            source: Some(c.card),
            cost: c.cost.clone(),
            payment: c.chosen.clone(),
            ..Default::default()
        };
        let seed = rng::next(&mut self.s.rng);
        match run(
            &self.lua,
            self.def,
            &self.s,
            &script,
            Call::Pay,
            &c.params,
            &ctx,
            seed,
        ) {
            Ok(out) => self.apply_outcome(&script, out, &ctx),
            Err(e) => self.note(format!(
                "{} failed while paying and changed nothing: {e}",
                script.name
            )),
        }
    }

    /// Apply what a successful script asked for: log lines, kept values and
    /// actions. A card a script names must be one it was given or one its
    /// controller can see; otherwise that action is skipped.
    pub(crate) fn apply_outcome(&mut self, script: &Script, out: Outcome, ctx: &ScriptCtx) {
        for line in &out.logs {
            self.note(format!("{}: {line}", script.name));
        }
        for (k, v) in out.scratch {
            self.s.scratch.insert(k, v);
        }
        let mut given: Vec<InstanceId> = ctx
            .targets
            .iter()
            .chain(ctx.groups.values().flatten())
            .filter_map(|t| {
                if let TargetValue::Card { instance } = t {
                    Some(*instance)
                } else {
                    None
                }
            })
            .collect();
        given.extend(ctx.source);
        given.extend(ctx.trigger_card);
        given.extend(ctx.payment.iter().copied());
        for a in out.actions {
            let cards = a
                .targets
                .iter()
                .filter_map(|t| {
                    if let TargetValue::Card { instance } = t {
                        Some(*instance)
                    } else {
                        None
                    }
                })
                .chain(a.onto);
            let mut ok = true;
            for c in cards {
                let allowed = self.s.instances.contains_key(&c)
                    && (given.contains(&c)
                        || view::visible(self.def, &self.s, c, Viewer::Player(ctx.controller)));
                if !allowed {
                    ok = false;
                }
            }
            let players_ok = a.targets.iter().all(|t| match t {
                TargetValue::Player { player } => *player < self.s.players.len(),
                TargetValue::Card { .. } => true,
            });
            if !ok || !players_ok {
                self.note(format!(
                    "{} named a card or player it cannot use; that action was skipped.",
                    script.name
                ));
                continue;
            }
            let mut groups = ctx.groups.clone();
            if let Some(o) = a.onto {
                groups.insert(ONTO_KEY.into(), vec![TargetValue::Card { instance: o }]);
            }
            let ex = Exec {
                controller: ctx.controller,
                source: ctx.source,
                trigger_card: ctx.trigger_card,
                trigger_player: ctx.trigger_player,
                trigger_amount: None,
                targets: groups,
                params: Map::new(),
                each: None,
                ongoing: None,
                decisions: BTreeMap::new(),
                responds_to: ctx.responds_to,
                ability: None,
                path: String::new(),
            };
            let params = self.resolve_params(a.effect, &a.params, &ex);
            self.run_effect(a.effect, &params, &a.targets, &ex);
            if self.s.status != Status::Playing {
                return;
            }
        }
    }
}
