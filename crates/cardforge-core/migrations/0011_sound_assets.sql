-- Schema version 11: a "sounds" asset kind for sound effects and music.
-- SQLite cannot change a CHECK constraint in place, so the assets table is
-- rebuilt with the same columns and rows. Nothing references it by foreign
-- key; other tables name assets by id in their JSON documents.

CREATE TABLE assets_new (
    id                TEXT PRIMARY KEY NOT NULL,
    kind              TEXT NOT NULL CHECK (kind IN ('artwork','icons','backgrounds','fonts','sounds','other')),
    relative_path     TEXT NOT NULL UNIQUE,
    original_filename TEXT NOT NULL,
    sha256            TEXT NOT NULL,
    size_bytes        INTEGER NOT NULL CHECK (size_bytes >= 0),
    mime              TEXT NOT NULL,
    imported_at       TEXT NOT NULL,
    updated_at        TEXT NOT NULL
) STRICT;
INSERT INTO assets_new (id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at)
    SELECT id, kind, relative_path, original_filename, sha256, size_bytes, mime, imported_at, updated_at FROM assets;
DROP TABLE assets;
ALTER TABLE assets_new RENAME TO assets;
CREATE INDEX assets_sha256 ON assets(sha256);
CREATE INDEX assets_kind ON assets(kind);
