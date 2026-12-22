-- Schema version 13: things only the creator sees.
--   * `cards.studio`: the creator's private notes and to-dos on a card.
--     NULL for a card without any. Like `generated`, it is not a card field:
--     templates, decks, card files, addons, published games and the engine
--     never read it.
--   * `studio_documents`: small named JSON documents for the creator's own
--     tools (saved searches). They stay in the project and its backups.
--   * `deck_versions`: earlier states of a deck, kept when it is saved.
--     They go when their deck is deleted.

ALTER TABLE cards ADD COLUMN studio TEXT CHECK (studio IS NULL OR json_valid(studio));

CREATE TABLE studio_documents (
    key         TEXT PRIMARY KEY NOT NULL,
    data        TEXT NOT NULL CHECK (json_valid(data)),
    updated_at  TEXT NOT NULL
) STRICT;

CREATE TABLE deck_versions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    deck_id     TEXT NOT NULL,
    note        TEXT NOT NULL DEFAULT '',
    data        TEXT NOT NULL CHECK (json_valid(data)),
    created_at  TEXT NOT NULL
) STRICT;
CREATE INDEX deck_versions_deck ON deck_versions(deck_id, id);

CREATE TRIGGER deck_versions_deleted AFTER DELETE ON decks BEGIN
    DELETE FROM deck_versions WHERE deck_id = old.id;
END;
