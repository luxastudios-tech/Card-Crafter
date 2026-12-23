# Writing custom effects in Lua

Homebrew's built-in effects and the visual ability editor cover most cards. When you need something they cannot do, you can write a **custom effect** in Lua. Once installed, it shows up in the ability editor next to the built-in effects, with a settings form built from its parameters, so whoever makes the cards never sees the code.

This guide is for game creators who are comfortable with a little programming. It covers everything needed to write, install, test and share an effect. For how the sandbox is built and why, see [scripting.md](scripting.md); for every manifest rule, see [extensions.md](extensions.md).

Scripting API version: **1.1.0**. Lua version: **5.4**.

## Contents

1. [What a custom effect can be](#1-what-a-custom-effect-can-be)
2. [Your first effect in five minutes](#2-your-first-effect-in-five-minutes)
3. [The manifest: effect.json](#3-the-manifest-effectjson)
4. [The script](#4-the-script)
5. [The context: ctx](#5-the-context-ctx)
6. [API reference](#6-api-reference)
7. [Condition effects](#7-condition-effects)
8. [Payment effects](#8-payment-effects)
9. [How actions are applied](#9-how-actions-are-applied)
10. [Hidden information](#10-hidden-information)
11. [What Lua you can use](#11-what-lua-you-can-use)
12. [Limits](#12-limits)
13. [Errors and debugging](#13-errors-and-debugging)
14. [Installing, sharing and versions](#14-installing-sharing-and-versions)
15. [Recipes](#15-recipes)

---

## 1. What a custom effect can be

Every effect has a **kind**, which decides where it can be used and which function the script provides:

| Kind | Script provides | Used as |
| --- | --- | --- |
| `action` (default) | `execute(params, ctx)` | A **Do** step of an ability, like "Deal damage" |
| `condition` | `check(params, ctx)` | A custom summoning requirement, or a custom **If** condition in an ability |
| `payment` | `check(cost, ctx)` and `pay(cost, ctx)` | The **Custom** way to pay element costs, in Rules or on a card type |

An effect is a folder with two files:

```
my-effect/
  effect.json    what the effect is: id, name, parameters, permissions
  main.lua       what it does
```

---

## 2. Your first effect in five minutes

> You can do all of this without a text editor: **Effects > New Lua effect** starts from a working example, checks the code as you type and runs it on a pretend board. The steps below show what it writes, and work with any text editor.

This effect deals damage to its target plus 1 for every card in your hand.

**1. Make the folder.** Create `Documents\CardForge\CustomEffects\hand-blast\`. (**Settings > Folders > Show** opens the custom effects folder.)

**2. Write `effect.json`:**

```json
{
  "manifestVersion": 1,
  "id": "yourname.hand-blast",
  "name": "Hand Blast",
  "description": "Deals damage plus 1 for each card in your hand.",
  "version": "1.0.0",
  "author": "Your name",
  "apiVersion": "^1.1",
  "entry": "main.lua",
  "kind": "action",
  "parameters": [
    { "key": "amount", "type": "integer", "label": "Base damage", "required": true, "min": 0 },
    { "key": "field", "type": "string", "label": "Card field to damage", "default": "health" }
  ],
  "targeting": { "kind": "card", "count": { "min": 1, "max": 1 } },
  "permissions": ["game.read", "game.modify"]
}
```

**3. Write `main.lua`:**

```lua
return {
  execute = function(params, ctx)
    local bonus = cardforge.game.count("hand", ctx.controller)
    for _, t in ipairs(ctx.targets) do
      cardforge.actions.damage(t, params.amount + bonus, { field = params.field })
    end
    cardforge.log("dealt " .. (params.amount + bonus))
  end
}
```

Here `"hand"` is the **key** of the hand zone in your game's rules. Use your own zone keys.

**4. Load it.** In Homebrew, open **Effects** (or **Settings > Effect extensions**) and click **Reload**. Hand Blast should be listed as valid. If it is not, the reason is shown next to it.

**5. Use it.** Open a card, add an ability (for example **When** this card is played, **Choose** one enemy Unit), and in **Do** add an effect. Hand Blast is in the list; set its base damage and pick the target group.

**6. Try it.** Open the **Test bench**, start a match with a deck containing the card, play it, and read the log: you will see "Hand Blast: dealt 5".

A longer worked example ships with Homebrew in [`examples/effects/chain-lightning`](../examples/effects/chain-lightning): damage that jumps between cards using seeded random numbers.

---

## 3. The manifest: effect.json

```json
{
  "manifestVersion": 1,
  "id": "yourname.chain-lightning",
  "name": "Chain Lightning",
  "description": "Deals damage that jumps between targets.",
  "version": "1.0.0",
  "author": "Your name",
  "apiVersion": "^1.1",
  "entry": "main.lua",
  "kind": "action",
  "parameters": [ ... ],
  "targeting": { "kind": "card", "count": { "min": 1, "max": 1 } },
  "permissions": ["game.read", "game.modify"],
  "replaces": []
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `manifestVersion` | yes | Always `1`. |
| `id` | yes | Permanent unique id: `author.effect-name`, lowercase letters, digits and hyphens, at least two dot-separated parts, at most 100 characters. Cards store this id, so **never change it** after cards use the effect. `cardforge.` is reserved. |
| `name` | yes | Shown in the ability editor and the log. |
| `description` | no | Shown in the ability editor. |
| `version` | yes | Semver, such as `1.0.0`. Bump it when you change the effect. |
| `author` | no | Your name. |
| `apiVersion` | yes | Which scripting API versions the effect works with, such as `^1.1`. An effect whose range does not match is listed as incompatible. |
| `entry` | yes | The Lua file to run, inside the folder. At most 1 MB of UTF-8 text. |
| `kind` | no | `action` (default), `condition` or `payment`. |
| `parameters` | no | The settings shown in the ability editor (below). |
| `targeting` | no | What the effect acts on (below). |
| `permissions` | no | `game.read` to look at the match, `game.modify` to change it. A `condition` effect may not ask for `game.modify`. |
| `replaces` | no | Older effect ids this one supersedes. |

### Parameters

Each parameter becomes one input in the ability editor. The values the card creator sets arrive in your script as `params`.

```json
{ "key": "amount", "type": "integer", "label": "Damage", "description": "Damage to the first target", "required": true, "min": 1, "max": 20 }
```

| Property | Meaning |
| --- | --- |
| `key` | The name in `params` (`params.amount`). Unique within the effect. |
| `type` | `integer`, `number`, `string`, `boolean` or `choice`. |
| `choices` | For `choice`: the allowed strings, such as `["fire", "storm"]`. |
| `label`, `description` | Shown in the editor. |
| `required` | The card creator must set it (unless it has a default). |
| `default` | Used when nothing is set. Checked against the type and range. |
| `min`, `max` | Limits for numbers. |

Homebrew fills in defaults and checks every value against these rules **before** your script runs, so `params.amount` is always a whole number between `min` and `max`.

Ids of things in the game (a resource, an element, a zone key, a field key) are passed as `string` parameters. For example a `field` parameter with default `"health"` lets each card choose which number to damage.

### Targeting

```json
"targeting": { "kind": "card", "count": { "min": 1, "max": 1 } }
```

`kind` is `none` (the effect picks its own cards), `player`, `card` or `entity` (cards or players). In the ability editor the effect's step is pointed at a target group or at `this`, `controller`, `opponent` and so on; whatever it points at arrives as `ctx.targets`.

---

## 4. The script

The entry file must **return a table** with the function its kind needs:

```lua
return {
  execute = function(params, ctx)
    -- look at the match, then queue actions
  end
}
```

- `params`: the effect's settings for this card, already checked.
- `ctx`: the moment the effect runs in (see the next section).
- The return value of `execute` is ignored.

You can define local helper functions above the `return`:

```lua
local function total(cost)
  local n = 0
  for _, amount in pairs(cost) do n = n + amount end
  return n
end

return {
  execute = function(params, ctx)
    ...
  end
}
```

Each run starts with a fresh, empty set of globals. Nothing you store in a global survives to the next run or leaks into another effect. To remember something across runs, use [`cardforge.state`](#scratch-values).

---

## 5. The context: ctx

| Field | Contents |
| --- | --- |
| `ctx.controller` | The player running the effect. Players are numbers counted **from 0**: Player 1 is `0`, Player 2 is `1`. |
| `ctx.effect` | This effect's id. |
| `ctx.targets` | The chosen targets: a list of `{ kind = "card", id = 12 }` or `{ kind = "player", id = 1 }`. |
| `ctx.groups` | Every named target group of the ability, by key: `ctx.groups.victim` is a list like `ctx.targets`. |
| `ctx.source` | The card number of the card the ability belongs to, if any. |
| `ctx.trigger` | The card number of the card that set off a triggered ability (the card that was played, drawn, destroyed…), if any. |
| `ctx.triggerPlayer` | The player that set it off, if any. |
| `ctx.params` | Payment effects only: the payment method's settings. |
| `ctx.payment` | Payment effects only: the cards the player chose to pay with. |

A **card number** (`id`, also called the instance) identifies one copy of a card in this match. Two copies of the same card have different numbers, and a card that changes zone gets a new number.

---

## 6. API reference

Everything is under the global `cardforge` table. The **Permission** column says what the effect must list in `permissions` to call it. Calling a function without its permission stops the script with `permission denied: game.read` (or `game.modify`).

### Basics

| Function | Permission | Returns / does |
| --- | --- | --- |
| `cardforge.apiVersion` | none | The string `"1.1.0"`. |
| `cardforge.log(...)` | none | Adds a line to the match log, shown as "Effect name: text". Several values are joined with spaces. At most 200 lines per run, 1000 characters each. |
| `cardforge.random(min, max)` | none | A whole number from `min` to `max` (both included), from the match's **seeded** random generator. Replays of the match give the same numbers. |

### Scratch values

| Function | Permission | Returns / does |
| --- | --- | --- |
| `cardforge.state.get(key)` | `game.read` | A value this effect stored earlier in the match, or `nil`. |
| `cardforge.state.set(key, value)` | `game.modify` | Stores a number, string or boolean for the rest of the match. Private to this effect id. Applied with the effect's actions, after the script succeeds. |

### Reading the match: `cardforge.game`

All of these need `game.read`. They show the match as **the controller** sees it (see [Hidden information](#10-hidden-information)).

| Function | Returns |
| --- | --- |
| `game.me()` | The controller's player number. |
| `game.turn()` | The turn number (it counts every player's turns). |
| `game.activePlayer()` | Whose turn it is. |
| `game.phase()` | The current phase id. |
| `game.card(id)` | A card's details (below), or `nil` if the controller cannot see it. |
| `game.value(id, field)` | One current value of a card, such as `game.value(id, "attack")`, or `nil`. |
| `game.hasKeyword(id, keywordId)` | `true` if the card has the keyword (by keyword id). |
| `game.cards(zone, player)` | The cards in a zone of that player, as a list of card details, or `nil` if the zone is hidden from the controller (the opponent's hand, any deck). |
| `game.count(zone, player)` | How many cards are in a zone. Counts are public, so this works for hidden zones too. |
| `game.player(p)` | A player's details (below). |
| `game.resource(p, resourceId)` | A player's current amount of a resource. |
| `game.pool(p, elementId)` | A player's current element pool. |
| `game.view()` | A copy of the whole board as the controller sees it (below). Changing the copy changes nothing. |

`zone` is the zone's **key** from your rules (for example `"hand"`, `"field"`, `"discard"`). Without a player, `game.cards` and `game.count` cover that zone for every player, which is what you want for a shared zone.

**Card details** (from `game.card`, `game.cards` and `view().zones[i].cards`):

| Field | Contents |
| --- | --- |
| `instance` | The card number |
| `cardId` | The project card it is a copy of |
| `name` | Its name |
| `cardTypeId` | Its card type's id |
| `owner`, `controller` | Player numbers |
| `values` | Current field values by field key, including changes from effects: `values.attack` |
| `changed` | Field keys whose value differs from the printed card |
| `keywords` | List of keywords (each with an `id` and its values) |
| `counters` | Named counters: `counters.poison` |
| `attachedTo` | The card number it is attached to, or `nil` |
| `token` | `true` for a token |
| `tapped`, `faceDown` | Its state |
| `place` | Its space in a game with lanes or a grid: `{ column, row, side }`, counted from 0 (`side` only in lanes), else `nil` |
| `leader` | `true` for a deck's leader (only present when true) |

A face-down card the controller does not control shows only its number and state, with `hidden = true`.

**Player details** (from `game.player` and `view().players`):

| Field | Contents |
| --- | --- |
| `index` | The player number |
| `resources` | List of `{ id, name, value }` |
| `pools` | List of `{ id, name, value }`, one per element |
| `outcome` | `nil` while playing, otherwise the result |
| `name` | The seat's name, if set |

**The view** (`game.view()`) has `turn`, `activePlayer`, `firstPlayer`, `phase` (with `id`), `players`, and `zones`. Each zone has `zone` (its key), `name`, `role`, `owner` (`nil` for shared zones), `visibility`, `count` and `cards` (`nil` when hidden).

### Changing the match: `cardforge.actions`

All actions need `game.modify`. Each action runs a built-in effect, so it follows exactly the same rules as the visual editor.

Arguments:

- **cards / targets**: a card number, a `{ kind, id }` table, or a list of those. `ctx.targets` can be passed straight in.
- **player**: a player number.
- **duration**: `"permanent"`, `"endOfTurn"`, `"endOfPhase"`, `"whileSourceInZone"`, or `{ type = "turns", turns = 2 }`. Leave it out for permanent.

| Action | Does | Built-in effect |
| --- | --- | --- |
| `damage(targets, amount, options)` | Lower a card's number field, or a player's resource. Options: `field` (card field key), `resource` (resource id, for players). | Deal damage |
| `heal(targets, amount, options)` | Raise it. Options: `field`, `resource`, `cap` (default `true`: not above the printed value). | Heal |
| `modify(cards, field, amount, duration)` | Add to a number field (negative to subtract). | Modify a value |
| `setValue(cards, field, value, duration)` | Set a number field. | Set a value |
| `addKeyword(cards, keywordId, values, duration)` | Give a keyword; `values` is a table of its values, or `nil`. | Give a keyword |
| `removeKeyword(cards, keywordId, duration)` | Take a keyword away. | Remove a keyword |
| `gainResource(player, resourceId, amount)` | Add to a resource (negative to subtract). | Change a resource |
| `setResource(player, resourceId, value)` | Set a resource. | Change a resource |
| `gainPool(player, elementId, amount)` | Add to an element pool. | Change an element pool |
| `setPool(player, elementId, value)` | Set an element pool. | Change an element pool |
| `draw(player, count)` | The player draws (default 1). Not limited by the draw limit. | Draw cards |
| `discard(targets, count)` | Discard these cards, or make these players discard `count` at random. | Discard |
| `move(cards, zone, options)` | Move cards to a zone. Options: `position` (`"top"`, `"bottom"`, `"random"`), `side` (`"owner"` or `"controller"`: whose zone). | Move cards |
| `destroy(cards)` | Move cards to their owner's discard zone. | Destroy |
| `sacrifice(cards, zone)` | The controller sacrifices cards they control (default zone: discard). | Sacrifice |
| `attach(cards, onto)` | Attach cards to another card. | Attach |
| `detach(cards, zone)` | Take attached cards off, to a zone (default: discard). | Detach |
| `summon(cards, options)` | Put cards into play without playing them. Options: `to` (zone), `checkRequirements` (default `false`). | Summon |
| `playCard(cards, options)` | Play cards as if a player played them. Options: `playedBy` (`"you"`, `"opponent"` or `"owner"`; default `"you"`), `to` (zone), `payCosts` (default `false`). | Play a card |
| `createToken(player, cardId, options)` | Create a copy of a project card for a player. Options: `zone`, `count` (default 1). | Create a token |
| `shuffle(player, zone)` | Shuffle a player's zone. | Shuffle |
| `counter(cards, name, amount)` | Add (negative: remove) named counters. | Counters |
| `tap(cards, mode)` | `"tap"` or `"untap"`. | Tap or untap |
| `turnFace(cards, side)` | `"down"` or `"up"`. | Turn face down or up |
| `flip(cards, side)` | `"other"` (default), `"back"` or `"front"`. | Flip double-sided cards |
| `goToPhase(phaseId)` | Once everything waiting has resolved, move to a later phase this turn. With no phase, end the turn. | Go to a phase |
| `extraTurn(player, count)` | The player takes extra turns after this one. | Extra turn |
| `restrict(cards, { what = "attack" })` | The cards can't attack (or, with `what = "block"`, can't block). | Can't attack or block |
| `extraPhase(phaseId, count)` | After this phase, the turn has extra copies of a phase. | Extra phase |
| `negate({ whose = "any", moveTo = "discard" })` | Cancel the ability this one responds to (only when it responds to something; by default only an opponent's). | Negate |

Ids for resources, elements, keywords, card types and project cards are the ids from your game setup. The easiest way to get one into a script is a `string` parameter that the card creator fills in, or reading it from a card (`card.cardTypeId`).

`cardforge.negate` has no Lua action yet; use the built-in Negate effect in the ability instead.

---

## 7. Condition effects

A condition effect answers yes or no. Use it as a **Custom** summoning requirement, or as a custom condition in an ability's **If** block.

```json
{
  "manifestVersion": 1,
  "id": "yourname.even-turns",
  "name": "Only on even turns",
  "version": "1.0.0",
  "apiVersion": "^1.1",
  "entry": "main.lua",
  "kind": "condition",
  "permissions": ["game.read"]
}
```

```lua
return {
  check = function(params, ctx)
    if cardforge.game.turn() % 2 == 0 then return true end
    return "only on even turns"
  end
}
```

`check` returns:

| Return | Meaning |
| --- | --- |
| `true` | Allowed |
| `false` | Not allowed |
| a string | Not allowed; the string is shown to the player as the reason |
| `{ ok = false, reason = "..." }` | Not allowed, with a reason (`{ ok = true }` allows) |

A condition must not change anything, which is why it may not ask for `game.modify`. When a requirement names a condition effect that is not installed, the play is refused and the player is told why.

---

## 8. Payment effects

A payment effect is a custom way to pay element costs. Choose **Custom** under **Element costs** in the rules (or on a card type), and name the effect.

The script provides two functions:

- `check(cost, ctx)` says whether the cost can be paid, with the same return values as a condition. It must not change anything.
- `pay(cost, ctx)` queues the actions that pay it.

`cost` is a table of element id to amount. `ctx.params` holds the payment method's settings from the rules, and `ctx.payment` lists the cards the player picked to pay with, if any.

This example pays each element point with 2 Life:

```lua
local function total(cost)
  local n = 0
  for _, amount in pairs(cost) do n = n + amount end
  return n
end

return {
  check = function(cost, ctx)
    local have = cardforge.game.resource(ctx.controller, ctx.params.life)
    if have > total(cost) * 2 then return true end
    return { ok = false, reason = "needs more than " .. (total(cost) * 2) .. " Life" }
  end,
  pay = function(cost, ctx)
    cardforge.actions.gainResource(ctx.controller, ctx.params.life, -total(cost) * 2)
  end
}
```

Here `life` is a parameter of the payment method holding the Life resource's id. A payment effect needs `game.read` and `game.modify`.

---

## 9. How actions are applied

This is the most important thing to understand about scripts:

**Actions are requests, not changes.** When you call `cardforge.actions.damage(...)`, nothing happens yet. The action is queued. When your script finishes **without an error**, all queued actions are applied in the order you called them. If the script errors at any point, **nothing** is applied, and the log says "Name failed and changed nothing: reason".

Two consequences:

1. A broken script can never leave the match half-changed.
2. **Reads see the board as it was when the script started.** If you damage a card and then read its health in the same script, you get the old value. Work out everything first, then queue the actions.

```lua
-- Wrong: expects to see the damage applied
cardforge.actions.damage(id, 2)
if cardforge.game.value(id, "health") <= 0 then ... end   -- still the old health

-- Right: calculate, then act
local hp = cardforge.game.value(id, "health")
cardforge.actions.damage(id, 2)
if hp - 2 <= 0 then cardforge.log("that will finish it") end
```

Applied actions go through the normal engine afterwards, so damage can still trigger "when a value changes" abilities, state checks can still destroy a card at 0 health, and so on.

A script can queue at most 1000 actions per run.

---

## 10. Hidden information

Scripts see exactly what the controller could see at the table, never more:

- `game.cards` returns `nil` for the opponent's hand and for every deck. `game.count` still works.
- `game.card(id)` returns `nil` for a card the controller cannot see.
- A face-down card controlled by the opponent shows only its number and state.

An action may only name a card the controller can see, or a card given to the script (its targets, groups, source, trigger or payment cards). Anything else is skipped with a log line: "Name named a card or player it cannot use; that action was skipped."

This is what makes custom effects safe for online play later: a script cannot be used to peek at an opponent's hand.

---

## 11. What Lua you can use

Available:

- `assert`, `error`, `ipairs`, `pairs`, `next`, `select`, `tonumber`, `tostring`, `type`, `rawequal`, `rawlen`, `getmetatable`, `setmetatable` (without `__gc`), `pcall`, `xpcall`;
- the `string`, `table`, `math`, `utf8` and `coroutine` libraries.

Not available, by design:

- `io`, `os`, `package`, `require`, `debug`: no files, network, programs or other modules;
- `load`, `loadstring`, `dofile`, `loadfile`, `string.dump`: no loading other code;
- `rawset`, `rawget`;
- `math.random`, `math.randomseed`: use `cardforge.random`, so that replays and online matches give the same results on every computer.

The `cardforge` table and the standard libraries are read-only. Precompiled Lua bytecode is refused; effects must be plain text.

Because of these rules, an effect from someone else cannot touch your files or computer. The worst it can do is play badly within the match.

---

## 12. Limits

| Limit | Value | What happens |
| --- | --- | --- |
| Instructions per run | 1,000,000 | The run stops with `instruction_limit` and changes nothing. Catching the error with `pcall` does not help. |
| Memory per run | 16 MB | Stops with `memory_limit`. |
| Actions per run | 1000 | |
| Log lines per run | 200, 1000 characters each | |
| Entry file size | 1 MB | The effect is invalid. |
| Pattern functions (`string.find`, `match`, `gmatch`, `gsub`) | Subject at most 8 KB, pattern at most 128 bytes, at most 2 of `*`, `+`, `-` | Refused with an error. |
| Abilities resolved from one player action | 200 | The rest are removed and the log says so (loop protection). |

These are generous for card effects. If you hit the instruction limit, look for a loop that never ends.

---

## 13. Errors and debugging

The quickest way to find a mistake is **Test run** in the Lua editor (Ctrl+Enter). It shows every `cardforge.log` line, also those written before an error, the line that failed, each action the script asked for, and the board before and after. Raise **Times in a row** to try scripts that keep something with `cardforge.state`.

**Before it runs.** On **Reload**, Homebrew checks the manifest, reads the entry file and compiles it without running it. Problems are listed next to the effect: a bad id, a missing file, a syntax error with its line number, an `apiVersion` that does not match. The functions inside (`execute`, `check`, `pay`) are only checked the first time the effect runs.

**While it runs.** A failing script never crashes Homebrew or the match. The step does nothing and the log shows why. The error kinds are:

| Error | Cause |
| --- | --- |
| `syntax` | The file does not compile |
| `runtime` | An error while running, with file and line: `yourname.hand-blast/main.lua:3: attempt to index a nil value` |
| `instruction_limit`, `time_limit`, `memory_limit` | A limit was reached |
| `permission_denied` | A function needs a permission the manifest does not list |
| `invalid_effect` | The file did not return a table with the function its kind needs |

**Tips:**

- Use `cardforge.log(...)` freely while developing; every line appears in the test bench log.
- Check for `nil`: `game.card` returns `nil` for cards the controller cannot see, and `ctx.targets` can be empty if every target became invalid.
- On the test bench, **See everything** and the card details show the in-match values your script reads. **Restart** replays the match with your edited script after a **Reload**.
- Give a seed on the test bench to replay the same shuffles and random numbers while you debug.

**On the Effects screen** you also see each custom effect this project uses, with warnings such as "not installed", "wrong kind", "missing required setting" or "version changed".

---

## 14. Installing, sharing and versions

### Where effects live

| Folder | Used for |
| --- | --- |
| `Documents\CardForge\CustomEffects\` (changeable in Settings) | Effects available to every project on this computer |
| `<project>\effects\` | Effects that travel with one project when it is shared |
| `builtin\effects\` in the Homebrew install | Official effects; never put your own here |

Drop a folder into the custom effects folder and click **Reload**. Restarting Homebrew also works. On the Effects screen, **Copy into project** puts an installed custom effect into the project's own `effects` folder, so the project carries it.

If two effects have the same id, the project's copy wins over the custom folder's, and within one folder the higher version wins. The duplication is reported.

### Sharing

- **With a project**: copy the effect into the project; it travels in `.cfproj` exports.
- **With an addon**: effects a project uses are packed into its addon automatically on **Export as addon**. The effect id must start with the addon's namespace, the first part of the addon id: addon `yourname.five-realms` may contain `yourname.scry`, not `someone.scry`.
- **With a published game**: custom effects the game uses are packed into the `.cfgame` and run in the Player under the same sandbox.

### Versions

- Bump `version` whenever you change an effect. When a project's recorded **major** version differs from the installed one, the Effects screen warns until you check the settings and accept the new version.
- Keep the same `id` forever. Cards store the id; a new id is a different effect.
- If you change parameters, add new ones with defaults rather than renaming old ones, so cards that already use the effect keep working.
- `apiVersion` follows semver too. New API functions raise the minor version, so `^1.1` keeps working on any 1.x API that is 1.1 or later.

---

## 15. Recipes

### Damage every enemy card in a zone

```lua
-- effect.json: targeting { "kind": "none" }, parameters amount (integer), zone (string, default "field")
return {
  execute = function(params, ctx)
    local opponent = 1 - ctx.controller   -- two-player games
    local cards = cardforge.game.cards(params.zone, opponent) or {}
    for _, c in ipairs(cards) do
      cardforge.actions.damage(c.instance, params.amount, { field = "health" })
    end
  end
}
```

### Draw until you have N cards

```lua
return {
  execute = function(params, ctx)
    local have = cardforge.game.count("hand", ctx.controller)
    if have < params.size then
      cardforge.actions.draw(ctx.controller, params.size - have)
    end
  end
}
```

### Coin flip with a bonus

```lua
return {
  execute = function(params, ctx)
    local amount = params.amount
    if cardforge.random(1, 2) == 1 then
      amount = amount * 2
      cardforge.log("heads: double damage")
    end
    cardforge.actions.damage(ctx.targets, amount, { field = "health" })
  end
}
```

### Count something across the match

```lua
-- Each time this runs, it grows stronger for the rest of the match.
return {
  execute = function(params, ctx)
    local n = (cardforge.state.get("casts") or 0) + 1
    cardforge.state.set("casts", n)
    cardforge.actions.damage(ctx.targets, n, { field = "health" })
    cardforge.log("cast number " .. n)
  end
}
```

### Buff the card that triggered the ability

```lua
-- Used on an ability like "When one of your cards enters the Field".
return {
  execute = function(params, ctx)
    if ctx.trigger == nil then return end
    cardforge.actions.modify(ctx.trigger, "attack", params.amount, "endOfTurn")
  end
}
```

### Give tokens equal to cards in the discard pile

```lua
-- parameters: token (string: the project card id of the token), zone (string, default "field")
return {
  execute = function(params, ctx)
    local n = cardforge.game.count("discard", ctx.controller)
    if n > 0 then
      cardforge.actions.createToken(ctx.controller, params.token, { zone = params.zone, count = math.min(n, 5) })
    end
  end
}
```
