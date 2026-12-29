# Architecture

Homebrew has three layers. The React interface only displays data and calls commands. The Tauri shell owns the window and turns those commands into calls on the core. The headless Rust core owns every file, the database, and the Lua sandbox.

```
React + TypeScript UI  (ui/)
      │  invoke("command", args)            cfasset://<asset-id> for images
      ▼
Tauri shell            (crates/cardforge-app)   commands.rs, protocol.rs, state.rs
      │  plain Rust calls
      ▼
cardforge-core         (crates/cardforge-core)  no Tauri, no UI dependencies
  config      project      db      assets      backup      extensions      scripting      engine      addons      publish
      │
      ▼
User data on disk: config.json, project folders (project.json + game.db + assets/), CustomEffects/
```

Homebrew Player (`crates/cardforge-player`, `ui/player.html`) is a second
Tauri shell over the same core. It plays published games and cannot change
projects; see [player.md](player.md).

Online matches are a crate of their own, `crates/cardforge-net`, on top of the
core: the host's side, a player's side and the messages between them. The core
knows nothing about it; see [online.md](online.md).

Fetching from a web address is also a crate of its own, `crates/cardforge-web`,
used for live updates. What is fetched is checked by the core, which never
goes online; see [live-updates.md](live-updates.md).

## Rules the code follows

- **The core has no UI dependency.** `cardforge-core` does not depend on Tauri. It is tested headlessly and can later run inside a multiplayer server.
- **The UI never touches files.** Every read and write goes through a command in `crates/cardforge-app/src/commands.rs`. Images reach the WebView through the `cfasset` protocol, which only serves registered asset ids of the open project.
- **Game rules are data.** Phase 1 hardcodes no game concepts. Future tables use a JSON column for user-defined properties next to indexed core columns, so card types can define their own fields without schema changes.
- **Scripts request, the engine applies.** Lua effects queue actions through the `cardforge` API. Nothing changes unless the script finishes successfully. This keeps the engine authoritative, which hidden information and multiplayer will need.
- **User content is never deleted silently.** Asset removal moves files to `backups/trash/`. Restoring a backup first saves the current state. Exports and imports never overwrite. Destructive commands require an explicit `confirmed: true`.

## Core modules

| Module | Responsibility | Docs |
| --- | --- | --- |
| `addons` | `.cfaddon` packages: manifest, safe reader, checks, install with conflict choices and preview, export with stable keys, three-way updates and removal, dependencies and the addon library, provenance, the demo as an official addon | [addons.md](addons.md) |
| `plugins` | Official plugins: signed `.cfplugin` packages, installing and downloads, running their programs, checking what they answer | [plugins.md](plugins.md) |
| `publish` | Signed `.cfgame` packages: publisher key (Ed25519) with backup and restore, pre-publish checks, the signed package format and its reader, installing a published game into a fresh project, update rules, standalone zips with Homebrew Player | [publishing.md](publishing.md) |
| `player` | Homebrew Player's library: install, update and remove published games, players' decks by card key, finding a game bundled next to the program | [player.md](player.md) |
| `terms`, `agreements` | The texts people agree to, and the signed record of who agreed to what | [terms.md](terms.md) |
| `updates` | Live updates: the signed live file, the folder a creator uploads, what an installed game accepts from it | [live-updates.md](live-updates.md) |
| `limited` | Sealed and draft events from the game's packs: sealed pools, pick-and-pass drafting against computer drafters, deck checks against the pool, rival decks and matches | [limited.md](limited.md) |
| `config` | External `config.json`: load, per-field recovery, atomic save, backup copy | [configuration.md](configuration.md) |
| `project` | Create, open, save, duplicate, list and validate projects; single-writer lock | [project-format.md](project-format.md) |
| `db` | Per-project SQLite: connection, migrations, transactions, integrity checks | [database.md](database.md) |
| `frames` | The creator's frame library: templates saved for any project | [templates.md](templates.md) |
| `exports` | Writes the files the UI draws (sheets, saved objects), and remembers printed slips | [decks.md](decks.md) |
| `assets` | Import with content-type detection, dedupe, overwrite protection, trash, scan | [assets.md](assets.md) |
| `backup` | Automatic and manual backups, restore, `.cfproj` export/import | [project-format.md](project-format.md) |
| `extensions` | Effect manifest validation, three-source discovery, registry | [extensions.md](extensions.md) |
| `scripting` | Lua 5.4 sandbox and scripting API v1 (proof of concept) | [scripting.md](scripting.md) |
| `engine` | Runs matches: zones, card instances, turns and phases, playing cards with requirements and costs, abilities and the stack, element payments, state checks, win conditions, per-player views, replays; the computer opponent (`engine::ai`), which reads each game's rules and plays through ordinary commands, and creator-made opponents (`setup::opponents`) | [engine.md](engine.md), [mechanics.md](mechanics.md), [ai.md](ai.md), [ai-opponents.md](ai-opponents.md) |
| `effects` | The built-in effect catalog (manifests) and ability validation, shared by the editor and the engine | [mechanics.md](mechanics.md) |
| `fsutil` | Atomic writes, safe names, hashing | |

## UI structure

- `ui/src/nav.ts` is the navigation registry. Sections planned for later phases appear disabled with their phase number, never as empty screens (none are left now that Game Studio is open). A later phase adds its route in `App.tsx` and sets `available: true`.
- `ui/src/api/client.ts` is the only module that calls the core. Tests mock it. `ui/src/studio/windows.ts` opens extra windows and carries word of changes between them. `ui/src/studio/UndoButtons.tsx` undoes saved changes; a screen with unsaved work says so with `useUnsaved(dirty)`, so it is not loaded again without asking.
- `ui/src/state/AppContext.tsx` holds app info, configuration and the open project.

## Future compatibility

- **Game engine:** the `engine` module (Phase 5, milestone 1) uses a command and event model with a seeded generator. Effects (milestone 2) run as engine actions inside the same command, the model the scripting API uses. The Phase 7 game table builds on its commands and views.
- **Multiplayer (Phase 8):** milestones 1 to 3 are built, see [online.md](online.md). Hidden information is enforced by the engine filtering state per player, not by the UI.
- **Effect library growth:** effect ids are namespaced and permanent. An official effect can declare `replaces` to take over a custom effect's id without breaking cards.
