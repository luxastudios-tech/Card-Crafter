-- Addons (addons milestone 2): which addons a project installed, and which
-- project items came from each, so updates and removal can tell untouched
-- addon items from the user's own edits.

CREATE TABLE addons (
    id            TEXT PRIMARY KEY NOT NULL,           -- addon id, e.g. pixxel.five-realms
    version       TEXT NOT NULL,
    name          TEXT NOT NULL,
    type          TEXT NOT NULL CHECK (type IN ('game','pack')),
    manifest      TEXT NOT NULL,                       -- addon.json as installed
    package_hash  TEXT NOT NULL,                       -- sha256 of addon.json, identifies the exact package
    installed_at  TEXT NOT NULL,
    updated_at    TEXT NOT NULL
) STRICT;

-- One row per project item an addon installed. kind is a setup kind
-- (cardType, element, ...), or card, asset, effect or rules.
-- base_data is the item exactly as installed: comparing it with the item now
-- shows whether the user edited it, and it is the base of a three-way update.
CREATE TABLE addon_items (
    addon_id      TEXT NOT NULL REFERENCES addons(id) ON DELETE CASCADE,
    item_key      TEXT NOT NULL,
    kind          TEXT NOT NULL,
    item_id       TEXT NOT NULL,
    base_version  TEXT NOT NULL,
    base_hash     TEXT NOT NULL,
    base_data     TEXT NOT NULL,
    PRIMARY KEY (addon_id, item_key)
) STRICT;
CREATE INDEX addon_items_item ON addon_items(kind, item_id);
