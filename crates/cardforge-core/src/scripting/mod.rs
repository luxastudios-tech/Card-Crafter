//! Lua 5.4 sandbox (Phase 1 proof of concept).
//!
//! Security model:
//! * The Lua state is created with only `string`, `table`, `math`, `utf8`
//!   and `coroutine` (plus the always-present base library). `io`, `os`,
//!   `package`/`require` and `debug` are never loaded.
//! * Each effect runs in its own environment table built from an allow-list.
//!   `load`, `loadstring`, `dofile`, `loadfile`, `collectgarbage`, `rawset`,
//!   `rawget` and `string.dump` are not available.
//! * Only text chunks are accepted; precompiled bytecode is rejected.
//! * Library tables and the `cardforge` API are read-only proxies, and the
//!   string metatable is locked.
//! * An instruction-count hook enforces an instruction budget and a
//!   wall-clock deadline; `pcall`/`xpcall` cannot swallow these errors.
//! * A per-state memory limit stops runaway allocation.
//! * `setmetatable` refuses `__gc` finalizers (they would run outside the
//!   effect's budget).
//! * String pattern functions limit subject length, pattern length and the
//!   number of repetition operators, because Lua's matcher runs in C where
//!   the instruction hook cannot interrupt it.
//! * Scripts never change game state directly: API calls queue actions that
//!   the engine applies only after the script finished successfully.

pub mod api;

use crate::error::{CoreError, CoreResult};
use mlua::chunk::ChunkMode;
use mlua::{Function, HookTriggers, Lua, LuaOptions, MultiValue, StdLib, Table, Value, VmState};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Version of the scripting API exposed as `cardforge.apiVersion`.
pub const API_VERSION: &str = "1.1.0";

const HOOK_INTERVAL: u32 = 1000;
const LIMIT_MARKER: &str = "CARDFORGE_LIMIT:";

/// Resource limits for one script call.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub instructions: u64,
    #[serde(with = "duration_ms")]
    pub wall_clock: Duration,
    pub memory_bytes: usize,
    pub max_pattern_subject: usize,
    pub max_pattern_length: usize,
    pub max_pattern_repetitions: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            instructions: 1_000_000,
            wall_clock: Duration::from_millis(250),
            memory_bytes: 16 * 1024 * 1024,
            max_pattern_subject: 8 * 1024,
            max_pattern_length: 128,
            max_pattern_repetitions: 2,
        }
    }
}

impl Limits {
    /// Limits for scripts run by the match engine: the instruction budget and
    /// memory cap only, no wall-clock deadline, so a script gives the same
    /// result on every computer (needed for replays and online play).
    pub fn deterministic() -> Self {
        Self {
            wall_clock: Duration::ZERO,
            ..Self::default()
        }
    }
}

mod duration_ms {
    pub fn serialize<S: serde::Serializer>(
        d: &std::time::Duration,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.serialize_u64(d.as_millis() as u64)
    }
}

/// Why a script stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScriptError {
    Syntax { message: String },
    Runtime { message: String },
    InstructionLimit,
    TimeLimit,
    MemoryLimit,
    PermissionDenied { permission: String },
    InvalidEffect { message: String },
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScriptError::Syntax { message } => write!(f, "syntax error: {message}"),
            ScriptError::Runtime { message } => write!(f, "runtime error: {message}"),
            ScriptError::InstructionLimit => write!(f, "instruction limit exceeded"),
            ScriptError::TimeLimit => write!(f, "time limit exceeded"),
            ScriptError::MemoryLimit => write!(f, "memory limit exceeded"),
            ScriptError::PermissionDenied { permission } => {
                write!(f, "permission denied: {permission}")
            }
            ScriptError::InvalidEffect { message } => write!(f, "invalid effect: {message}"),
        }
    }
}

impl From<ScriptError> for CoreError {
    fn from(e: ScriptError) -> Self {
        CoreError::Script(e.to_string())
    }
}

/// Shared per-call accounting used by the hook and the protected-call wrappers.
#[derive(Debug, Default)]
struct Budget {
    used: Cell<u64>,
    max: Cell<u64>,
    deadline: Cell<Option<Instant>>,
    tripped: RefCell<Option<ScriptError>>,
    denied: RefCell<Option<String>>,
}

impl Budget {
    fn trip(&self, e: ScriptError) -> mlua::Error {
        let msg = format!("{LIMIT_MARKER}{e}");
        self.tripped.borrow_mut().get_or_insert(e);
        mlua::Error::RuntimeError(msg)
    }
}

/// Raises a permission error that the sandbox reports as `PermissionDenied`.
#[derive(Clone)]
pub(crate) struct Denier(Rc<Budget>);

impl Denier {
    pub(crate) fn deny(&self, permission: &str) -> mlua::Error {
        *self.0.denied.borrow_mut() = Some(permission.to_string());
        mlua::Error::RuntimeError(format!("permission denied: {permission}"))
    }
}

/// A sandboxed Lua state. Not `Send`: create one per worker thread.
pub struct Sandbox {
    lua: Lua,
    limits: Limits,
    budget: Rc<Budget>,
    /// Frozen library proxies shared by every effect environment.
    libs: Table,
}

impl Sandbox {
    pub fn new(limits: Limits) -> CoreResult<Self> {
        let libs_set =
            StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8 | StdLib::COROUTINE;
        let lua = Lua::new_with(libs_set, LuaOptions::default()).map_err(lua_setup)?;
        lua.set_memory_limit(limits.memory_bytes)
            .map_err(lua_setup)?;

        let budget = Rc::new(Budget::default());
        {
            let b = budget.clone();
            // Global hook: coroutines created from Lua inherit it.
            lua.set_global_hook(
                HookTriggers::new().every_nth_instruction(HOOK_INTERVAL),
                move |_lua, _dbg| {
                    if b.tripped.borrow().is_some() {
                        return Err(mlua::Error::RuntimeError(format!("{LIMIT_MARKER}stopped")));
                    }
                    let used = b.used.get() + HOOK_INTERVAL as u64;
                    b.used.set(used);
                    if used > b.max.get() {
                        return Err(b.trip(ScriptError::InstructionLimit));
                    }
                    if let Some(d) = b.deadline.get() {
                        if Instant::now() > d {
                            return Err(b.trip(ScriptError::TimeLimit));
                        }
                    }
                    Ok(VmState::Continue)
                },
            )
            .map_err(lua_setup)?;
        }

        // Lock the string metatable so ("").x cannot reach the real string table.
        lua.load("getmetatable('').__metatable = false")
            .set_mode(ChunkMode::Text)
            .exec()
            .map_err(lua_setup)?;

        let libs = build_libs(&lua, &limits, budget.clone()).map_err(lua_setup)?;

        // Strip dangerous base functions from the real globals as defence in depth.
        let g = lua.globals();
        for name in [
            "dofile",
            "loadfile",
            "load",
            "loadstring",
            "require",
            "collectgarbage",
            "rawset",
            "rawget",
            "print",
        ] {
            g.raw_set(name, Value::Nil).map_err(lua_setup)?;
        }
        Ok(Self {
            lua,
            limits,
            budget,
            libs,
        })
    }

    /// Instructions used by the last call (approximate, in steps of 1000).
    pub fn instructions_used(&self) -> u64 {
        self.budget.used.get()
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Compile `source` without running it. Used by extension validation.
    pub fn check_syntax(&self, chunk_name: &str, source: &str) -> Result<(), ScriptError> {
        if source.as_bytes().first() == Some(&0x1b) {
            return Err(ScriptError::Syntax {
                message: "precompiled Lua bytecode is not allowed".into(),
            });
        }
        let env = self.lua.create_table().map_err(runtime)?;
        self.lua
            .load(source)
            .set_name(format!("={chunk_name}"))
            .set_mode(ChunkMode::Text)
            .set_environment(env)
            .into_function()
            .map(|_| ())
            .map_err(|e| ScriptError::Syntax {
                message: clean_message(&e),
            })
    }

    /// Build a fresh environment for one effect with the given API table.
    fn environment(&self, api: Table) -> mlua::Result<Table> {
        let env = self.lua.create_table()?;
        for pair in self.libs.pairs::<Value, Value>() {
            let (k, v) = pair?;
            env.raw_set(k, v)?;
        }
        env.raw_set("cardforge", api)?;
        Ok(env)
    }

    /// Load an effect chunk and run its top level. The chunk must return a
    /// table with an `execute` function.
    pub fn load_effect(
        &self,
        chunk_name: &str,
        source: &str,
        api: Table,
    ) -> Result<Table, ScriptError> {
        self.load_module(chunk_name, source, api, &["execute"])
    }

    /// Load a chunk that must return a table with the named functions.
    pub fn load_module(
        &self,
        chunk_name: &str,
        source: &str,
        api: Table,
        functions: &[&str],
    ) -> Result<Table, ScriptError> {
        self.check_syntax(chunk_name, source)?;
        let env = self.environment(api).map_err(runtime)?;
        let f = self
            .lua
            .load(source)
            .set_name(format!("={chunk_name}"))
            .set_mode(ChunkMode::Text)
            .set_environment(env)
            .into_function()
            .map_err(|e| ScriptError::Syntax {
                message: clean_message(&e),
            })?;
        let v: Value = self.call_limited(&f, MultiValue::new())?;
        match v {
            Value::Table(t) => {
                for name in functions {
                    if !matches!(t.raw_get::<Value>(*name), Ok(Value::Function(_))) {
                        return Err(ScriptError::InvalidEffect {
                            message: format!("effect table has no {name} function"),
                        });
                    }
                }
                Ok(t)
            }
            _ => Err(ScriptError::InvalidEffect {
                message: "effect script must return a table".into(),
            }),
        }
    }

    /// Run a chunk directly (used by tests and the API playground).
    pub fn run_chunk(
        &self,
        chunk_name: &str,
        source: &str,
        api: Table,
    ) -> Result<Value, ScriptError> {
        self.check_syntax(chunk_name, source)?;
        let env = self.environment(api).map_err(runtime)?;
        let f = self
            .lua
            .load(source)
            .set_name(format!("={chunk_name}"))
            .set_mode(ChunkMode::Text)
            .set_environment(env)
            .into_function()
            .map_err(|e| ScriptError::Syntax {
                message: clean_message(&e),
            })?;
        self.call_limited(&f, MultiValue::new())
    }

    /// Call a Lua function under the configured limits.
    pub fn call_limited(&self, f: &Function, args: MultiValue) -> Result<Value, ScriptError> {
        self.budget.used.set(0);
        self.budget.max.set(self.limits.instructions);
        // A zero wall clock means no deadline (engine runs: see `deterministic`).
        self.budget
            .deadline
            .set(if self.limits.wall_clock.is_zero() {
                None
            } else {
                Some(Instant::now() + self.limits.wall_clock)
            });
        *self.budget.tripped.borrow_mut() = None;
        *self.budget.denied.borrow_mut() = None;

        let result = f.call::<Value>(args);
        self.budget.deadline.set(None);
        let tripped = self.budget.tripped.borrow_mut().take();
        let denied = self.budget.denied.borrow_mut().take();
        match result {
            Ok(v) => match tripped {
                // A limit error was raised and then caught somewhere we did not
                // control; still treat the call as failed.
                Some(e) => Err(e),
                None => Ok(v),
            },
            Err(e) => {
                if let Some(t) = tripped {
                    return Err(t);
                }
                if let Some(p) = denied {
                    return Err(ScriptError::PermissionDenied { permission: p });
                }
                if is_memory_error(&e) {
                    return Err(ScriptError::MemoryLimit);
                }
                Err(ScriptError::Runtime {
                    message: clean_message(&e),
                })
            }
        }
    }

    pub fn lua(&self) -> &Lua {
        &self.lua
    }

    pub(crate) fn denier(&self) -> Denier {
        Denier(self.budget.clone())
    }

    /// Make a read-only proxy of `t`.
    pub fn freeze(&self, t: Table) -> mlua::Result<Table> {
        freeze(&self.lua, t)
    }
}

fn freeze(lua: &Lua, t: Table) -> mlua::Result<Table> {
    let proxy = lua.create_table()?;
    let mt = lua.create_table()?;
    mt.raw_set("__index", t)?;
    mt.raw_set(
        "__newindex",
        lua.create_function(|_, _: MultiValue| -> mlua::Result<()> {
            Err(mlua::Error::RuntimeError(
                "attempt to modify a read-only table".into(),
            ))
        })?,
    )?;
    mt.raw_set("__metatable", "locked")?;
    proxy.set_metatable(Some(mt))?;
    Ok(proxy)
}

/// Build the allow-listed globals shared (read-only) by all effect environments.
fn build_libs(lua: &Lua, limits: &Limits, budget: Rc<Budget>) -> mlua::Result<Table> {
    let g = lua.globals();
    let libs = lua.create_table()?;
    for name in [
        "assert",
        "error",
        "ipairs",
        "next",
        "pairs",
        "select",
        "tonumber",
        "tostring",
        "type",
        "rawequal",
        "rawlen",
        "getmetatable",
    ] {
        libs.raw_set(name, g.raw_get::<Value>(name)?)?;
    }

    // setmetatable without __gc finalizers.
    let real_setmt: Function = g.raw_get("setmetatable")?;
    libs.raw_set(
        "setmetatable",
        lua.create_function(move |_, (t, mt): (Table, Value)| {
            if let Value::Table(m) = &mt {
                if !matches!(m.raw_get::<Value>("__gc")?, Value::Nil) {
                    return Err(mlua::Error::RuntimeError(
                        "__gc metamethods are not allowed".into(),
                    ));
                }
            }
            real_setmt.call::<Table>((t, mt))
        })?,
    )?;

    // pcall / xpcall that never swallow limit errors.
    let real_pcall: Function = g.raw_get("pcall")?;
    let b1 = budget.clone();
    libs.raw_set(
        "pcall",
        lua.create_function(move |_, args: MultiValue| {
            let r: MultiValue = real_pcall.call(args)?;
            if b1.tripped.borrow().is_some() {
                return Err(mlua::Error::RuntimeError(format!("{LIMIT_MARKER}stopped")));
            }
            if let Some(Value::Boolean(false)) = r.front() {
                let oom = match r.get(1) {
                    Some(Value::Error(e)) => is_memory_error(e),
                    // Lua reports an allocation failure inside pcall as this message.
                    Some(Value::String(s)) => s.as_bytes().starts_with(b"not enough memory"),
                    _ => false,
                };
                if oom {
                    return Err(mlua::Error::MemoryError("not enough memory".into()));
                }
            }
            Ok(r)
        })?,
    )?;
    // xpcall(f, handler, ...) built on the guarded pcall: the handler runs
    // after unwinding (there is no debug library to inspect the stack anyway).
    let guarded_pcall: Function = libs.raw_get("pcall")?;
    libs.raw_set(
        "xpcall",
        lua.create_function(move |_, mut args: MultiValue| {
            let f = args.pop_front().unwrap_or(Value::Nil);
            let handler = args.pop_front().unwrap_or(Value::Nil);
            let mut call_args = MultiValue::new();
            call_args.push_back(f);
            call_args.extend(args);
            let r: MultiValue = guarded_pcall.call(call_args)?;
            if let Some(Value::Boolean(false)) = r.front() {
                let err = r.get(1).cloned().unwrap_or(Value::Nil);
                let handled: MultiValue = match handler {
                    Value::Function(h) => h.call(err)?,
                    _ => MultiValue::from_vec(vec![err]),
                };
                let mut out = MultiValue::from_vec(vec![Value::Boolean(false)]);
                out.extend(handled);
                return Ok(out);
            }
            Ok(r)
        })?,
    )?;
    let _ = budget;

    // Library tables (copied, then frozen).
    for name in ["table", "math", "utf8", "coroutine"] {
        let src: Table = g.raw_get(name)?;
        let copy = lua.create_table()?;
        for pair in src.pairs::<Value, Value>() {
            let (k, v) = pair?;
            copy.raw_set(k, v)?;
        }
        if name == "math" {
            // Randomness must come from the engine's seeded RNG (cardforge.random).
            copy.raw_set("random", Value::Nil)?;
            copy.raw_set("randomseed", Value::Nil)?;
        }
        libs.raw_set(name, freeze(lua, copy)?)?;
    }

    let string_src: Table = g.raw_get("string")?;
    let string_copy = lua.create_table()?;
    for pair in string_src.pairs::<Value, Value>() {
        let (k, v) = pair?;
        let key = match &k {
            Value::String(s) => s.to_str()?.to_string(),
            _ => continue,
        };
        if key == "dump" {
            continue;
        }
        if matches!(key.as_str(), "find" | "match" | "gmatch" | "gsub") {
            let real: Function = string_src.raw_get(key.as_str())?;
            let lim = *limits;
            let name = key.clone();
            string_copy.raw_set(
                key.as_str(),
                lua.create_function(move |_, args: MultiValue| {
                    let subject = args
                        .front()
                        .and_then(|v| v.as_string().map(|s| s.as_bytes().len()));
                    let pattern = args
                        .get(1)
                        .and_then(|v| v.as_string().map(|s| s.as_bytes().to_vec()));
                    if let Some(len) = subject {
                        if len > lim.max_pattern_subject {
                            return Err(mlua::Error::RuntimeError(format!(
                                "string.{name}: subject longer than {} bytes",
                                lim.max_pattern_subject
                            )));
                        }
                    }
                    if let Some(p) = pattern {
                        if p.len() > lim.max_pattern_length {
                            return Err(mlua::Error::RuntimeError(format!(
                                "string.{name}: pattern longer than {} bytes",
                                lim.max_pattern_length
                            )));
                        }
                        if count_repetitions(&p) > lim.max_pattern_repetitions {
                            return Err(mlua::Error::RuntimeError(format!(
                                "string.{name}: pattern has more than {} repetition operators",
                                lim.max_pattern_repetitions
                            )));
                        }
                    }
                    real.call::<MultiValue>(args)
                })?,
            )?;
            continue;
        }
        string_copy.raw_set(k, v)?;
    }
    // Method calls on strings (("x"):rep(3)) use the real string table via the
    // metatable; point it at the filtered copy so the limits apply there too.
    set_string_index(lua, string_copy.clone())?;
    libs.raw_set("string", freeze(lua, string_copy)?)?;

    Ok(libs)
}

/// Point the string metatable's `__index` at `t` (done from Rust; scripts cannot).
fn set_string_index(lua: &Lua, t: Table) -> mlua::Result<()> {
    // The metatable is locked against getmetatable() from Lua, so reach it
    // through the C API wrapper mlua provides for type metatables.
    let mt: Option<Table> = lua.type_metatable::<mlua::LuaString>();
    if let Some(mt) = mt {
        mt.raw_set("__index", t)?;
    }
    Ok(())
}

/// Count unescaped `*`, `+`, `-` repetition operators in a Lua pattern.
fn count_repetitions(p: &[u8]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < p.len() {
        match p[i] {
            b'%' => i += 1,
            b'*' | b'+' | b'-' if i > 0 => n += 1,
            _ => {}
        }
        i += 1;
    }
    n
}

fn is_memory_error(e: &mlua::Error) -> bool {
    match e {
        mlua::Error::MemoryError(_) => true,
        mlua::Error::CallbackError { cause, .. } => is_memory_error(cause),
        mlua::Error::WithContext { cause, .. } => is_memory_error(cause),
        _ => false,
    }
}

/// Error text without mlua's stack-traceback noise.
fn clean_message(e: &mlua::Error) -> String {
    let s = match e {
        mlua::Error::CallbackError { cause, .. } => return clean_message(cause),
        mlua::Error::SyntaxError { message, .. } => message.clone(),
        mlua::Error::RuntimeError(m) => m.clone(),
        other => other.to_string(),
    };
    s.lines()
        .next()
        .unwrap_or("")
        .replace(LIMIT_MARKER, "")
        .trim()
        .to_string()
}

fn runtime(e: mlua::Error) -> ScriptError {
    ScriptError::Runtime {
        message: clean_message(&e),
    }
}

fn lua_setup(e: mlua::Error) -> CoreError {
    CoreError::Script(format!("could not initialize Lua: {e}"))
}

/// Permissions an effect may request in its manifest.
pub const KNOWN_PERMISSIONS: [&str; 2] = ["game.read", "game.modify"];

pub type Permissions = BTreeSet<String>;
