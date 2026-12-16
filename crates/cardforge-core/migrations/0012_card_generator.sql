-- Schema version 12: the card generator.
--   * `cards.generated`: notes the card generator keeps on cards it made
--     (batch id, recipe name, seed, power points, whether the card was
--     tagged for a hand-made ability). NULL for every other card. It is not
--     a card field: templates, decks and the engine never read it.
--   * `generator_recipes`: saved generator recipes. They are creator tools,
--     so they stay in the project (and its backups) and are not part of
--     rule set files, addons or published games.

ALTER TABLE cards ADD COLUMN generated TEXT CHECK (generated IS NULL OR json_valid(generated));

CREATE TABLE generator_recipes (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    data        TEXT NOT NULL CHECK (json_valid(data)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;
