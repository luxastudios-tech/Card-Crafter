# Database

Every project has its own SQLite database at `database/game.db`. There is no shared app database: settings live in `config.json`. SQLite is compiled into Homebrew (`rusqlite` with the `bundled` feature), so nothing needs to be installed.

## Connection

- One write connection per open project, behind a mutex (`Database` in `crates/cardforge-core/src/db/mod.rs`).
- Pragmas: `journal_mode=WAL`, `synchronous=NORMAL`, `foreign_keys=ON`, `busy_timeout=5000`.
- Read-only connections are used for validation, duplication and newer-than-app projects.

## Transactions

All writes go through `Database::with_transaction(|tx| ...)`. It commits when the closure returns `Ok` and rolls back on any error, including constraint violations. Tests cover a failure halfway through a multi-statement transaction.

## Undo

`db/undo.rs` keeps the undo list in temporary tables of the open connection, so nothing of it is in the project file and it ends with the connection. Temporary triggers note each changed row of the watched tables (`WATCHED`) as JSON, before and after. They are made from the tables' own columns, so a new column needs nothing; a new table that holds the creator's content is added to `WATCHED`.

- `Database::record(label, table, action)` groups all transactions of one action into a step. Commands use it through `AppState::change`. A step that changed nothing is not kept.
- Undo walks a step's rows backwards in one transaction. Each row must still be what the step left (its `updated_at` aside), or nothing changes and the step is dropped. The ordinary triggers run, so the search index and the card history follow.
- A change outside `record` drops the steps on the same rows, and those that mention something it deleted.

## Migrations

- Numbered SQL files in `crates/cardforge-core/migrations/`, embedded into the binary and listed in `MIGRATIONS`.
- The schema version is SQLite's `user_version` pragma.
- Each migration runs in its own transaction, together with the `user_version` update. A failing migration leaves the database exactly at the previous version.
- Before migrating a database that already has data, a consistent copy is written to `backups/pre-migration-v<N>-<stamp>-game.db`.
- A database with a newer `user_version` than the app knows is never modified: the project opens read-only.
- Released migrations are never edited. Changes go into a new file.

Our own small runner is used instead of `rusqlite_migration` (named in the architecture proposal) because it needs to take the pre-migration backup and report what ran. It is about 60 lines and fully tested.

## Schema version 1

```sql
meta(key TEXT PRIMARY KEY, value TEXT)                         -- project_id, created_with, duplicated_from, imported_from
assets(id, kind, relative_path UNIQUE, original_filename,
       sha256, size_bytes, mime, imported_at, updated_at)      -- see assets.md
extension_refs(effect_id PRIMARY KEY, version, bundled, added_at)  -- custom effects the project uses (Phase 5, milestone 3; see extensions.md)
audit_log(id, at, action, subject, details JSON)               -- destructive actions
```

All tables are `STRICT`. Full DDL: [`0001_init.sql`](../crates/cardforge-core/migrations/0001_init.sql).

## Schema version 2 (game setup)

```sql
card_types, elements, resources, keywords, requirements, rarities(
    id, name UNIQUE NOCASE, sort_order, is_demo, data JSON, created_at, updated_at)
game_rules(id = 1, is_demo, data JSON, updated_at)              -- one row
cards(id, card_type_id REFERENCES card_types ON DELETE RESTRICT,
      name, is_demo, data JSON, created_at, updated_at)        -- data: field key -> value
```

The six setup tables share one shape so the Rust code handles them generically; the structure of each `data` document is defined and validated in `src/setup/model.rs` and `src/setup/validate.rs`. See [game-setup.md](game-setup.md). Full DDL: [`0002_game_setup.sql`](../crates/cardforge-core/migrations/0002_game_setup.sql).

Projects created with Phase 1 are upgraded automatically when opened, after a pre-migration copy is saved in `backups/`.

## Schema version 3 (card management)

```sql
ALTER TABLE cards ADD COLUMN parked TEXT NOT NULL DEFAULT '{}'  -- values kept aside after a type change
ALTER TABLE cards ADD COLUMN deleted_at TEXT                    -- set while the card is in the trash
CREATE INDEX cards_deleted ON cards(deleted_at)
CREATE VIRTUAL TABLE cards_fts USING fts5(card_id UNINDEXED, name, body)
```

`cards_fts` holds each card's name and every text value in its `data` (found with `json_tree`). Three triggers keep it in sync on insert, update of `name`/`data`, and delete; existing cards are indexed by the migration. See [cards.md](cards.md). Full DDL: [`0003_card_management.sql`](../crates/cardforge-core/migrations/0003_card_management.sql).

## Schema version 4 (templates)

```sql
templates(id, name UNIQUE NOCASE, sort_order, is_demo, data JSON, created_at, updated_at)  -- data: working copy
template_versions(template_id REFERENCES templates ON DELETE CASCADE, version, data JSON, note, created_at,
                  PRIMARY KEY (template_id, version))                                      -- published, never edited
ALTER TABLE cards ADD COLUMN template_id TEXT        -- null: follow the card type's default template
ALTER TABLE cards ADD COLUMN template_version INTEGER -- the version the card is pinned to
ALTER TABLE cards ADD COLUMN layout TEXT NOT NULL DEFAULT '{}'  -- per-card adjustments by component id
CREATE INDEX cards_template ON cards(template_id)
```

A card type's default template is `templateId` in its `data`. See [templates.md](templates.md). Full DDL: [`0004_templates.sql`](../crates/cardforge-core/migrations/0004_templates.sql).

## Schema version 5 (decks)

```sql
decks(id, name UNIQUE NOCASE, description, is_demo, data JSON, created_at, updated_at)  -- data: {"cards":[{"cardId","count"}]}
```

A deck lists card ids with counts. Decks do not block deleting cards: a deck that names a card no longer in the project reports it as a problem when it is checked. See [decks.md](decks.md). Full DDL: [`0005_decks.sql`](../crates/cardforge-core/migrations/0005_decks.sql).

## Schema version 6 (addons)

```sql
addons(id PRIMARY KEY, version, name, type CHECK (type IN ('game','pack')), manifest JSON, package_hash,
       installed_at, updated_at)
addon_items(addon_id REFERENCES addons ON DELETE CASCADE, item_key, kind, item_id,
            base_version, base_hash, base_data JSON,       -- name and data as installed, and their SHA-256
            PRIMARY KEY (addon_id, item_key))
CREATE INDEX addon_items_item ON addon_items(kind, item_id)
```

Which addon an item came from, and what it looked like when installed. See [addons.md](addons.md). Full DDL: [`0006_addons.sql`](../crates/cardforge-core/migrations/0006_addons.sql).

## Schema version 7 (addon exports)

```sql
addon_exports(id PRIMARY KEY, details JSON, last_version, exported_at)   -- the addon this project exports
addon_export_keys(addon_id REFERENCES addon_exports ON DELETE CASCADE, kind, item_id, item_key,
                  exported,                                  -- 1 if in the last export
                  PRIMARY KEY (addon_id, kind, item_id), UNIQUE (addon_id, item_key))
```

The item keys an exported addon uses, kept so later exports reuse them. See [addons.md](addons.md#exporting). Full DDL: [`0007_addon_exports.sql`](../crates/cardforge-core/migrations/0007_addon_exports.sql).

## Schema version 8 (visual effects)

```sql
visual_effects(id, name UNIQUE NOCASE, sort_order, is_demo, data JSON, created_at, updated_at)
```

The same shape as the other setup tables. Card type defaults are `visuals` in the card type's `data`, and card settings are the `$visuals` key in the card's values. See [visual-effects.md](visual-effects.md). Full DDL: [`0008_visual_effects.sql`](../crates/cardforge-core/migrations/0008_visual_effects.sql).

## Schema version 9 (computer opponents)

```sql
ai_opponents(id, name UNIQUE NOCASE, sort_order, is_demo, data JSON, created_at, updated_at)
```

The same shape as the other setup tables; `data` is `setup::opponents::AiOpponentData`. See [ai-opponents.md](ai-opponents.md). Full DDL: [`0009_ai_opponents.sql`](../crates/cardforge-core/migrations/0009_ai_opponents.sql).

## Schema version 10 (card sets)

```
card_sets(id, name UNIQUE NOCASE, sort_order, is_demo, data JSON, created_at, updated_at)
```

The same shape as the other setup tables; `data` is `setup::model::CardSetData`. See [card-sets.md](card-sets.md). Full DDL: [`0010_card_sets.sql`](../crates/cardforge-core/migrations/0010_card_sets.sql).

## Schema version 11 (sound assets)

The `assets` table is rebuilt with `'sounds'` added to its `kind` CHECK (SQLite can't change a CHECK in place). Columns, rows and indexes are the same. See [sound.md](sound.md). Full DDL: [`0011_sound_assets.sql`](../crates/cardforge-core/migrations/0011_sound_assets.sql).

## Schema version 12 (card generator)

```
cards.generated TEXT NULL (JSON)
generator_recipes(id, name, data JSON, created_at, updated_at)
```

`cards.generated` holds the card generator's notes for cards it made (`setup::generator::GeneratedNotes`); it is `NULL` for every other card. `generator_recipes` holds saved recipes. See [card-generator.md](card-generator.md). Full DDL: [`0012_card_generator.sql`](../crates/cardforge-core/migrations/0012_card_generator.sql).

## Schema version 13 (asset credits)

`assets.credit` holds who made a file (`AssetCredit`: artist, source, license). `assets.edited` is reserved for the picture a touched-up copy was made from. Both are JSON or `NULL`. Playtest slips are remembered in `meta` under `print.slips` (card id to a fingerprint of the slip's text). Full DDL: [`0013_asset_credits.sql`](../crates/cardforge-core/migrations/0013_asset_credits.sql).

## Schema version 14 (studio notes)

```
cards.studio TEXT NULL (JSON)
studio_documents(key, data JSON, updated_at)
deck_versions(id, deck_id, note, data JSON, created_at)
```

Things only the creator sees. `cards.studio` holds the private notes, to-dos and board status of a card (`setup::studio::CardNotes`); `NULL` without any. `studio_documents` holds small named documents of the creator's tools (`saved_searches`, `card_board`, `set_plans`, `template_families`). `deck_versions` holds the states of a deck, one for each save that changed it; a trigger removes them with their deck. None of it is part of card files, rule sets, addons or published games. Full DDL: [`0014_studio_notes.sql`](../crates/cardforge-core/migrations/0014_studio_notes.sql).

## Schema version 15 (card history)

```
card_history(id, card_id, note, saved_at, card_type_id, name, data, parked,
             template_id, template_version, layout)
```

What a card was before each change, one row for each save that changed it; the card's own row holds its newest state. Triggers on `cards` write the rows, so every way of changing a card is covered without calling anything, and remove them when the card is deleted for good. The newest 100 of a card are kept, plus every one with a note. A write to a card that leaves `updated_at` as it is counts as part of the save before it, so code that changes a card on its own must set `updated_at`. Read and restored by `setup::history`; never part of card files, rule sets, addons or published games. Full DDL: [`0015_card_history.sql`](../crates/cardforge-core/migrations/0015_card_history.sql).

## Schema version 16 (checkpoints)

```
checkpoints(id, name, created_at)
checkpoint_cards(checkpoint_id, card_id, state_id, card_created_at)
checkpoint_states(id, data JSON)
```

A named moment of the card library. `checkpoint_states` stores what a card was once (its id is the SHA-256 of the data), so a second checkpoint only adds the cards that changed; states no checkpoint uses go away with the last one that did. `card_id` is not a foreign key, so a card deleted for good can still be put back. Written and compared by `setup::checkpoints`; never part of card files, rule sets, addons or published games. Full DDL: [`0016_checkpoints.sql`](../crates/cardforge-core/migrations/0016_checkpoints.sql).

## Schema version 17 (scenarios)

```
scenarios(id, name UNIQUE NOCASE, sort_order, is_demo, data JSON, created_at, updated_at)
```

The same shape as the other setup tables; `data` is `setup::scenario::ScenarioData`: the turn, each player's amounts and deck, and the placed cards. Full DDL: [`0017_scenarios.sql`](../crates/cardforge-core/migrations/0017_scenarios.sql).

## Conventions for later phases

Matches and other later features get their own migrations in the phase that needs them. Every table follows these rules:

- `id TEXT PRIMARY KEY` holding a UUID;
- `created_at` and `updated_at` as RFC 3339 UTC text;
- user-configurable fields in a validated JSON column next to indexed core columns, with SQLite generated columns for custom fields that need fast filtering.

## Integrity

`PRAGMA quick_check` runs on every open and in **Check** on the Projects screen. A failure stops the open and points the user to `backups/`.
