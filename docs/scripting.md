# Lua scripting: API v1 and security

CardForge embeds **Lua 5.4** (compiled in through the `mlua` crate). Scripts run inside the Rust core, never in the interface. Phase 1 delivers a tested sandbox and a minimal API (v1.0.0) so the security model is proven before the real effect system arrives in Phase 5. Visual effect editing remains the main way to build effects; scripting is optional.

## Writing an effect script

The entry file returns a table with an `execute` function. `execute` receives the effect's parameters as a table:

```lua
-- main.lua
return {
  execute = function(params)
    local hp = cardforge.state.get("hp")          -- needs "game.read"
    cardforge.log("dealing", params.amount)
    cardforge.state.set("hp", hp - params.amount) -- needs "game.modify"
  end
}
```

## API v1.0.0

| Function | Permission | Description |
| --- | --- | --- |
| `cardforge.apiVersion` | none | The string `"1.0.0"` |
| `cardforge.log(...)` | none | Add a line to the effect's log (max 200 lines, 1000 characters each) |
| `cardforge.random(min, max)` | none | Integer in `[min, max]` from the engine's **seeded** generator. The same seed gives the same results, which replays and multiplayer will rely on. |
| `cardforge.state.get(key)` | `game.read` | Read a value from the test state |
| `cardforge.state.set(key, value)` | `game.modify` | Request a change. `value` must be a number, string or boolean. At most 1000 requests per run. |

**Requests, not changes.** `state.set` does not modify anything. It queues an action. The engine applies the queued actions only if the whole script succeeds, so a script that errors halfway changes nothing. In Phase 1 the "state" is a key/value test store. Phase 5 replaces it with the real game engine and keeps this model.

Calling a function without its permission stops the script with `permission denied: <permission>`.

## What scripts can use

`assert`, `error`, `ipairs`, `next`, `pairs`, `select`, `tonumber`, `tostring`, `type`, `rawequal`, `rawlen`, `getmetatable`, `setmetatable` (without `__gc`), `pcall`, `xpcall`, and the `string`, `table`, `math`, `utf8` and `coroutine` libraries. `math.random` and `math.randomseed` are removed; use `cardforge.random`.

## Security model

| Threat | Protection |
| --- | --- |
| File, network, OS or process access | `io`, `os`, `package`, `require` and `debug` are never loaded into the Lua state |
| Loading other code | `load`, `loadstring`, `dofile` and `loadfile` are removed; `string.dump` is removed |
| Malicious bytecode | Only text chunks are accepted. Precompiled bytecode (a known sandbox escape) is rejected. |
| Tampering with the API or libraries | `cardforge`, `string`, `table`, `math`, `utf8` and `coroutine` are read-only proxies with locked metatables. The string metatable is locked. `rawset` and `rawget` are removed. |
| One effect affecting another | Each run gets a fresh environment table; globals never leak between effects |
| Infinite loops | Instruction hook every 1000 VM instructions; budget 1,000,000 per call, and a 250 ms wall-clock cap. It also covers coroutines. |
| Catching the limit error | `pcall` and `xpcall` are wrapped: once a limit trips, every further instruction fails, and the run is reported as failed even if Lua code caught the error |
| Memory exhaustion | 16 MB limit per Lua state |
| Finalizers running outside the budget | `setmetatable` refuses tables with `__gc` |
| Pattern-matching blow-up (runs in C, where the hook cannot interrupt) | `string.find`, `match`, `gmatch` and `gsub` refuse subjects over 8 KB, patterns over 128 bytes, and patterns with more than 2 repetition operators (`*`, `+`, `-`) |
| Partial effects | Actions apply only after the script finishes successfully |

Limits are defined in `Limits::default()` in `crates/cardforge-core/src/scripting/mod.rs`.

## Errors

A failed run returns one of: `syntax`, `runtime` (with message and location, e.g. `my.effect/main.lua:3: attempt to index a nil value`), `instruction_limit`, `time_limit`, `memory_limit`, `permission_denied`, or `invalid_effect` (the script did not return a table with `execute`). Errors never crash the app.

## Tests

`crates/cardforge-core/tests/lua_sandbox.rs` tries to escape the sandbox: open files, run commands, require modules, load bytecode, reach the registry, loop forever (directly, inside `pcall`, `xpcall` and coroutines), allocate gigabytes, overwrite the API and libraries, leak globals between effects, register `__gc` finalizers, and trigger slow patterns. Every attempt must fail with the expected error.

## Versioning

The API follows semver. New functions bump the minor version. Removing or changing a function bumps the major version. Effects declare the range they support in `apiVersion`.
