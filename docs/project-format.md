# Project format

A project is a folder. The folder name is only a label: the project's identity is the UUID in `project.json`. Renaming or moving the folder never breaks anything.

```
<Project>/
  project.json          manifest (identity, versions, dependencies)
  project.json.bak      previous manifest, written on every save
  database/game.db      this project's own SQLite database (+ -wal/-shm while open)
  assets/
    artwork/ icons/ backgrounds/ fonts/ sounds/ other/
  templates/            reserved for Phase 3
  effects/              custom effects bundled with this project (travel with it)
  scripts/              reserved for project-level Lua
  decks/                reserved for deck exports (decks themselves live in game.db)
  exports/              files the user exports (addons, published .cfgame files)
  publish.json          the last publish choices, version, package hash and file (see publishing.md); created when needed
  matches/table.json    the game table's match record (setup + commands), saved after every action so it can be resumed; created when needed
  matches/tests/        card tests (name, saved time, match record, expected result); created when needed
  matches/reports/      tester reports added from `.cfreport` files (note, tester, game version, match record, done or not); created when needed
  matches/puzzles.json  known solutions of the project's puzzles, by scenario id; created when needed
  matches/replays/      test bench replays saved with "Save replay" (name, saved time, match record); created when needed
  backups/              automatic, manual, pre-migration and pre-restore backups; trash/
  .cardforge/           lock file and temp files; safe to delete while the project is closed
```

Missing standard folders are recreated when a project is opened, and reported to the user.

## project.json

```json
{
  "formatVersion": 1,
  "id": "6f1c2b0e-8a43-4d4e-9f0a-2a7c51d3e9b1",
  "name": "Example Game",
  "description": "",
  "createdAt": "2026-12-06T06:30:00Z",
  "modifiedAt": "2026-12-06T06:30:00Z",
  "compatibility": {
    "createdWith": "0.1.0",
    "lastSavedWith": "0.1.0",
    "minAppVersion": "0.1.0",
    "databaseSchemaVersion": 1
  },
  "extensions": [],
  "settings": {}
}
```

| Field | Rules |
| --- | --- |
| `formatVersion` | Shape of this file. Must be 1 to 1 (current). Newer → the project opens read-only. |
| `id` | UUID v4, generated once. Duplicates and clashing imports get a new id. |
| `name` | 1 to 120 characters. |
| `createdAt`, `modifiedAt` | RFC 3339 UTC. |
| `compatibility.minAppVersion` | Semver. If newer than the running app, the project opens read-only. |
| `extensions` | `{ id, version, bundled }` per custom effect the project uses, kept up to date by Homebrew (see [extensions.md](extensions.md)). `bundled` is true when the effect lives in the project's own `effects` folder. |
| other fields | Preserved untouched on save, so a newer app's additions survive an older app. |

The `meta` table in `game.db` repeats the project id. Opening fails if the two disagree, which catches a database copied from another project.

## Opening a project

1. Read `project.json`. If it is damaged, fall back to `project.json.bak` and rewrite the main file.
2. Validate it. A newer format or `minAppVersion` opens the project read-only with the reason shown.
3. Take the lock: an OS file lock on `.cardforge/lock`. A second Homebrew window gets a clear "locked" error. The OS releases the lock if Homebrew crashes, so stale locks never block a project.
4. Recreate missing standard folders.
5. Open the database, back it up if a migration is needed, then migrate.
6. Run `PRAGMA quick_check` and compare the database's project id with the manifest.
7. If enabled in settings, write an automatic backup and prune old automatic backups.

## Saving

Database writes are durable per transaction. `project.json` is written by writing a temp file, syncing it, then renaming it over the original, so a crash never leaves a half-written manifest. The previous manifest is kept as `project.json.bak`.

## Duplicating

The copy gets a new folder and a new id, and records `duplicated_from` in its `meta` table. The database is copied with `VACUUM INTO`, which is consistent even while the source is open. `backups/`, `exports/` and `.cardforge/` are not copied.

## Backups

| Folder in `backups/` | Created when | Pruned? |
| --- | --- | --- |
| `auto-<stamp>-open/` | Project opened (if enabled) | Yes, oldest beyond the "keep" setting |
| `manual-<stamp>-manual/` | User clicks **Back up now** | Never |
| `pre-migration-v<N>-<stamp>-game.db` | Before a schema migration | Never |
| `pre-restore-<stamp>/` | Before restoring a backup | Never |
| `trash/` | Asset removed | Never |

Each backup folder holds `game.db` and `project.json`. Restoring requires confirmation and saves the current state as `pre-restore-…` first, so a restore can be undone.

## Export and import (`.cfproj`)

A `.cfproj` file is a zip of the project folder without `.cardforge/`, `backups/` and `exports/`. The database inside is a consistent `VACUUM INTO` copy. Import:

- extracts to a hidden staging folder and rejects any entry that would escape it (zip-slip);
- stops at 8 GB extracted size;
- validates the manifest and database;
- keeps the id unless a project with that id already exists locally, then assigns a new one;
- moves the staging folder into place under a unique folder name.
