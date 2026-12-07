-- Schema version 5: saved decks.
--   * `decks`: one row per deck. `data` holds the card list
--     ({"cards": [{"cardId": ..., "count": n}]}). Cards are referenced by id;
--     a deck that names a card the project no longer has keeps the entry and
--     reports it when the deck is checked.

CREATE TABLE decks (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_demo     INTEGER NOT NULL DEFAULT 0 CHECK (is_demo IN (0,1)),
    data        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX decks_name ON decks(name COLLATE NOCASE);
