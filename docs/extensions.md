# Extensions (custom effects)

An effect is a folder with an `effect.json` manifest and a Lua entry file. Phase 1 discovers, validates and lists effects (Settings, **Effect extensions**). Attaching effects to cards comes in Phase 5 with the visual effect editor.

## Where effects come from

| Source | Folder | Notes |
| --- | --- | --- |
| Official | `builtin/effects/` inside the install | Read-only, replaced on update. Ids must start with `cardforge.` |
| Project | `<project>/effects/` | Travels with the project when it is shared |
| Custom | `Documents\CardForge\CustomEffects\` (configurable) | To install an effect, drop its folder here and click **Reload** |

Only direct subfolders are scanned. Symlinks and folders starting with `.` are ignored. A missing source folder counts as empty.

## Installing an effect

1. Copy the effect folder (for example `chain-lightning/` containing `effect.json` and `main.lua`) into the custom effects folder. **Settings, Folders, Show** opens it.
2. In **Settings, Effect extensions**, click **Reload**. Restarting CardForge also works.
3. Check its status. Invalid effects stay listed with the exact reason.

## effect.json

```json
{
  "manifestVersion": 1,
  "id": "pixxel.chain-lightning",
  "name": "Chain Lightning",
  "description": "Deals damage that jumps between targets.",
  "version": "1.0.0",
  "author": "Pixxel",
  "apiVersion": "^1.0",
  "entry": "main.lua",
  "parameters": [
    { "key": "amount", "type": "integer", "required": true, "min": 0 },
    { "key": "jumps", "type": "integer", "default": 2, "min": 1, "max": 5 },
    { "key": "element", "type": "choice", "choices": ["fire", "storm"], "default": "storm" }
  ],
  "targeting": { "kind": "entity", "count": { "min": 1, "max": 1 } },
  "permissions": ["game.read", "game.modify"],
  "replaces": []
}
```

| Field | Rule |
| --- | --- |
| `manifestVersion` | Must be `1`. |
| `id` | Namespaced, lowercase: `author.effect-name` (letters, digits, hyphens, dot-separated, at least two parts, at most 100 characters). `cardforge.` is reserved for official effects. Ids are permanent. |
| `version` | Semver, e.g. `1.0.0`. |
| `apiVersion` | Semver requirement on the scripting API, e.g. `^1.0`. Not matching → **incompatible**. |
| `entry` | A `.lua` file inside the folder (no absolute paths, no `..`), at most 1 MB, UTF-8 text. |
| `parameters` | Unique identifier keys. Types: `integer`, `number`, `string`, `boolean`, `choice` (needs `choices`). Optional `label`, `description`, `required`, `default` (checked against type and range), `min`, `max`. |
| `targeting` | `kind` is `none`, `player`, `card` or `entity`; `count.min` ≤ `count.max`. |
| `permissions` | Subset of `game.read`, `game.modify`. |
| `replaces` | Ids this effect supersedes. |

JSON Schema for editors: [`schemas/effect-manifest.schema.json`](../schemas/effect-manifest.schema.json). The authoritative validation is in Rust (`crates/cardforge-core/src/extensions/manifest.rs`).

## Validation and status

1. `effect.json` exists and parses.
2. Field rules above.
3. Entry file exists, is small enough, is text, and **compiles** in the Lua sandbox. It is not run.
4. `apiVersion` matches the app's scripting API.

| Status | Meaning |
| --- | --- |
| valid | Usable |
| incompatible | Well-formed, but needs a different scripting API version |
| invalid | Anything else is wrong; the reasons are listed |

## Duplicate ids

If several valid effects share an id, one is chosen and the duplication is reported:

1. source priority: official, then project, then custom;
2. within one source, the highest version.

## Promotion to official

When a custom effect is adopted into the official library, the official manifest lists the old id in `replaces`. Lookups for the old id resolve to the official effect, so existing cards keep working.

## Packs (reserved)

The `.cfeffect` extension is reserved for zipped effect folders. Not implemented in Phase 1.
