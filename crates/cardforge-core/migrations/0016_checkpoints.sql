-- Schema version 16: named checkpoints.
--   * `checkpoints`: a moment the creator gave a name.
--   * `checkpoint_cards`: the cards of the library at that moment.
--   * `checkpoint_states`: what a card was, stored once however many
--     checkpoints hold it. `id` is the SHA-256 of `data`.
-- `card_id` is no foreign key: a card deleted since can be put back.
-- The creator only: card files, addons and published games never read these.

CREATE TABLE checkpoints (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL
) STRICT;

CREATE TABLE checkpoint_states (
    id   TEXT PRIMARY KEY NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE TABLE checkpoint_cards (
    checkpoint_id   INTEGER NOT NULL REFERENCES checkpoints(id) ON DELETE CASCADE,
    card_id         TEXT NOT NULL,
    state_id        TEXT NOT NULL REFERENCES checkpoint_states(id),
    card_created_at TEXT NOT NULL,
    PRIMARY KEY (checkpoint_id, card_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX checkpoint_cards_state ON checkpoint_cards(state_id);
