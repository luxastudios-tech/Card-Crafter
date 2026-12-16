# Addons

An addon is one `.cfaddon` file that sets up a game in a project: card types, elements, resources, keywords, summoning requirements, rarities, templates, game rules, the assets they use, Lua effects and optional sample cards. Someone builds a game with CardForge's normal editors and exports it; anyone else imports the file. Every installed item will remember which addon and version it came from, so an addon can be updated and removed without losing the user's own edits.

Status: **milestone 3 of 6** ([approved plan](https://claude.ai/artifact/1PEiQ9uBZFdVaxdMAwwEzn)). CardForge can check an addon file, install it into an open project from the **Addons** screen, start a new project from a game addon, and **export any project as an addon**. The demo content is the official `cardforge.demo` addon. Updates, removal and the addon library folder come in milestones 4 to 6.

Code: `crates/cardforge-core/src/addons/` (`manifest.rs`, `package.rs`, `content.rs`, `install.rs`, `export.rs`, `demo.rs`, `mod.rs`). Tests: `crates/cardforge-core/tests/addons.rs` (checking), `tests/addon_install.rs` (installing) and `tests/addon_export.rs` (exporting); UI: `ui/src/routes/Addons.tsx`, `ui/src/routes/ExportAddon.tsx` and their tests.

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
  artwork/ icons/ backgrounds/ fonts/ sounds/   one level of files each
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
   - images and fonts are recognised from their first bytes, like any asset import, so an executable renamed to `.png` is refused, a font must be in `assets/fonts` and a sound in `assets/sounds`;
   - JSON, Lua, Markdown and text files must be UTF-8; only these are kept in memory. Assets stay in the zip and are read again, and their hash checked again, when installed;
   - every file must match its hash in `addon.json`, and every listed file must exist.
2. **Manifest** rules (above).
3. **Effects** (above).
4. **Content.** Keys, formats, counts and asset references are checked, then the whole content is installed into a throwaway in-memory database with the same validators and reference checks a real project uses: every item, the rules, every template (published), every card. Error messages name items by key. A `pack` may refer to zones and phases it does not define; they are reported as the zones and phases the project must have. Content that uses a dependency's items is checked fully at install, when the dependency is present, and the report says so.

## Installing

In the app: **Addons → Install addon…**, choose a `.cfaddon` file, then the wizard steps through **Details → Choices → Preview → Install**. A game addon can also start a new project: **Projects → New project → Start from an addon…**.

1. **Plan** (`install::plan`). The package is checked (above) and compared with the project. These block the install whatever is chosen: a failed check or incompatible version; the same addon already installed (the screen opens **Update** instead); a conflict declared by this addon or by an installed one; a missing dependency or one with the wrong version; a pack that uses zones or phases the project does not have, or a pack that needs rules when the project has none.
2. **Choices.** For every item whose name is already used in the project (same kind, names compared without case), the person picks:
   - **Rename** (default): the addon's item is added as "Fire (Five Realms)";
   - **Use existing**: the project's item is used, and the addon's references point at it;
   - **Replace**: the project's item is overwritten (needs confirmation).

   If the addon has rules and the project already has rules, the project's rules are **kept** by default; replacing them needs confirmation. Sample cards are **off** by default.
3. **Preview** (`install::preview`). The real install runs inside a transaction that is rolled back, so the preview cannot differ from the install. No files are copied.
4. **Install** (`install::install`). A safety backup is written first (`backups/pre-addon-<stamp>/`). Then, in one database transaction: the addon's row, items, rules, templates (published as version 1), effects, cards and asset records, followed by a reference check of the whole project. Asset files are copied under unique names (an identical file already in the project is reused). If anything fails, the transaction is rolled back, the copied files are removed, and the message starts with "nothing was installed". Bundled effects are copied to the project's `effects/` folder unless the project already has an effect with that id. Every card gets its id before anything is mapped, so cards and abilities can name cards in any order. Cards that the setup items or rules name are installed even when sample cards are off; a card whose name the project already has is linked to the project's card.

### Provenance

Migration 0006 adds two tables. `addons` holds one row per installed addon (id, version, name, type, manifest, package hash, install time). `addon_items` links each installed item to its addon by item key, with the item's id and a copy of its name and data as installed (`base_data`, plus a SHA-256 `base_hash`). An item counts as **changed by you** when its current name and data no longer match `base_hash`; updates use this to keep the user's edits. `project.json` lists the installed addons (id, name, version) so the list can be read without opening the database.

### The demo as an addon

The demo content is built in memory from `demo/demo.json` as the official addon `cardforge.demo` (version = the app version). Adding demo content installs that addon with **use existing** for every name clash, and keeps the demo's original ids, so saved demo decks keep working. Only an official package may keep its own ids; other addons always get new ids. Projects made before addons existed have their demo items linked to `cardforge.demo` when opened (matched by name, only for items still flagged as demo). Removing demo content forgets the removed items, and the addon itself once nothing of it is left. The demo elements each come with a simple default icon (`demo/icons/<element>.svg`), packaged as `assets/icons/<element>.svg` and installed like any addon asset; an element that already has an icon keeps it.

### Installing a game built on the demo into a project that has the demo

A game made from the demo content and exported as an addon carries copies of the demo items and cards. Installing it into a project that still has the demo (new projects include it by default) used to make every item clash with a demo item owned by `cardforge.demo`, which offered only **Rename** or **Use existing**: the default renamed all of them ("Fire (My game)"), the game's cards were skipped because demo cards of the same name existed, so later updates of the game changed nothing, and the demo decks kept pointing at the old demo cards. Now:

- A clash with an item that is still marked as demo (never edited) is a **demo clash** (`Conflict.demo`): the addon's version **replaces** it by default, keeping its id, and needs no confirmation. Rename and Use existing are still offered.
- Untouched demo rules (`InstallPlan.rulesDemo`) default to the addon's rules in the wizard, also without confirmation.
- With sample cards on (the default when there are demo clashes), a demo card of the same name takes the addon's version in place (`InstallReport.cardsReplaced`), keeping its id, so demo decks still find it.
- What the addon replaces belongs to the addon from then on (the demo addon forgets it), so updates of the game reach it.

Tests: `crates/cardforge-core/tests/demo_upgrade.rs`.

### Updating the demo content

Each CardForge release can ship newer demo content (`demo/demo.json`, packaged as `cardforge.demo` at the app's version). A project never gets it automatically. **Game setup** checks (`addons::demo::update_check`) and, only when the project has demo content from an older version and the newer demo would actually change something in it, shows a note with **Review the update…** and **Not now**, plus an **Update demo content…** button. **Not now** hides the note for that project until the next release; the button stays. The update runs through the same wizard and engine as any addon update (Changes → Preview → Updated, a `pre-addon-update` backup, one transaction), with stricter rules for the demo (`update::is_demo_pkg`):

- Only items **still marked as demo** and unchanged since the demo installed them are updated. An item counts as changed if its contents differ from the installed copy *or* it is no longer marked as demo (any edit clears the mark, even one that was later put back).
- Changed items are listed as **your changes kept** with no choice: the demo update has no "take the new version" or "keep both".
- Demo items the person deleted stay deleted unless they pick **Add it back**. A demo item the new version drops is removed only if unchanged and unused; a changed one is kept as an ordinary project item.
- Updated and new items stay marked as demo, so **Remove demo content** still finds them. New demo cards keep the demo's own ids.
- Saved demo decks are not touched or re-added.

Tests: `crates/cardforge-core/tests/demo_update.rs`; UI: `ui/src/setup.test.tsx` ("demo content updates").

## Updating

In the app: **Addons → Update…** on an installed addon, or **Install addon…** with a newer file of an addon that is already installed. The wizard steps through **Changes → Preview → Updated**.

1. **Plan** (`update::plan`). The file must be the same addon id at a different version, and pass the same checks as an install (dependencies, conflicts, compatibility). The same version is refused. An older version is allowed, but needs confirmation.
2. **Changes.** Every item is compared three ways: as the old version installed it (`addon_items.base_data`), as the project has it now, and as the new version has it.

   | You changed it | The new version changed it | Result |
   | --- | --- | --- |
   | no | no | not listed |
   | no | yes | **updated** |
   | yes | no | **your changes kept** |
   | yes | yes | you choose: **keep mine** (default), **take the new version** (needs confirmation), or **keep both** (the new version is added under a new name and becomes the addon's item) |

   Also: an item that is **new** in this version is added (renamed if the name is taken). An item the new version **no longer has** is removed if you did not change it and nothing uses it; if you changed it, it is kept by default; a kept item becomes an ordinary project item. An item **you deleted** stays deleted unless you choose **add it back**. Rows with a choice can be opened side by side (**Compare**), showing only the fields that differ.
3. **Templates.** An updated template is published as a new template version ("From Five Realms 1.1.0"). Cards stay on the version they use until you apply it with **Review update** on the Templates screen, so an update never changes how a card looks by itself.
4. **Sample cards** follow the same table, except that the update never deletes a card. New sample cards are added only if the addon's sample cards were installed before.
5. **Effects.** A bundled effect whose files differ is replaced as a whole folder. If you changed its `effect.json`, keep mine is the default. Replaced folders are moved to `backups/trash/`.
6. **Preview and update.** As with installs, the preview is the real update in a transaction that is rolled back. The update writes `backups/pre-addon-update-<stamp>/` first and runs in one transaction with a reference check; new effect folders are staged and swapped in only after it commits. When you keep your version in a conflict, the new version becomes the base, so the item still counts as changed and the next update asks again.

## Removing

In the app: **Addons → Remove…**. A preview lists what will be removed and what will be kept, with the reason for each kept item ("you changed it", "still used by card "My card""). Removing writes `backups/pre-addon-remove-<stamp>/` first, then in one transaction:

- sample cards you did not change are deleted, unless something that stays names them (a kept card's ability that creates one as a token); changed ones are kept;
- setup items you did not change are deleted unless something still uses them (repeated until nothing more can go); the rest are kept as ordinary project items;
- the game rules are deleted only if you did not change them and nothing kept still uses their zones or phases;
- bundled effects that nothing uses and that you did not change are moved to `backups/trash/`; images and fonts the addon added are removed once nothing uses them.

Removal is refused while another installed addon depends on it. The demo content is updated and removed from **Game setup** (**Update demo content…**, **Remove demo content**), which have their own previews.

## Dependencies

Dependencies are checked, never downloaded (`addons::deps`).

- **Where they come from.** A required dependency must be installed in the project already, or be a valid file in the addon library. Library dependencies are installed first, dependencies before the addons that need them, choosing the highest version that fits the range. The install plan lists them in order ("installed first, from your addon library"), and the whole chain is one preview, one backup and one transaction. Dependencies install with the default choices (rename on name clashes, keep the project's rules, no sample cards).
- **Ranges** use semver (`^1.0`, `>=1.2 <2`). If the project already has a version that does not fit, the install is refused and the installed addons that need the current version are named ("Thunder pack needs Five Realms ^2.0, but this project has version 1.0.0 (Storm pack needs ^1.0)"). Within one chain, two addons that need versions no single version fits are refused as a **version clash** naming both. Updating an addon to a version that an installed addon's range does not accept is refused the same way.
- **Cycles** are refused at install, naming the addons ("dependency cycle: Alpha needs Beta needs Alpha").
- **Optional dependencies** are never installed automatically. When one is absent, references to its items are left out (list entries and object entries that name one are removed), with a warning listing what was skipped.
- **Removing** an addon is refused while another installed addon needs it (see Removing).

## Addon library

A global folder, `Documents\CardForge\Addons\` by default, set in **Settings → Folders** next to the custom effects folder (`addonLibraryDirectory` in the configuration). It is a shelf of `.cfaddon` files: projects never depend on it, because installing copies everything in.

**Addons → Library** lists each file with its status: **Ready** (valid), **Needs a newer CardForge** (incompatible) or **Cannot be used** (invalid, with the reasons), the same checks as any addon file. Actions: **Reload**, **Show folder**, and **Install** (or **Update to this** for a newer version of an installed addon). On **This project**, an installed addon with a newer valid version in the library shows **Update to <version>**. **New project** can also start from a game addon in the library.

## Exporting

In the app: **Addons → Export as addon…**. Any project can export; there is no separate authoring tool.

1. **Describe it.** Id (`author.addon-name`), name, version, kind (game or pack), author, description, license and tags. A first export suggests `me.<project name>`. After the first export the id is fixed for the project, so people who installed the addon can update it later.
2. **Choose what goes in.** Items by kind, the game rules, and sample cards. Everything a chosen item needs is added automatically, found with `setup::refs::collect` (the same references the delete checks use), and the screen says what needs it ("needed by card type Unit (default template)"). Soft links are not followed: an element interaction with an element that is not exported, or a rarity copy limit for a rarity that is not exported, is left out of the file. Zones and phases a pack uses become the zones and phases the target game must have.
3. **Assets and effects.** Images and fonts the exported items use are packed under `assets/<kind>/` (a file from the project's Other folder goes under `fonts/`, `sounds/` or `artwork/` by its type). Custom Lua effects they use are packed under `effects/<folder>/` (only `effect.json` and `.lua` files); effects that ship with CardForge are not packed. A packed effect must use the addon's namespace (the first part of its id), otherwise the export is refused.
4. **Other addons.** Items that came from another installed addon are not copied: that addon becomes a dependency with the range `^<installed version>`, and references point at its items (`addon:key`). The author can choose to copy them instead. Demo items are always copied.
   Cards that included data names (the token a "create a token" ability makes) come too, and are listed as needed by that card or item. Card params are not references in `setup::refs`, so they are found by their ids.
5. **Check.** The package is built in memory, read back with the normal reader, and checked like any downloaded addon, including the install into an empty in-memory project. Nothing is written unless it passes.
6. **Write.** `exports/<name>-<version>.cfaddon` in the project, or a chosen file. An existing file is never replaced. Templates are exported as their latest published version (unpublished changes are reported). A `README.md` is generated from the description.

### Stable keys and versions

The first export gives each item an item key from its kind and name (`element.fire`, `cardtype.unit`, `card.ember-scout`), made unique with `-2`, `-3`. Migration 0007 stores them (`addon_export_keys`), and every later export reuses them, so renaming "Fire" to "Flame" is still `element.fire`. A key is never given to another item, even after its item leaves the export. The suggested next version is a major bump when an item from the last export is left out, a minor bump when items are added, and a patch otherwise. The version must be higher than the last export.

## Relation to other formats

- **Rule set files** stay as they are: a one-time copy with no provenance. An addon is the tracked, updatable form.
- **`.cfeffect`** (reserved) will be an addon of type `pack` that contains only effects, so there is one sharing format.
- **`.cfproj`** is a whole project, including its cards and database; an addon is reusable setup.

## What comes next

| Milestone | Adds |
| --- | --- |
| 2 (done) | Install into a new or existing project with conflict choices, a preview, a backup and one transaction; provenance tables; the install wizard; demo content becomes the official `cardforge.demo` addon |
| 3 (done) | Export as addon from any project, with automatic references, stable keys and a check install |
| 4 (done) | Updates (three-way, user edits kept by default) and removal |
| 5 (done) | Dependencies and the addon library folder |
| 6 | An original example addon, an authoring guide, `.cfeffect` as an effects-only pack |
