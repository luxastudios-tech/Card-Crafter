-- Schema version 10: card sets (groups of cards a creator releases together,
-- each with its own symbol and packs), the tenth setup kind, with the same
-- shape as the other setup tables. The document is `setup::model::CardSetData`.

CREATE TABLE card_sets (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    is_demo     INTEGER NOT NULL DEFAULT 0 CHECK (is_demo IN (0,1)),
    data        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX card_sets_name ON card_sets(name COLLATE NOCASE);
