# Assets

Assets are ordinary files under `<project>/assets/<kind>/`, registered in the `assets` table. Everything else refers to an asset by its **id**, never by path. The stored path is relative to the project root with forward slashes, so moving or sharing the project keeps every reference valid.

## Kinds and accepted types

| Kind | Accepted |
| --- | --- |
| `artwork`, `icons`, `backgrounds` | PNG, JPEG, WebP, SVG |
| `fonts` | TTF, OTF, WOFF, WOFF2 |
| `sounds` | MP3, OGG, WAV, FLAC (see [sound.md](sound.md)) |
| `other` | any of the above |

The type is detected from the file's first bytes, not its extension. An `.exe` renamed to `.png` is rejected. The size limit is 50 MB per file.

## Import

1. Check size and detect the type.
2. Hash the file (SHA-256). If an identical file is already registered, the import returns **duplicate** and copies nothing, unless the user forces it.
3. Choose `assets/<kind>/<name>.<ext>`. If a different file with that name exists, the existing file is **never overwritten**: depending on the user's choice the new file gets a `-2`, `-3`, ... suffix, or the import is skipped.
4. Copy to a temp file inside `.cardforge/`, then rename into place.
5. Insert the row in a transaction. If that fails, the copied file is removed again so disk and database stay consistent.

The user's original file is never moved or changed.

### Uploading from an image dropdown

Every dropdown that picks an image (element and resource icons, card image fields, a template's fixed image, custom icon shapes) starts with **Upload image…**. It opens the file dialog, imports the chosen file through the same import as the **Assets** section of **Current project** (name clashes get a `-2` suffix; an identical file reuses the existing asset), selects it, and refreshes the asset lists on the page. Icons go into `icons`, card pictures and fixed images into `artwork`. The shared control is `ui/src/components/ImageSelect.tsx`. Sound pickers work the same way with **Upload sound…**, into `sounds` (`ui/src/components/SoundSelect.tsx`). In the asset list a sound has a ▶ button that plays it.

## Removal

Removal requires explicit confirmation. The file moves to `backups/trash/<stamp>-<name>` and the action is written to `audit_log`. If the database update fails, the file is moved back.

## Missing-file detection

**Check files** on the project screen compares the registry with the disk:

- **missing**: registered, but the file is gone;
- **changed**: size (or hash, in deep mode) differs from when it was imported;
- **untracked**: a file in `assets/` that is not registered. One click registers it in place.

## Credits

Each asset can carry a credit: artist, source and license (`assets.credit`, a JSON column that is `NULL` without one). **Artist credits** in the Assets panel sets it for one or many files. Credits travel with everything that carries the file: project export, addons and published games (`credits` in the setup file, by path) and saved frames. Installing or updating an addon fills in a missing credit and never replaces one. Artist names are also in the setup snapshot (`artists`, by asset id), so templates can print them with the **Artist of the picture** field or `{artist}`.

## Serving images to the UI

The Tauri shell registers a `cfasset` protocol (`cfasset://localhost/<id>` on Linux, `http://cfasset.localhost/<id>` on Windows). It only resolves ids registered in the open project, and only paths inside `assets/`. Responses carry `X-Content-Type-Options: nosniff` and a `script-src 'none'` policy. SVGs are displayed through `<img>`, where scripts never run. Sounds play through `<audio>`; the window's content security policy allows `media-src` from the same protocol.

Not in Phase 1: thumbnails cache, cropping, resizing, image editing.

## Touched-up pictures

The picture editor (`ui/src/components/ArtworkEditor.tsx`, pixel work in `ui/src/render/touchUp.ts`) never changes a file. `save_edited_asset` imports the result as a new asset of the same kind, copies the original's credit and stores `assets.edited`: `{ "from": "<asset id>", "edits": { turns, flip, straighten, crop, brightness, contrast, saturation, background } }`. Opening such a picture again loads `from` and applies `edits`; when the original is gone, the picture itself is the starting point. Pictures are worked on at up to 4096 pixels a side. A photo (JPEG, WebP) without see-through parts is saved as a JPEG, anything else as a PNG.

## Importing artwork for many cards

`find_artwork` lists the pictures in folders (4 levels deep, at most 5,000, links not followed), `preview_artwork` reads one, and the matching is done in the UI (`ui/src/cards/artMatch.ts`). `apply_artwork` imports the chosen files, reusing identical ones, and sets the image fields of all cards in one transaction; files that cannot be imported are listed and the rest go ahead. Its report holds the earlier pictures, which `set_card_images` can put back.
