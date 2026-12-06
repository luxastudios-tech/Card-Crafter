-- Schema version 3: card management.
--   * `parked`: values kept aside when a card changes type (field key ->
--     { label, value, fromTypeId, fromTypeName, parkedAt }), so nothing is lost.
--   * `deleted_at`: cards in the trash (NULL = not deleted). Trashed cards can
--     be restored; "delete forever" removes the row and logs it.
--   * `cards_fts`: full-text index of card names and text values, kept in step
--     by triggers. It stores the card id itself (no rowid coupling), so VACUUM
--     and VACUUM INTO backups cannot desynchronise it.

ALTER TABLE cards ADD COLUMN parked TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(parked));
ALTER TABLE cards ADD COLUMN deleted_at TEXT;
CREATE INDEX cards_deleted ON cards(deleted_at);

CREATE VIRTUAL TABLE cards_fts USING fts5(
    card_id UNINDEXED,
    name,
    body,
    tokenize = 'unicode61 remove_diacritics 2'
);

INSERT INTO cards_fts(card_id, name, body)
SELECT id, name, coalesce((SELECT group_concat(value, ' ') FROM json_tree(cards.data) WHERE type = 'text'), '')
FROM cards;

CREATE TRIGGER cards_fts_insert AFTER INSERT ON cards BEGIN
    INSERT INTO cards_fts(card_id, name, body)
    VALUES (new.id, new.name, coalesce((SELECT group_concat(value, ' ') FROM json_tree(new.data) WHERE type = 'text'), ''));
END;

CREATE TRIGGER cards_fts_update AFTER UPDATE OF name, data ON cards BEGIN
    DELETE FROM cards_fts WHERE card_id = old.id;
    INSERT INTO cards_fts(card_id, name, body)
    VALUES (new.id, new.name, coalesce((SELECT group_concat(value, ' ') FROM json_tree(new.data) WHERE type = 'text'), ''));
END;

CREATE TRIGGER cards_fts_delete AFTER DELETE ON cards BEGIN
    DELETE FROM cards_fts WHERE card_id = old.id;
END;
