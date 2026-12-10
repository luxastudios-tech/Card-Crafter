-- Schema version 8: visual effects (animations played on the game table),
-- the eighth setup kind, with the same shape as the other setup tables.
-- Card types name default visual effects in their data document; cards keep
-- their own choices in their values under the reserved key "$visuals".

CREATE TABLE visual_effects (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    is_demo     INTEGER NOT NULL DEFAULT 0 CHECK (is_demo IN (0,1)),
    data        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX visual_effects_name ON visual_effects(name COLLATE NOCASE);
