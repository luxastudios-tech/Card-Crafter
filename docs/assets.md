# Assets

Assets are ordinary files under `<project>/assets/<kind>/`, registered in the `assets` table. Everything else refers to an asset by its **id**, never by path. The stored path is relative to the project root with forward slashes, so moving or sharing the project keeps every reference valid.

## Kinds and accepted types

| Kind | Accepted |
| --- | --- |
| `artwork`, `icons`, `backgrounds` | PNG, JPEG, WebP, SVG |
| `fonts` | TTF, OTF, WOFF, WOFF2 |
| `other` | any of the above |

The type is detected from the file's first bytes, not its extension. An `.exe` renamed to `.png` is rejected. The size limit is 50 MB per file.

## Import

1. Check size and detect the type.
2. Hash the file (SHA-256). If an identical file is already registered, the import returns **duplicate** and copies nothing, unless the user forces it.
3. Choose `assets/<kind>/<name>.<ext>`. If a different file with that name exists, the existing file is **never overwritten**: depending on the user's choice the new file gets a `-2`, `-3`, ... suffix, or the import is skipped.
4. Copy to a temp file inside `.cardforge/`, then rename into place.
5. Insert the row in a transaction. If that fails, the copied file is removed again so disk and database stay consistent.

The user's original file is never moved or changed.

## Removal

Removal requires explicit confirmation. The file moves to `backups/trash/<stamp>-<name>` and the action is written to `audit_log`. If the database update fails, the file is moved back.

## Missing-file detection

**Check files** on the project screen compares the registry with the disk:

- **missing**: registered, but the file is gone;
- **changed**: size (or hash, in deep mode) differs from when it was imported;
- **untracked**: a file in `assets/` that is not registered. One click registers it in place.

## Serving images to the UI

The Tauri shell registers a `cfasset` protocol (`cfasset://localhost/<id>` on Linux, `http://cfasset.localhost/<id>` on Windows). It only resolves ids registered in the open project, and only paths inside `assets/`. Responses carry `X-Content-Type-Options: nosniff` and a `script-src 'none'` policy. SVGs are displayed through `<img>`, where scripts never run.

Not in Phase 1: thumbnails cache, cropping, resizing, image editing.
