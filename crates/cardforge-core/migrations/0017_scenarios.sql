-- Schema version 17: scenarios, boards set up by hand to start matches from,
-- the eleventh setup kind, with the same shape as the other setup tables.
-- The document is `setup::scenario::ScenarioData`.

CREATE TABLE scenarios (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    is_demo     INTEGER NOT NULL DEFAULT 0 CHECK (is_demo IN (0,1)),
    data        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX scenarios_name ON scenarios(name COLLATE NOCASE);
