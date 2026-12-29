# Cards

Cards live in **Cards** in the sidebar. The core code is in `crates/cardforge-core/src/setup/cards.rs` (editing, search, trash) and `crates/cardforge-core/src/setup/card_io.rs` (import and export). The screens are `ui/src/routes/Cards.tsx`, `CardEditor.tsx` and `CardTrash.tsx`.

## The card editor

The editor has four tabs (the `?tab=` part of the address opens one directly):

- **Overview** (the default) shows the name, type and the simple fields, plus a short summary: abilities, keywords, the type's innate keywords and whether this card has its own visual effects.
- **Card configuration** shows every field of the card's type, including abilities and summoning requirements, any kept-aside values, and **Keep this card out of decks and the collection** for cards that only appear during a match.
- **Designer** shows the larger preview with the template picker, version updates, **Adjust this card** and **Save as PNG**.
- **Effects** picks the animations for this card: when it is played, when it is destroyed, per ability and per action (see [visual-effects.md](visual-effects.md)).

Save, Save and add another, and Duplicate stay at the side on every tab.

- **New card** asks for a card type. The form is built from that type's fields (see [game-setup.md](game-setup.md)); there is no fixed list of card properties.
- Each field kind has its own input: text, long text, number, yes/no, choice, tags, image (from the asset library), element, keywords (with a value input for keywords that take values, such as Rally 1), rarity, cost (one number per resource), element cost (one number per element plus "Any"), summoning requirements and abilities (the visual ability editor, see [mechanics.md](mechanics.md)).
- **Several elements:** an element field that allows several values shows the card's elements as chips in order. Use the arrows to reorder and **Add to ...** to add one. The first element is marked "first" because it decides the card's element color.
- **Keywords in text:** write a keyword in braces, like `{Ranged}`, in any text field. The editor lists the keywords it recognized under the field, the card counts as having them in keyword filters, and templates draw them in bold. Matching ignores case.
- **Formatting:** long text fields (such as rules text) have a **Formatting** toolbar above them, opened and closed with the caret beside its name. Select text and press **B**, **I**, **U** or **S**, pick a font, or pick a color and press **Color**. **Clear formatting** removes it from the selection, or from the whole text when nothing is selected. Ctrl+B, Ctrl+I and Ctrl+U work in the text box too. The toolbar writes markup into the text: `**bold**`, `*italic*`, `__underline__`, `~~strikethrough~~`, `[font=serif]…[/font]` (`sans`, `serif`, `mono`, or an imported font) and `[color=#c62828]…[/color]`. You can also type it by hand. A marker without a partner is shown as typed, and a backslash shows a marker character as itself (`\*`).
- **Icons in text:** import a picture as an **Icon** (Assets, or **Upload icon…** in the toolbar), then type its file name between tildes, `~coin.png~`, or pick it from the toolbar's **Icon** list. It is drawn inside the line as a square as tall as the text, so bigger text means a bigger icon, and it wraps like a word. `[icon=Fire]` draws an element's or resource's icon (a colored dot with its first letter if it has none), and `[icon=<asset id>]` works too. An icon name that matches nothing is shown as typed and listed under the text box. A backslash before the tilde (`\~`) keeps it as plain text.
- **Length hints:** a text field with a recommended or maximum length shows a character count; typing stops at the maximum.
- **Preview:** the right side shows the card drawn with its template, updated as you type. The **Template** dropdown picks the card's template ("Card type default" follows the type), **Update to version N** appears when the template has a newer version, **Adjust this card** hides layers, changes text sizes or moves the picture crop for this card only, and **Save as PNG** writes the card as an image. See [templates.md](templates.md).
- Problems are shown next to the field as you type (required, number limits, unknown choices). The core checks everything again on save, including references, so the UI cannot save an invalid card.
- **Save and add another** keeps the type and opens a fresh form.
- **Duplicate** makes a copy named "Name (copy)", then "(copy 2)" and so on.

### Back sides (double-sided cards)

Any card can have a **back side**: a second face with its own template and its own values. It is off by default; tick **This card has a back side** under the card preview to turn it on. A **Front | Back** switch then turns the preview over, and every preview control (template, version update, Adjust this card, Save as PNG) works on the side shown. The back is filled in under **Back side** in Card configuration:

- **The back side is**: **More information about this card** (default) or **Its other side**.
  - *More information* is for long rules text, leaders' rules and reference text. It uses the front's card type, empty fields show the front's value, and it never changes how the card plays. Abilities, summoning requirements and X are not offered on it.
  - *Its other side* is a card of its own that the card becomes when an effect flips it (see [mechanics.md](mechanics.md#flipping-double-sided-cards)): its own name, values, keywords and abilities, optionally its own **card type** (a Unit that flips into a Land). Picking it copies the front's values as a starting point. Its required fields are required. **Stays flipped when it moves to another zone** keeps it flipped when it changes zone.
- **Name on the back**: empty uses the front's name.
- **On small cards, show**: **The back side** (default) or **The game's card back until enlarged**: small cards whose back side faces up (a flipped card on the table) then draw the game-wide card back image, and pointing at the card shows both sides.
- **Template**: picked in the preview's Template dropdown while the Back side is shown. **Back default** is the card type's **Default back template** (Game setup), else the template a card of the back's type uses.

Unticking the box keeps the back's work (`enabled: false`), so ticking it again brings it back. The Overview tab names the back side, and the library grid marks two-sided cards with a **2 sides** badge that turns the tile over.

The game-wide **Card back** (Rules > Table) is a different thing: the image drawn for cards a player may not see.

### Changing a card's type

Values are never lost when a card changes type:

- A value moves over when the new type has a field with the same key and a compatible kind.
- Any other value is **kept aside** ("parked") on the card, with its label, the type it came from and when. Empty values are not kept. The editor lists what will be kept aside before you save.
- Kept-aside values are shown under the form, each with **Put back into ...** (when the current type has a matching field) and **Discard**.
- Changing back to the old type does not restore parked values on its own; use **Put back** for each one.
- A card holds at most 200 parked values.
- The card's visual effect settings (Effects tab) always stay with the card.
- The card's leader stats (games whose leader rule lets leaders set player stats; see [decks.md](decks.md#leader-stats)) always stay with the card.
- The back side always stays with the card. Values of a "more information" back for fields the new type does not have are dropped when the card is saved.

## The card library

- **List** and **grid** views; the choice is remembered. The grid shows each card drawn with its template.
- **Search** covers the name and every text value of the card (rules text, tags, choice values) using SQLite full-text search (FTS5) with prefix matching.
- **Filters:** card type, element, rarity, keyword, and one field filter with equals, contains, at least, at most, is empty or is not empty. The search, filters and sort are kept for each project (in the app's local storage) until **Clear filters** is pressed, so they are still there after leaving the tab or restarting.
- **Sort** by name, type, created, updated, or any field. Cards missing the sort field always go last.
- Results come in pages of 100. A filtered, sorted query over 10,000 cards takes about 70 ms in a release build; a test fails if a debug build takes longer than 3 seconds.
- **Generated cards:** filter by generator batch, or tick **Needs ability** to see generated cards still waiting for a custom ability. **Generate cards…** opens the [card generator](card-generator.md).
- Tick cards to **duplicate**, **bulk edit**, **export** or **move to trash** them together.

### Bulk edit

Pick one field and an action: **set** a value, **clear** it, or for list fields (tags, elements, keywords) **add** or **remove** an entry. Each card is checked against its own type; cards whose type lacks the field, or where the new value would be invalid, are skipped and counted in the report. Nothing else on the card changes.

### Find and replace

`setup::studio::find_replace` looks in card names and every text and long text field, on both sides of a card, ignoring the trash. The preview runs the same saves inside a savepoint and takes them back, so its list is exactly what will change. The changes ticked in the dialog are sent back as `{ cardId, place }`. A card the change would make invalid is left alone and reported.

### Notes, saved searches and where a card is used

- Private notes are in `cards.studio`, not in the card (`setup::studio::CardNotes`). Saving them does not touch `updated_at` or the demo mark, and a copied card starts without any.
- Saved searches are the project document `saved_searches` (`ui/src/studio/searches.ts`).
- `setup::studio::where_used` lists decks, packs (through their set too), cards, setup items and rules that hold or name a card.

## Trash

- **Move to trash** hides a card from the library, search and usage counts. Trashed cards cannot be edited. Before cards go, Homebrew lists the decks that hold them (with **Move to trash and remove from decks**, or keep the decks as they are) and anything else that names them, such as another card's ability that creates one as a token or a leader's starting cards (`cards::trash_impact`, `decks::remove_cards`).
- The **Trash** screen restores cards, deletes selected cards permanently, or empties the trash. Permanent deletion always asks first, only works on cards already in the trash, and is written to the project's audit log.
- A card in the trash still counts as using the setup items it names, so they cannot be deleted from under it; usage lists mark such cards "in trash".

## Import and export

### JSON (`cardforge.cards`)

```json
{
  "format": "cardforge.cards",
  "formatVersion": 1,
  "names": { "<any setup or asset id>": "Its name" },
  "cards": [
    { "id": "…", "cardTypeId": "…", "cardTypeName": "Unit", "name": "Ember Pup",
      "values": { "attack": 2, "element": "<element id>" }, "parked": {} }
  ]
}
```

Cards also carry `templateId` (null when following the type default) and `layout` (per-card adjustments). A back side travels in `values` under `$back`; its card type, template and values are matched by name like the front's, and anything the target project lacks is left out with a warning. A template missing in the target project falls back to the type default with a warning. The `names` table lets another project match references by name when the ids differ (for example cards shared between two games built from the same rule set).

### CSV

Columns: `id`, `name`, `type`, then one column per field key, plus `$visuals`, `$leader`, `$back`, `$versions` and `$living` (JSON) when a card has them, and `$keptOut` (`true` for a card kept out of decks and the collection). In `$versions`, templates, rarities and pictures are written by name. The `$back` column names the back's card type, template, elements, keywords and other setup items by name. Element costs are written like `2 Fire; 1 Any`, and several elements are joined with `; ` in their order. References are written as names, lists are joined with `; `, costs are written like `2 Energy; 1 Health`, and the file starts with a UTF-8 byte order mark so Excel opens it correctly. Keywords with values are written like `Rally 2` (the values in the keyword's parameter order), and abilities as their JSON. On import, cells are read according to the field's kind; `id` may be empty.

### Other spreadsheets

`setup::sheet` reads any workbook (`.xlsx`, with the `calamine` crate) or delimited text (comma, semicolon or tab; UTF-8, UTF-16 or Windows-1252). `read_sheet` returns the sheets, the headings (the first row with two filled cells, unless told) and sample rows; `import_sheet` takes a target per column (`name`, `type`, `id` or `field:<key>`) and uses the same cell reading and preview as CSV import. A row for a card that is in the project (by id, else by type and name) can be left alone, added again, or merged: only fields with a column change. When two cards share the name, or two rows name the same card, the row is reported instead of guessing. Sheets are read cell by cell with limits on rows, columns and unpacked size. A CSV whose first headings are `id,name,type` is Homebrew's own and skips the questions.

### Importing

1. Choose a JSON or CSV file. Homebrew first runs a **preview**: the whole import runs inside a database transaction that is then rolled back, so the report is exactly what a real import would do.
2. The report lists cards to add, replace and skip, and a problem for each row that cannot be imported (unknown type, unknown element, invalid value, and so on) with its row number.
3. Choose what to do with cards that already exist (same id): **skip**, **replace**, or **import as copies**. Replacing asks for confirmation.
4. **Import** adds the valid rows. A bad row never affects the others.

References are matched by id, then by name (case-insensitive) through the file's name table. Limits: 50 MB per file and 100,000 rows.

## Versions

Other looks of a card (a full art, a promo) are a list in `values` under `$versions`, at most 20 (code in `setup/versions.rs`):

```jsonc
"$versions": [{
  "id": "3f9a01bc",            // stays for good: decks and collections name it
  "name": "Full art",
  "templateId": "<id>", "templateVersion": 2,   // optional: its own template, pinned like the front's
  "layout": {},                 // optional: its own adjustments
  "values": { "art": "<asset id>", "text": "Seen at dawn." },   // image, text and rarity fields that differ
  "packChance": 5               // percent of the pulled copies of this card
}]
```

Only looks can differ. Values for other field kinds are dropped on save, and the engine, deck rules, filters and searches read the main card. A copy's look is its **print**, a short text: a foil kind id, `v:<version id>`, or `v:<version id>+<foil kind id>`; no print is a plain copy. A print the card or game no longer has is drawn plain. A version with its own template is listed on its own when a template is updated (`<card id>#v:<version id>`).

## Living artwork

Pictures in depth layers are kept in `values` under `$living`, by image field (code in `setup/living.rs`, drawing in `ui/src/render/living.ts`):

```jsonc
"$living": { "art": {
  "move": -30,                  // the field's own picture, the layer at the back: percent of the most it can move
  "layers": [{ "assetId": "<asset id>", "move": 40 }]   // up to 3 on top of it, from back to front
} }
```

`move` runs from -100 to 100; 100 is 6% of the picture box's shorter side, and below zero a layer goes against the pointer. A back side (`$back.values`) and a version (`values` of an entry in `$versions`) hold their own `$living` for their own pictures; layers never appear over a picture they were not made for. The engine never reads any of it. Every drawing of the card stacks the layers; they only move inside `LivingCard`, which screens put around an enlarged card (`<CardFace live>`).

## Where the data is

`cards` table in the project database: `data` holds field values (and the reserved keys `$visuals`, `$leader` and `$back`, the back side: `mode`, `cardTypeId`, `name`, `templateId`, `templateVersion`, `layout`, `values`, `smallView`, `staysFlipped`, `enabled`; code in `setup/back.rs`), `template_id`, `template_version` and `layout` hold the template choice, pinned version and adjustments, `parked` holds kept-aside values, and `deleted_at` marks trashed cards. A full-text table `cards_fts` is kept in sync by triggers. See [database.md](database.md).

## The table view

`setup::grid` turns the cards of one type into rows of text and saves changed cells. It writes and reads cells with the same code as CSV export and spreadsheet import (`csv_value`, `read_cell`), so a cell means the same in the table, in a file and on the clipboard. A change carries what the cell said when it was typed; if the card says something else by now, that cell is refused instead of written over, while changes to other fields of the same card go together. Checking runs the real save in a transaction and takes it back. Each card saves on its own savepoint: one bad card never holds up the rest.

## Card gallery

**Export… → save a card gallery** (`ui/src/gallery/`) writes `<title> gallery/index.html` and one JPEG per card side into a folder that does not exist yet. The page holds its styles, script and card list itself, loads nothing from the internet (a content security policy forbids it) and only ever inserts card text as text. Card values can be left out.
