# Lua scripting: API 1.1 and security

CardForge embeds **Lua 5.4** (compiled in through the `mlua` crate). Scripts run inside the Rust core, never in the interface. Visual effect editing remains the main way to build effects; scripting is optional. API 1.0 (Phase 1) proved the sandbox; API 1.1 (Phase 5, milestone 3) connects scripts to real matches.

For a step-by-step guide with examples and recipes, see [Writing custom effects in Lua](lua-guide.md). This page is the technical reference for the API and the sandbox.

## Kinds of effect

The manifest's `kind` (see [extensions.md](extensions.md)) says what the script is for and which functions its table must have:

| Kind | Functions | Used by |
| --- | --- | --- |
| `action` (default) | `execute(params, ctx)` | A step of an ability, like a built-in effect |
| `condition` | `check(params, ctx)` | Custom summoning requirements and custom conditions in abilities |
| `payment` | `check(cost, ctx)` and `pay(cost, ctx)` | The custom element payment method of a rule set or card type |

`check` returns `true` (allowed), `false`, a string (not allowed, with that reason shown to the player), or `{ ok = false, reason = "..." }`. A condition effect may not ask for `game.modify`. For payments `cost` is a table of element id to amount, `ctx.params` holds the payment's settings, and `ctx.payment` lists the cards the player chose to pay with. `check` must not change anything; `pay` queues the actions that pay.

## Writing an effect script

```lua
-- main.lua: deal damage to each target, plus one for every card in your hand
return {
  execute = function(params, ctx)
    local bonus = cardforge.game.count("hand", ctx.controller)
    for _, t in ipairs(ctx.targets) do
      cardforge.actions.damage(t, params.amount + bonus)
    end
    cardforge.log("dealt", params.amount + bonus)
  end
}
```

`params` holds the effect's parameters as set on the card, with manifest defaults filled in and every value checked against the manifest before the script runs. `ctx` describes the moment:

| Field | Contents |
| --- | --- |
| `controller` | Player number (0 or 1) running the effect |
| `effect` | The effect's id |
| `targets` | Chosen targets: a list of `{ kind = "card" or "player", id = number }`. For a condition inside a target filter's "only if", the card being chosen |
| `groups` | Named target groups from earlier steps of the ability |
| `source` | The card the ability belongs to, if any |
| `trigger`, `triggerPlayer` | The card and player that caused a triggered ability, if any |

Players and card ids are numbers; players count from 0.

## API 1.1.0

| Function | Permission | Description |
| --- | --- | --- |
| `cardforge.apiVersion` | none | The string `"1.1.0"` |
| `cardforge.log(...)` | none | Add a line to the match log, shown as "Effect name: text" (max 200 lines, 1000 characters each) |
| `cardforge.random(min, max)` | none | Integer in `[min, max]` from the match's **seeded** generator, so replays give the same results |
| `cardforge.state.get(key)` / `set(key, value)` | `game.read` / `game.modify` | Per-match scratch values private to this effect (number, string or boolean). They last for the whole match, so API 1.0 scripts keep working. |
| `cardforge.game.view()` | `game.read` | A copy of the whole board as the controller sees it. Changing the copy changes nothing. |
| `game.me()`, `turn()`, `activePlayer()`, `phase()` | `game.read` | Controller, turn number, whose turn, current phase id |
| `game.card(id)` | `game.read` | A card's visible details (name, owner, controller, current values, keywords, counters); to find its zone, look through `view().zones`, or `nil` if the controller cannot see it |
| `game.value(id, field)`, `game.hasKeyword(id, keyword)` | `game.read` | One number of a card; whether it has a keyword |
| `game.cards(zone, player)` | `game.read` | The cards in a zone, or `nil` if that zone is hidden from the controller (such as the opponent's hand) |
| `game.count(zone, player)` | `game.read` | How many cards a zone holds (counts are public) |
| `game.player(p)`, `game.resource(p, id)`, `game.pool(p, element)` | `game.read` | A player's visible details, one resource, one element pool |
| `cardforge.actions.*` | `game.modify` | Queue a change; see below |

### Actions

Every action runs a built-in effect, so it follows the same rules as the visual editor. A target is a card id, `{ kind, id }`, or a list of those; a player is a number.

| Action | Built-in effect |
| --- | --- |
| `damage(targets, amount, options)`, `heal(targets, amount, options)` | `cardforge.damage`, `cardforge.heal` |
| `modify(cards, field, amount, duration)`, `setValue(cards, field, value, duration)` | `cardforge.modify-value`, `cardforge.set-value` |
| `addKeyword(cards, keyword, values, duration)`, `removeKeyword(cards, keyword, duration)` | `cardforge.add-keyword`, `cardforge.remove-keyword` |
| `gainResource(player, id, amount)`, `setResource(player, id, value)` | `cardforge.modify-resource` |
| `gainPool(player, element, amount)`, `setPool(player, element, value)` | `cardforge.modify-pool` |
| `draw(player, count)`, `discard(targets, count)` | `cardforge.draw`, `cardforge.discard` |
| `move(cards, zone, options)`, `destroy(cards)`, `sacrifice(cards, zone)` | `cardforge.move`, `cardforge.destroy`, `cardforge.sacrifice` |
| `attach(cards, onto)`, `detach(cards, zone)` | `cardforge.attach`, `cardforge.detach` |
| `summon(cards, options)`, `playCard(cards, options)`, `createToken(player, cardId, options)` | `cardforge.summon`, `cardforge.play-card`, `cardforge.create-token` |
| `shuffle(player, zone)`, `counter(cards, name, amount)` | `cardforge.shuffle`, `cardforge.counter` |
| `goToPhase(phase)` (no phase: end the turn) | `cardforge.go-to-phase` |
| `extraTurn(player, count)` | `cardforge.extra-turn` |
| `extraPhase(phase, count)` | `cardforge.extra-phase` |
| `tap(cards, "tap" or "untap")`, `turnFace(cards, "down" or "up")` | `cardforge.tap`, `cardforge.turn-face` |
| `flip(cards, "other", "back" or "front")` | `cardforge.flip` |
| `mill(player, count, options)` (options `from`, `to`), `reveal(cards)` | `cardforge.mill`, `cardforge.reveal` |
| `playable(cards, options)` (options `afterPlay`, `duration`) | `cardforge.playable` |
| `replace(cards, options)` (options `when`, `instead`, `once`, `duration`) | `cardforge.replace` |
| `becomeCopy(cards, cardId)` | `cardforge.become-copy` (with a project card) |
| `restrict(cards, options)` (such as `{ what = "block" }`) | `cardforge.restrict` |
| `gainControl(cards, options)` (such as `{ to = "controller", duration = { type = "endOfTurn" } }`) | `cardforge.gain-control` |
| `trample(cards, options)` (such as `{ resource = "<life id>", duration = { type = "permanent" } }`) | `cardforge.trample` |
| `negate(options)` (options `whose` = `"opponent"` or `"any"`, `cardType`, `moveTo`) | `cardforge.negate` (the ability this one responds to) |
| `protect(cards, options)` (options as the effect's settings, such as `{ protection = "indestructible", from = "anyone" }`) | `cardforge.protect` |

A duration is a name such as `"endOfTurn"` or a table such as `{ type = "turns", turns = 2 }`.

**Requests, not changes.** Actions and `state.set` change nothing while the script runs. They are queued and applied in order only after the whole script succeeds, so a script that errors halfway changes nothing and the log says "Name failed and changed nothing: reason". Reads during the script see the board as it was when the script started. At most 1000 requests per run.

**Hidden information.** Scripts read the board through the controller's own view, the same one the game table will use, so they cannot see the opponent's hand or any deck. A card action may only name a card the controller can see, or one given to the script (its targets, groups, source, trigger or payment cards). Anything else is skipped with a log line: "Name named a card or player it cannot use; that action was skipped."

**Missing effects never crash a match.** If a card uses an effect that is not installed, that step is skipped with "Custom effect "id" is not installed, so it was skipped."; a requirement that needs one refuses the play and says so.

**One Lua state per command.** Each player command (play a card, end the turn, and so on) gets at most one Lua state, created only if a script runs. Each run still gets a fresh environment, so globals never leak between effects.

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
| Infinite loops | Instruction hook every 1000 VM instructions; budget 1,000,000 per call. Outside matches (validation, tools) there is also a 250 ms wall-clock cap; scripts run by the match engine have no wall-clock cap, so they give the same result on every computer (replays, online play). It also covers coroutines. |
| Catching the limit error | `pcall` and `xpcall` are wrapped: once a limit trips, every further instruction fails, and the run is reported as failed even if Lua code caught the error |
| Memory exhaustion | 16 MB limit per Lua state |
| Finalizers running outside the budget | `setmetatable` refuses tables with `__gc` |
| Pattern-matching blow-up (runs in C, where the hook cannot interrupt) | `string.find`, `match`, `gmatch` and `gsub` refuse subjects over 8 KB, patterns over 128 bytes, and patterns with more than 2 repetition operators (`*`, `+`, `-`) |
| Partial effects | Actions apply only after the script finishes successfully |

Limits are defined in `Limits::default()` in `crates/cardforge-core/src/scripting/mod.rs`.

## Errors

A failed run returns one of: `syntax`, `runtime` (with message and location, e.g. `my.effect/main.lua:3: attempt to index a nil value`), `instruction_limit`, `time_limit`, `memory_limit`, `permission_denied`, or `invalid_effect` (the script did not return a table with the functions its kind needs). The table's functions are checked when the effect first runs, not at discovery. Errors never crash the app.

## Tests

`crates/cardforge-core/tests/lua_sandbox.rs` tries to escape the sandbox: open files, run commands, require modules, load bytecode, reach the registry, loop forever (directly, inside `pcall`, `xpcall` and coroutines), allocate gigabytes, overwrite the API and libraries, leak globals between effects, register `__gc` finalizers, and trigger slow patterns. Every attempt must fail with the expected error.

`crates/cardforge-core/tests/lua_engine.rs` runs scripts in real matches: custom actions on their targets, hidden-information limits, permission checks (including tampering with the `actions` table), condition and payment effects, scratch values, seeded randomness and replays, failing scripts changing nothing, dependency reports, copying into a project, and a benchmark of 100 scripted triggers in one command.

## Versioning

The API follows semver. New functions bump the minor version. Removing or changing a function bumps the major version. Effects declare the range they support in `apiVersion`.
