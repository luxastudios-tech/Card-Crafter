-- Schema version 15: earlier states of a card.
--   * `card_history`: what a card was before each change, however it was
--     changed (the card editor, an import, a bulk edit, a template update).
--     The card itself holds its newest state. The creator only: card files,
--     addons and published games never read it.
-- Triggers keep it, so no way of changing a card can forget to. A
-- write that leaves `updated_at` as it is belongs to the save before it. The
-- newest 100 states of a card are kept, plus those with a note.

CREATE TABLE card_history (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    card_id          TEXT NOT NULL,
    note             TEXT NOT NULL DEFAULT '',
    saved_at         TEXT NOT NULL,
    card_type_id     TEXT NOT NULL,
    name             TEXT NOT NULL,
    data             TEXT NOT NULL,
    parked           TEXT NOT NULL,
    template_id      TEXT,
    template_version INTEGER,
    layout           TEXT NOT NULL
) STRICT;
CREATE INDEX card_history_card ON card_history(card_id, id);

CREATE TRIGGER card_history_changed
AFTER UPDATE OF card_type_id, name, data, parked, template_id, template_version, layout ON cards
WHEN old.updated_at IS NOT new.updated_at
     AND (old.card_type_id IS NOT new.card_type_id
      OR old.name IS NOT new.name
      OR old.data IS NOT new.data
      OR old.parked IS NOT new.parked
      OR old.template_id IS NOT new.template_id
      OR old.template_version IS NOT new.template_version
      OR old.layout IS NOT new.layout)
     AND NOT EXISTS (SELECT 1 FROM card_history WHERE card_id = old.id AND saved_at = old.updated_at)
BEGIN
    INSERT INTO card_history(card_id, saved_at, card_type_id, name, data, parked, template_id, template_version, layout)
    VALUES (old.id, old.updated_at, old.card_type_id, old.name, old.data, old.parked, old.template_id, old.template_version, old.layout);
    DELETE FROM card_history
    WHERE card_id = old.id AND note = '' AND id NOT IN
        (SELECT id FROM card_history WHERE card_id = old.id AND note = '' ORDER BY id DESC LIMIT 100);
END;

CREATE TRIGGER card_history_deleted AFTER DELETE ON cards BEGIN
    DELETE FROM card_history WHERE card_id = old.id;
END;
