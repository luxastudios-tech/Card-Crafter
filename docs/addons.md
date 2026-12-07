# Addons

An addon is one `.cfaddon` file that sets up a game in a project: card types, elements, resources, keywords, summoning requirements, rarities, templates, game rules, the assets they use, Lua effects and optional sample cards. Someone builds a game with CardForge's normal editors and exports it; anyone else imports the file. Every installed item will remember which addon and version it came from, so an addon can be updated and removed without losing the user's own edits.

Status: **milestone 1 of 6** ([approved plan](https://claude.ai/artifact/1PEiQ9uBZFdVaxdMAwwEzn)). CardForge can read and fully check an addon file (`addons::inspect`). Installing into a project, exporting, updates, dependencies and the Addons screen come in milestones 2 to 6, so there is no screen yet.

Code: `crates/cardforge-core/src/addons/` (`manifest.rs`, `package.rs`, `content.rs`, `mod.rs`). Tests: `crates/cardforge-core/tests/addons.rs`.

An addon carries data and sandboxed Lua only. Nothing in a package runs outside the [Lua sandbox](scripting.md), and checking a package never runs its scripts.

## Package layout

A `.cfaddon` file is a zip. Only these paths are allowed; anything else refuses the whole file.

```
addon.json            manifest (required)
README.md             optional, shown as plain text
LICENSE.txt           optional
content/
  setup.json          setup items and optional rules
  cards.json          optional sample cards
  decks.json          reserved for the Deck Builder; refused for now
assets/
  artwork/ icons/ backgrounds/ fonts/   one level of files each
effects/
  <folder>/effect.json + .lua files     one folder per Lua effect
preview/              optional cover image and screenshots
```

## addon.json

```json
{
  "manifestVersion": 1,
  "id": "pixxel.five-realms",
  "name": "Five Realms",
  "version": "1.2.0",
  "type": "game",
  "author": "Pixxel",
  "description": "Five colored realms, mana from land cards, creature and spell frames.",
  "license": "CC-BY-4.0",
  "tags": ["fantasy", "five-color"],
  "cover": "preview/cover.png",
  "compatibility": { "minAppVersion": "0.1.0", "contentFormat": 1, "scriptingApi": "^1.1" },
  "dependencies": [ { "id": "pixxel.core-keywords", "version": "^1.0", "optional": false } ],
  "conflicts": [ { "id": "someone.other-realms", "reason": "Defines the same zones" } ],
  "contents": { "cardTypes": 4, "elements": 5, "keywords": 12, "templates": 3, "assets": 6, "effects": 2, "cards": 20 },
  "files": { "content/setup.json": "sha256:…", "effects/scry/main.lua": "sha256:…" }
}
```

| Field | Rule |
| --- | --- |
| `manifestVersion` | Must be `1`. A newer number is refused with "Update CardForge to open it". |
| `id` | Same rules as effect ids: lowercase `author.addon-name`, at least two parts, at most 100 characters. `cardforge.` is reserved for official addons. Permanent. |
| `name` | 1 to 120 characters. |
| `version` | Semver. |
| `type` | `game` (may bring game rules) or `pack` (adds items to an existing game; may not bring rules). |
| `author`, `description`, `license` | Optional; at most 100, 2000 and 100 characters. The author is shown as written in the file; it is not verified. |
| `tags` | Up to 20, each 1 to 30 characters. |
| `cover` | A file in `preview/`. |
| `compatibility.minAppVersion` | Semver. Newer than this CardForge → **incompatible**. |
| `compatibility.contentFormat` | Version of the files in `content/`. This CardForge reads `1`. Newer → **incompatible**. |
| `compatibility.scriptingApi` | Optional semver requirement on the scripting API. Not matching → **incompatible**. Each effect's own `apiVersion` is checked too. |
| `dependencies` | Other addons by id and semver range, `optional` true or false. Not itself, no duplicates, at most 50. |
| `conflicts` | Addons that cannot share a project with this one, with a reason. |
| `contents` | Count per kind: `cardTypes`, `elements`, `resources`, `keywords`, `requirements`, `rarities`, `templates`, `assets`, `effects`, `cards`. Must match the content exactly; a missing key counts as 0. |
| `files` | `sha256:<hex>` for every file except `addon.json`. A missing, extra or changed file is refused. This catches damage and tampering; it does not prove who made the file. |
| other fields | Kept untouched, so a newer CardForge's additions survive. |

JSON Schema for editors: [`schemas/addon-manifest.schema.json`](../schemas/addon-manifest.schema.json). The authoritative validation is in Rust.

## Content format 1

`content/setup.json` is the [rule set format](game-setup.md#rule-set-files) with one change: items have a stable **item key** instead of a project id, and every reference inside the content uses keys.

```json
{
  "format": "cardforge.addon.setup",
  "formatVersion": 1,
  "items": [
    { "key": "element.fire", "kind": "element", "name": "Fire",
      "data": { "color": "#e4572e", "iconAssetId": "assets/icons/fire.png", "relations": { "element.earth": "strong" } } }
  ],
  "rules": { }
}
```

`content/cards.json`:

```json
{
  "format": "cardforge.addon.cards",
  "formatVersion": 1,
  "cards": [
    { "key": "card.ember-scout", "cardType": "cardtype.unit", "name": "Ember Scout",
      "values": { "element": ["element.fire"], "attack": 1 }, "template": "template.unit-frame" }
  ]
}
```

- **Item keys** are 2 to 6 dot-separated parts of lowercase letters, digits, hyphens and underscores, at most 80 characters (`element.fire`, `frame.creature`). They are unique across the whole addon and never change between versions, even when an item is renamed. That is how a later version is recognised as an update to the same item.
- **References** to another item use its key. Any text value that equals a key exactly is treated as a reference, so keys look like `kind.name` to avoid clashing with ordinary text.
- **Assets** are referenced by their path in the package, such as `assets/icons/fire.png`.
- **Items of a dependency** are referenced as `<addon id>:<item key>`, such as `pixxel.core-keywords:keyword.flying`. The addon must list that dependency.
- An addon may only reference its own items and its dependencies' items, never the user's own content.
- `rules` is only allowed in a `game` addon.

## Bundled effects

Each `effects/<folder>` holds an `effect.json` and its Lua files, in the same format as [custom effects](extensions.md). Every effect is validated with the same rules installed effects follow (manifest, entry file, size, UTF-8 text, compile check without running, `apiVersion`), plus two addon rules:

- the effect id must start with the addon's namespace (the first part of the addon id), so `pixxel.five-realms` may contain `pixxel.scry` but not `someone.scry` or `cardforge.scry`;
- two folders cannot use the same id.

The check also finds every place the content uses a custom effect. A bundled effect used as the wrong kind (for example a condition effect as an ability step) is an error. An effect that is used but not bundled is a warning: it has to be installed separately.

The report includes a plain summary of what the scripts may do, built from their permissions, for example: "This addon contains 2 scripts. They can read the match and change it (for example damage, draw or move cards). Scripts cannot read files, use the network or run programs."

## How a package is checked

`addons::inspect(path, sandbox)` never changes anything and never fails: it returns a report with a status (**valid**, **incompatible** or **invalid**), the manifest, errors, warnings, counts, the bundled effects and the script summary.

1. **Safe reading** (`package::read`). Every zip entry is streamed once:
   - names with `..`, absolute paths, drive letters, backslashes, control characters or hidden parts (starting with `.`) are refused, and so are symbolic links and two names that differ only in case (they would collide on Windows);
   - every file must be in the layout above;
   - limits are enforced on the bytes actually read, not on the sizes the zip claims: 10,000 files, 2 GB in total, 50 MB per file (the same limit as importing an asset), 20 MB per text file, and files over 1 MB may not expand more than 100 times (zip bombs);
   - images and fonts are recognised from their first bytes, like any asset import, so an executable renamed to `.png` is refused, and a font must be in `assets/fonts`;
   - JSON, Lua, Markdown and text files must be UTF-8; only these are kept in memory. Assets stay in the zip and are read again, and their hash checked again, when installed;
   - every file must match its hash in `addon.json`, and every listed file must exist.
2. **Manifest** rules (above).
3. **Effects** (above).
4. **Content.** Keys, formats, counts and asset references are checked, then the whole content is installed into a throwaway in-memory database with the same validators and reference checks a real project uses: every item, the rules, every template (published), every card. Error messages name items by key. A `pack` may refer to zones and phases it does not define; they are reported as the zones and phases the project must have. Content that uses a dependency's items is checked fully at install, when the dependency is present, and the report says so.

## Relation to other formats

- **Rule set files** stay as they are: a one-time copy with no provenance. An addon is the tracked, updatable form.
- **`.cfeffect`** (reserved) will be an addon of type `pack` that contains only effects, so there is one sharing format.
- **`.cfproj`** is a whole project, including its cards and database; an addon is reusable setup.

## What comes next

| Milestone | Adds |
| --- | --- |
| 2 | Install into a new or existing project with conflict choices, a preview, a backup and one transaction; provenance tables; the install wizard; demo content becomes the official `cardforge.demo` addon |
| 3 | Export as addon from any project, with automatic references, stable keys and a check install |
| 4 | Updates (three-way, user edits kept by default) and removal |
| 5 | Dependencies and the addon library folder |
| 6 | An original example addon, an authoring guide, `.cfeffect` as an effects-only pack |
