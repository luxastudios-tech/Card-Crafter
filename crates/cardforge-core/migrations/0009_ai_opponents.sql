-- Schema version 9: computer opponents designed by the game creator (the
-- AI Opponents section), the ninth setup kind, with the same shape as the
-- other setup tables. The document is `setup::opponents::AiOpponentData`.

CREATE TABLE ai_opponents (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    is_demo     INTEGER NOT NULL DEFAULT 0 CHECK (is_demo IN (0,1)),
    data        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX ai_opponents_name ON ai_opponents(name COLLATE NOCASE);
