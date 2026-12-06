-- Schema version 4: card templates.
--   * `templates`: same shape as the other setup tables. `data` holds the
--     working copy (draft) of the layout, edited in the Template Designer.
--   * `template_versions`: published, immutable snapshots of a template.
--     Cards are drawn with the version they are pinned to, so a template
--     change reaches existing cards only when the user applies it.
--   * cards.template_id: the card's chosen template (NULL = its card type's
--     default template); cards.template_version: the pinned version (NULL =
--     the latest); cards.layout: per-card adjustments keyed by component id
--     (hide, text size, image crop) that template updates never overwrite.

CREATE TABLE templates (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    is_demo     INTEGER NOT NULL DEFAULT 0 CHECK (is_demo IN (0,1)),
    data        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX templates_name ON templates(name COLLATE NOCASE);

CREATE TABLE template_versions (
    template_id TEXT NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
    version     INTEGER NOT NULL CHECK (version >= 1),
    data        TEXT NOT NULL CHECK (json_valid(data)),
    note        TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    PRIMARY KEY (template_id, version)
) STRICT;

ALTER TABLE cards ADD COLUMN template_id TEXT;
ALTER TABLE cards ADD COLUMN template_version INTEGER;
ALTER TABLE cards ADD COLUMN layout TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(layout));
CREATE INDEX cards_template ON cards(template_id);
