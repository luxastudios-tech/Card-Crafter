-- CardForge project database, schema version 1 (Phase 1 foundation).
-- Conventions for all future tables:
--   * TEXT UUID primary keys named `id`
--   * `created_at` / `updated_at` as RFC 3339 UTC text
--   * user-configurable fields in a validated JSON column next to indexed core columns

CREATE TABLE meta (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE assets (
    id                TEXT PRIMARY KEY NOT NULL,
    kind              TEXT NOT NULL CHECK (kind IN ('artwork','icons','backgrounds','fonts','other')),
    relative_path     TEXT NOT NULL UNIQUE,
    original_filename TEXT NOT NULL,
    sha256            TEXT NOT NULL,
    size_bytes        INTEGER NOT NULL CHECK (size_bytes >= 0),
    mime              TEXT NOT NULL,
    imported_at       TEXT NOT NULL,
    updated_at        TEXT NOT NULL
) STRICT;
CREATE INDEX assets_sha256 ON assets(sha256);
CREATE INDEX assets_kind ON assets(kind);

CREATE TABLE extension_refs (
    effect_id  TEXT PRIMARY KEY NOT NULL,
    version    TEXT NOT NULL,
    bundled    INTEGER NOT NULL DEFAULT 0 CHECK (bundled IN (0,1)),
    added_at   TEXT NOT NULL
) STRICT;

CREATE TABLE audit_log (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    at         TEXT NOT NULL,
    action     TEXT NOT NULL,
    subject    TEXT NOT NULL,
    details    TEXT NOT NULL DEFAULT '{}'
) STRICT;
