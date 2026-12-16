# Cards

Cards live in **Cards** in the sidebar. The core code is in `crates/cardforge-core/src/setup/cards.rs` (editing, search, trash) and `crates/cardforge-core/src/setup/card_io.rs` (import and export). The screens are `ui/src/routes/Cards.tsx`, `CardEditor.tsx` and `CardTrash.tsx`.

## The card editor

The editor has four tabs (the `?tab=` part of the address opens one directly):

- **Overview** (the default) shows the name, type and the simple fields, plus a short summary: abilities, keywords, the type's innate keywords and whether this card has its own visual effects.
- **Card configuration** shows every field of the card's type, including abilities and summoning requirements, and any kept-aside values.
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

### Changing a card's type

Values are never lost when a card changes type:

- A value moves over when the new type has a field with the same key and a compatible kind.
- Any other value is **kept aside** ("parked") on the card, with its label, the type it came from and when. Empty values are not kept. The editor lists what will be kept aside before you save.
- Kept-aside values are shown under the form, each with **Put back into ...** (when the current type has a matching field) and **Discard**.
- Changing back to the old type does not restore parked values on its own; use **Put back** for each one.
- A card holds at most 200 parked values.
- The card's visual effect settings (Effects tab) always stay with the card.
- The card's leader stats (games whose leader rule lets leaders set player stats; see [decks.md](decks.md#leader-stats)) always stay with the card.

## The card library

- **List** and **grid** views; the choice is remembered. The grid shows each card drawn with its template.
- **Search** covers the name and every text value of the card (rules text, tags, choice values) using SQLite full-text search (FTS5) with prefix matching.
- **Filters:** card type, element, rarity, keyword, and one field filter with equals, contains, at least, at most, is empty or is not empty.
- **Sort** by name, type, created, updated, or any field. Cards missing the sort field always go last.
- Results come in pages of 100. A filtered, sorted query over 10,000 cards takes about 70 ms in a release build; a test fails if a debug build takes longer than 3 seconds.
- **Generated cards:** filter by generator batch, or tick **Needs ability** to see generated cards still waiting for a custom ability. **Generate cards…** opens the [card generator](card-generator.md).
- Tick cards to **duplicate**, **bulk edit**, **export** or **move to trash** them together.

### Bulk edit

Pick one field and an action: **set** a value, **clear** it, or for list fields (tags, elements, keywords) **add** or **remove** an entry. Each card is checked against its own type; cards whose type lacks the field, or where the new value would be invalid, are skipped and counted in the report. Nothing else on the card changes.

## Trash

- **Move to trash** hides a card from the library, search and usage counts. Trashed cards cannot be edited. Before cards go, CardForge lists the decks that hold them (with **Move to trash and remove from decks**, or keep the decks as they are) and anything else that names them, such as another card's ability that creates one as a token or a leader's starting cards (`cards::trash_impact`, `decks::remove_cards`).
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

Cards also carry `templateId` (null when following the type default) and `layout` (per-card adjustments). A template missing in the target project falls back to the type default with a warning. The `names` table lets another project match references by name when the ids differ (for example cards shared between two games built from the same rule set).

### CSV

Columns: `id`, `name`, `type`, then one column per field key. Element costs are written like `2 Fire; 1 Any`, and several elements are joined with `; ` in their order. References are written as names, lists are joined with `; `, costs are written like `2 Energy; 1 Health`, and the file starts with a UTF-8 byte order mark so Excel opens it correctly. Keywords with values are written like `Rally 2` (the values in the keyword's parameter order), and abilities as their JSON. On import, cells are read according to the field's kind; `id` may be empty.

### Importing

1. Choose a JSON or CSV file. CardForge first runs a **preview**: the whole import runs inside a database transaction that is then rolled back, so the report is exactly what a real import would do.
2. The report lists cards to add, replace and skip, and a problem for each row that cannot be imported (unknown type, unknown element, invalid value, and so on) with its row number.
3. Choose what to do with cards that already exist (same id): **skip**, **replace**, or **import as copies**. Replacing asks for confirmation.
4. **Import** adds the valid rows. A bad row never affects the others.

References are matched by id, then by name (case-insensitive) through the file's name table. Limits: 50 MB per file and 100,000 rows.

## Where the data is

`cards` table in the project database: `data` holds field values, `template_id`, `template_version` and `layout` hold the template choice, pinned version and adjustments, `parked` holds kept-aside values, and `deleted_at` marks trashed cards. A full-text table `cards_fts` is kept in sync by triggers. See [database.md](database.md).
