-- Schema version 13: who made each asset, and where edited pictures come from.
--   * `assets.credit`: artist, source and license as JSON
--     (`assets::AssetCredit`). NULL when nothing is filled in.
--   * `assets.edited`: for a picture made with the artwork touch-up, the
--     asset it was made from and the edits, as JSON (`assets::AssetEdit`),
--     so it can be reopened and changed from the untouched original.

ALTER TABLE assets ADD COLUMN credit TEXT CHECK (credit IS NULL OR json_valid(credit));
ALTER TABLE assets ADD COLUMN edited TEXT CHECK (edited IS NULL OR json_valid(edited));
