# Extensions (custom effects)

An effect is a folder with an `effect.json` manifest and a Lua entry file. Homebrew discovers, validates and lists effects (the **Effects** screen and Settings, **Effect extensions**); valid effects appear in the visual ability editor with a form built from their parameters.

A complete example to copy is in [`examples/effects/chain-lightning`](../examples/effects/chain-lightning): drop the folder into the custom effects folder, press **Reload** on the Effects screen, add it to a card's ability and play the card on the Test bench. Its README walks through each step.

## Where effects come from

| Source | Folder | Notes |
| --- | --- | --- |
| Official | `builtin/effects/` inside the install | Read-only, replaced on update. Ids must start with `cardforge.` |
| Project | `<project>/effects/` | Travels with the project when it is shared |
| Custom | `Documents\CardForge\CustomEffects\` (configurable) | To install an effect, drop its folder here and click **Reload** |

Only direct subfolders are scanned. Symlinks and folders starting with `.` are ignored. A missing source folder counts as empty.

## Installing an effect

1. Copy the effect folder (for example `chain-lightning/` containing `effect.json` and `main.lua`) into the custom effects folder. **Settings, Folders, Show** opens it.
2. In **Settings, Effect extensions**, click **Reload**. Restarting Homebrew also works.
3. Check its status. Invalid effects stay listed with the exact reason.

## Writing effects inside Homebrew

The Lua editor (Effects > New Lua effect, code in `extensions/authoring.rs`) writes the same folders. What it may touch:

- New effects go in a new folder named after the id, in the custom effects folder or the project's `effects` folder. An id that is already installed is refused.
- Existing effects are changed only when they are real folders directly inside one of those two (links are refused). Official effects are read-only.
- A folder the editor made has an empty `.made-here` file. Any other effect opens read-only until its user says it is theirs to change.
- A save is refused if either file changed on disk since it was opened. The id and the entry file name never change.
- The files a save replaces are kept in `.backups/<folder>/`, beside the effect folders, 20 per effect. Folders that start with a dot are not effects.
- Settings in `effect.json` that this version does not know are kept.

A test run (`engine/tryout.rs`) puts the unsaved script on a pretend board made of the project's cards, under the same sandbox, limits and permissions as in a match. The open match and the project are never touched.

## effect.json

```json
{
  "manifestVersion": 1,
  "id": "pixxel.chain-lightning",
  "name": "Chain Lightning",
  "description": "Deals damage that jumps between targets.",
  "version": "1.0.0",
  "author": "Pixxel",
  "apiVersion": "^1.1",
  "entry": "main.lua",
  "kind": "action",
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
| `kind` | `action` (default), `condition` or `payment`. Decides which functions the script provides and where the effect can be used; see [scripting.md](scripting.md). A `condition` effect may not ask for `game.modify`. |
| `entry` | A `.lua` file inside the folder (no absolute paths, no `..`), at most 1 MB, UTF-8 text. |
| `parameters` | Unique identifier keys. Types: `integer`, `number`, `string`, `boolean`, `choice` (needs `choices`). Optional `label`, `description`, `required`, `default` (checked against type and range), `min`, `max`. |
| `targeting` | `kind` is `none`, `player`, `card` or `entity`; `count.min` ≤ `count.max`. |
| `permissions` | Subset of `game.read`, `game.modify`. |
| `replaces` | Ids this effect supersedes. |

JSON Schema for editors: [`schemas/effect-manifest.schema.json`](../schemas/effect-manifest.schema.json). The authoritative validation is in Rust (`crates/cardforge-core/src/extensions/manifest.rs`).

## Validation and status

1. `effect.json` exists and parses.
2. Field rules above.
3. Entry file exists, is small enough, is text, and **compiles** in the Lua sandbox.
4. Its top level is run once in the sandbox, with a `cardforge` table that holds only `apiVersion`, and must return a table with the functions its kind needs: `execute` (action), `check` (condition), or `check` and `pay` (payment). A top level that fails because it calls the API is not reported here; keep API calls inside the functions.
5. `apiVersion` matches the app's scripting API.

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

## Projects that use custom effects

Homebrew finds every place a project uses a custom effect: steps of card abilities and keyword behaviors, custom summoning requirements and conditions, and custom payment methods. It records each effect's id, version and source in the project database (`extension_refs`) and in `project.json` (`extensions`), so a shared project lists what it needs.

The **Effects** screen shows this list. The report (`custom_effect_report`) also lists warnings, which never stop the project from opening:

| Warning | Meaning |
| --- | --- |
| not installed | No valid effect has this id; matches skip it with a log line |
| incompatible or broken | The effect is installed but cannot run |
| wrong kind | For example a condition effect used as an ability step |
| unknown or invalid setting | A stored parameter no longer exists or no longer passes the manifest's rules |
| missing required setting | A required parameter has no value and no default |
| version changed | The installed major version differs from the one recorded; check the settings, then accept the new version (`accept_effect_versions`) |

The recorded version stays until it is accepted, so the warning does not disappear on its own.

## Copying an effect into a project

`copy_effect_into_project` copies an installed custom effect folder into the project's own `effects` folder, so the project carries it when shared. Project effects win over custom ones with the same id (see Duplicate ids). The copy refuses official and project effects, folders over 200 files or 20 MB, and a name that already exists in the project; hidden files are skipped.

## Packs (reserved)

The `.cfeffect` extension is reserved. Effect packs will be addons of type `pack` that contain only effects; see [addons.md](addons.md).
