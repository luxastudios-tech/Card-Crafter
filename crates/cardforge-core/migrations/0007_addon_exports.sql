-- Addon exports (addons milestone 3): the addon this project is the source
-- of, and the item key given to each exported item, so every later export
-- keeps the same keys (renaming "Fire" to "Flame" updates the same item).

CREATE TABLE addon_exports (
    id             TEXT PRIMARY KEY NOT NULL,          -- addon id, fixed after the first export
    details        TEXT NOT NULL,                      -- name, author, description, license, tags, type
    last_version   TEXT NOT NULL,
    exported_at    TEXT NOT NULL
) STRICT;

-- kind is a setup kind (cardType, element, ...) or card. Rows stay when an
-- item leaves the export, so its key is never given to another item.
CREATE TABLE addon_export_keys (
    addon_id   TEXT NOT NULL REFERENCES addon_exports(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    item_id    TEXT NOT NULL,
    item_key   TEXT NOT NULL,
    exported   INTEGER NOT NULL DEFAULT 1,            -- 1 if the item was in the last export
    PRIMARY KEY (addon_id, kind, item_id),
    UNIQUE (addon_id, item_key)
) STRICT;
