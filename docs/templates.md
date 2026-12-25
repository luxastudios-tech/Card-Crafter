# Templates

A template is the visual layout of a card. It lives in **Templates** in the sidebar. The core code is in `crates/cardforge-core/src/setup/templates.rs`, the renderer in `ui/src/render/`, and the screens in `ui/src/routes/Templates.tsx`, `TemplateDesigner.tsx` and `ui/src/templates/`.

Templates are data like every other setup item: a template never contains game rules, and a project can have as many as it likes.

## Which template a card uses

- Each card type has a **default template** (Game setup, card type, "Default template").
- A new card uses its type's default. In the card editor the **Template** dropdown can switch a single card to any other template at any time; "Card type default" goes back to following the type.
- Changing a type's default moves every card that follows the default to the new template. Cards that picked a template of their own keep it.
- A card with no template (its type has no default and it picked none) shows a plain text preview.
- **Back sides** (see [cards.md](cards.md#back-sides-double-sided-cards)) pick their own template the same way: the card's own choice for the back, else the card type's **Default back template**, else the template a card of the back's type uses. A back side is pinned to its own version, counts as a use of its template, and appears as its own row, "Name (back)", in **Review update**; applying an update to it changes only the back's pin (stored in `$back.templateVersion`).

## The designer

- **Canvas** in the middle: click to select, drag to move, drag one of the eight handles to resize (Shift keeps the proportions on corners), Alt+click selects the layer underneath. Moves and resizes snap to a grid whose size is set by **Snap**. **Zoom** and **Outlines** are in the toolbar, and **Preview card** shows the layout filled in with any real card (or a built-in sample).
- **Add** (left): Card field, Picture box, Cost, Element icons, Keyword list, Stat badge, Text, Rectangle, Circle, Shape, Icon shape and Image.
- **Layers** (left): top of the list is drawn on top. Move up or down, hide, and select from here.
- **Properties** (right): everything about the selected layer, or about the template itself when nothing is selected (size, orientation, corner radius, background, name and description).
- **Selecting several layers:** Shift+click or Ctrl+click on the card or in the Layers list, or Ctrl+A for all. Dragging moves them together. The Properties panel then offers align (to the selection or to the card), space evenly across or down, same width or height, lock, hide and opacity for all of them.
- **Groups:** **Group** (Ctrl+G) ties layers together so one click on the card selects and moves the whole group; double-click picks a single layer inside it, and the Layers list always selects single layers. **Ungroup** (Ctrl+Shift+G) separates them.
- **Copy and paste:** Ctrl+C / Ctrl+V, or the Copy and Paste buttons above the canvas. Pasting works in any template, also in another project; layers get new keys, and images, icons or fonts that are not in the target project are removed (the designer says how many).
- **Keys:** Ctrl+S saves the draft, Ctrl+Z / Ctrl+Y undo and redo (100 steps), Ctrl+D duplicates, Delete removes, arrow keys nudge (Shift for 10 px), Esc deselects. Leaving with unsaved changes asks first.

### Components

| Component | What it shows |
| --- | --- |
| Card field | Any field of the card: name, type, element, keywords, description, attack, defense, and so on. Choose the field; the optional format wraps the value, e.g. `ATK {value}`. |
| Text | Fixed text, which may include placeholders. |
| Picture box | The card's artwork, from an image field. Fit is cover, contain or stretch, with crop zoom and focus. |
| Image | A fixed image from the asset library (frames, ornaments, logos). |
| Cost | A cost or element cost field, drawn with each element's (or resource's) icon. **Show amounts as**: Automatic (element costs repeat the icon up to 4 times, then icon plus number; resource costs show the number), Repeated icons (3 Fire is three Fire icons, for every cost, up to 10) or Number in the icon. "Any" amounts always come first as a number in a circle. |
| Element icons | The card's elements as icons, in the card's order. |
| Keyword list | The keywords of a keywords field, joined in one line. |
| Stat badge | A card number (attack, health, …) on a badge shape: starts as an element-colored shield with a gradient, white border, shadow and outlined number. |
| Repeating symbols | A number field as repeated symbols: four stars for Level 4 (kind `symbols`). The symbol is the component's own shape or uploaded icon with its fill and border. `symbols.max` (1 to 30, default 10) is the most drawn; a larger number, or X, shows one symbol and the number. `symbols.empty` also draws the ones not reached, in that color, and `symbols.gap` is the space between them. Symbols are as tall as the box and shrink to fit; a box taller than wide stacks them. |
| Rectangle, Circle, Shape | Shapes for boxes, bars, gems and badges: rectangle, ellipse, triangle, diamond, hexagon, octagon, star, shield, heart and banner. |
| Icon shape | An uploaded icon used as a shape (see below). |

Every component has position, size, rotation, opacity, a shape, a fill that can blend or split **up to 5 colors** (see Colors), a border (color and width), corner radius, padding, a **shadow or glow** (color, blur, offset and strength; offset 0 gives a glow), lock and hide. Any component can use any shape, so a card field can sit on a hexagon and a picture box can be cut to a shield or an icon. Text has font, size, weight, italic, uppercase, letter spacing, alignment (horizontal and vertical), line height, color, an **outline** around the letters, a **text shadow or glow**, and shrink-to-fit with a minimum size.

### Uploaded icons as shapes

Choose **Custom icon** as the shape (or add an **Icon shape**), then pick an image from the asset library or choose **Upload image…** at the top of the dropdown. Use a PNG with a transparent background, or an SVG. With a fill, the icon's silhouette is painted in that color, so element color, gradients and shadows work on it; with no fill, the icon is drawn with its own colors. Borders are not drawn around custom icons. An icon in use by a template cannot be removed from the project.

### Rarity icons

A shape can tick **Use the card's rarity icon**. When the card's rarity has an icon (set in Game Setup > Rarities), the shape draws that icon's silhouette instead, filled with the shape's fill in one solid color. Ticking it sets the fill to **Rarity color** if the shape had none, so a red rarity with a skull icon shows a solid red skull. Transparent parts of the image (eye sockets, for example) stay see-through. Rarities without an icon keep the shape, so it works as the fallback. Borders are not drawn around the icon. The rarity gems and marks in new starter and genre layouts have it ticked; existing templates need the box ticked once.

### Starting frames

**New template** with "A layout for <type>" offers eight frame styles, previewed with a sample card: **Classic**, **Ornate** (gradient frame, gold trim, banner name plate, shield and heart stat badges), **Full art** (artwork covers the card, text on a dark panel), **Minimal**, **Token** (for cards that effects create with "Create a token": a large art window, a silver TOKEN banner, the name and type line, short centered text, and silver stat badges; it leaves out cost and rarity because tokens are never paid for or opened from packs), and three styles laid out the way familiar card-game genres arrange a card:

- **Grimoire** (spell-book layout): element-colored frame on a black edge, cost at the end of the name bar, type line with the rarity gem, a tinted text box, and a power box such as `2 / 4` in the corner.
- **Duelist** (duel-monster layout): the whole card in the element colors, element emblems in the name box, a cost row with one symbol per point, square art in a dark bevel, and a tinted text box with the type line on top and the stats under a rule.
- **Wildlands** (creature layout): element-colored body inside a neutral border, a type tab, a big health number next to the element icons, a silver art window and info ribbon, and an ability line with the cost symbols, the keywords and the power number.

In these three, every part that such a card would color by its card color uses the card's **element colors** instead: frames and plates use All element colors (a two-element card splits side by side, a three-element card shows all three), and the pale name plates, type lines and text boxes are the same element colors under a semi-transparent light layer, grouped with it so they move together. A card with no element uses the fallback gray. The names, shapes and ornaments are Homebrew's own; no other game's logos, symbols or frame art are used. The code is in `ui/src/templates/genreFrames.ts`.

Each style places the type's fields for you (a style leaves out what the type does not have, such as stats on a spell); everything can be changed afterwards.

### My frames

**Save as frame** writes the layout to the creator's frame library: one `.cfframe` file (JSON) in `Documents\CardForge\Frames`, with the card fields it shows and the pictures and fonts it uses, so it works in any project and on another computer. **New template** lists them under **My frames**; using one imports its files into the project (files the project already has are reused) and matches its layers to the chosen card type's fields by key, then label, then kind. Layers with no match start hidden. A frame keeps its own card size. Removing a frame moves its file to `removed/` in the same folder. The code is `crates/cardforge-core/src/frames.rs`, `ui/src/templates/frames.ts` and `ui/src/templates/FrameLibrary.tsx`.

### The worst case

**Worst case** in the designer's preview list makes one card from the most demanding value of every field among the cards drawn with the template (every card of the type when none use it yet): the longest name and texts by width, the number with the most digits, the most elements, the longest choice, rarity and set name. A note names each shown text layer that does not fit at its smallest size. See `ui/src/templates/worstCase.ts`.

### Colors

Every color (backgrounds, fills, outlines, text) has a **source**:

- **Color**: a fixed color.
- **Element color**: the color of the card's **first** element. A multi-element card uses the first element in its list; the card editor marks it "first".
- **All element colors**: every element of the card in order, up to 5, so a Water and Earth card shows blue and green and a single-element card shows one plain color. It adjusts to each card automatically. Shadows use the first color.
- **Rarity color** and **Card type color**: the color set for the card's rarity or type.
- **Tag color**: the color of the card's first tag (in its tag fields, in order) that has a color under Game setup, Tags. Good for tokens: Treasure gold, Fish blue. Cards whose tags have no color use the fallback.
- **None** (where it makes sense).

Element, rarity, type and tag colors have a fallback color for cards that have no value.

**Several colors in one fill:** under **Colors**, **Add a color** turns the fill into a gradient, and more colors can be added up to 5 in all. With **All element colors**, the card's element colors come first and any added colors follow them (still 5 at most). **Direction** is top to bottom by default (or left to right, diagonal, or any angle), and **Split into bands** gives even, hard-edged stripes instead of a blend. Borders, text colors and the card background can use **All element colors** too.

The demo templates' outer frames use **All element colors**, so multi-element demo cards like Tide Warden show both colors. The Classic, Ornate and Full art frame styles do the same.

### Placeholders

Typing `{` in a Text or Card field format opens a list of what can go there: `{value}`, the placeholders, the card type's fields and the project's keywords. Keep typing to filter, use the arrow keys and Enter (or Tab, or a click) to insert, Escape to close. Card text fields in the card editor suggest keywords the same way.

In Text and Card field formats: `{value}` (the bound field), `{name}`, `{type}`, `{element}` (all elements, joined with " / "), or any field key such as `{attack}`. A card field whose value is empty and whose format is only decoration around `{value}` draws nothing. Put optional parts in square brackets: `[{supertype} ]{type}[ - {subtypes}]` shows "Legendary Spell - Spirit", or just "Spell" when the card has no supertype or subtypes. A bracketed part appears only when every placeholder inside it has a value.

A card with several tags (such as subtypes) shows them with the template's **Tag separator** between them, " * " unless changed: "Spell - Spirit * Storm". Set it in the Card panel (with no layer selected); quick picks offer `*`, `•`, `·`, `/` and `,`, or type your own (up to 12 characters, spaces count). Tags stay stored as separate values; the separator only changes how they are drawn.

### Keywords in text

Writing a keyword's name in braces in any text, like `{Ranged}`, marks it as that keyword. Matching ignores case. The renderer draws it in bold without the braces, the card editor lists the keywords it found under the field, and keyword filters in the card library find the card. Braces that match no keyword are left as typed.

Text components also draw formatting markup: `**bold**`, `*italic*`, `__underline__`, `~~strikethrough~~`, `[font=…]…[/font]` and `[color=#rrggbb]…[/color]`. Code: `ui/src/render/markup.ts`. Fonts named by asset id are registered on screen and embedded in exported images like template fonts. Keywords inside formatted text keep their style and are also bold. Text size is set by the text box; the markup does not change size.

Inline icons (`~file.png~`, `[icon=…]`) are laid out as words `1.16em` wide (a `1em` square plus a small gap each side) and drawn as `<image>` elements over the text, at the offsets the layout measured; text after an icon is placed with an explicit `x`, and a line that holds an icon is positioned from its left end. File names are looked up in `SetupSnapshot.icons` (assets of kind `icons`), then element and resource names. Exported images embed the icons a card's text uses.

### Fitting text

Text wraps to its box. When it does not fit and shrink-to-fit is on, it shrinks to the largest size that fits, down to the component's minimum size. Fields can also have a **maximum length** (typing stops there, and the core refuses longer values) and a **recommended length** (a soft hint in the editor). Both are set on the field in the card type.

### Show rules

A component can be shown only when conditions on the card's fields hold (all of them must hold): equals, contains, at least, at most, is empty, is not empty. Examples: show the "Legendary" banner only when rarity equals Legendary; hide the attack box when attack is empty.

### Sizes and fonts

Presets: standard (750 × 1050), tarot, mini, square and landscape, or any size from 100 to 4000. Switching orientation scales the existing layout. Fonts are the built-in families or any font uploaded to the asset library (TTF, OTF, WOFF, WOFF2).

## Versions and updates

- **Save draft** stores the working copy. Cards never see a draft.
- **Publish** saves a numbered version with an optional note. A new template is published as version 1 when it is created.
- Each card is **pinned** to the version it was made with. Publishing never changes existing cards on its own: the designer reports how many cards use an older version and offers **Review update**.
- The update preview shows each card before and after, and warns when a card has adjustments for layers that the new version removed. Update all, update selected cards, or not now. A single card can also be updated from the card editor ("Update to version N").
- **Versions** lists every version with its note and how many cards use it. Any version can be loaded back into the working copy ("Edit from this version") or applied to cards.

## Self-arranging layouts

A text or keyword component can have `grow`: `{ direction: "down" | "up", min, max, others: [{ id, how }] }`. When a card is drawn, its box takes the height of the card's text at its full size (between `min` and `max`; past `max` the text shrinks as usual), and each component in `others` makes room: `move` shifts it, `shrink` moves its near edge, `stretch` moves its far edge. Growing boxes above one another add up; of boxes side by side only the largest counts. A hidden or empty box takes `min`. This happens in one place, `selfArrange` in `ui/src/render/componentLayout.ts`, for every drawing of a card; only the designer's canvas shows the boxes as designed, unless **As on this card** is ticked. Ids that no longer exist are ignored.

## Curves, soft edges and blending

- `font.curve` (degrees, -180 to 180): the lines follow a circle whose ends sit at the box's sides, up or down in the middle. Drawn with SVG text paths; inline icons are left out.
- `softEdge` (pixels) on an image fades it out with a blurred mask of its shape, up to 40% of its shorter side.
- `blend` (a CSS blend mode) mixes the component with the ones below it.

All are missing from the file when not used.

## Following the game's style

A color may read `#rrggbb@id` to follow a color of the [game's style](game-setup.md#style), and `font.namedFont` a font. The color before the `@`, and the font's own `assetId` and `family`, are used where the style has no such entry, for example in another project. `applyStyle` in `ui/src/render/gameStyle.ts` fills them in before anything is drawn, so a change to the style shows at once on every template version.

## Template families

A variation is an ordinary template with a link to its base: the studio document `template_families` holds `{ variationId: { baseId, baseVersion } }` (code in `setup/families.rs`). `baseVersion` is the version of the base whose changes the variation has. Nothing in the template data names the base, so card files, rule sets, addons and published games are the same as before, and a template taken out of its project is one of its own. Links to templates that are gone are dropped.

Taking changes over is a three-way merge of the base at `baseVersion`, the base's latest version, and the variation:

- Settings are compared one by one, and inside `font` too; other settings (a gradient, the show rules) count as a whole. What only the base changed is taken. What both changed stays the variation's and is reported as a clash.
- Layers the base added come in at their place; layers it removed go, unless the variation had changed them. Layers the variation removed stay away.
- The layers' order is the base's, unless the variation changed the order itself.
- `description` is always the variation's.

The result is published as a new version with the note "From (base) version N". Unpublished changes get the same merge and stay unpublished. Cards are not touched; they follow through the usual update review.

Restoring an earlier version of a variation brings back that look; whatever then differs from the base counts as the variation's own.

## The design checker

`ui/src/templates/designCheck.ts` measures every drawn side (front, versions, back side) with the drawing's own layout code, and `designRun.ts` runs it over a project in small steps. For contrast it works out the color behind points of each line of text from the layers below: fills, gradients, opacity, simple shapes, turned layers, and small copies of the pictures. It says nothing where the color cannot be told: over blended layers, icon shapes and pictures it cannot read, and for curved text. Limits: contrast below 3 to 1 on at least 40% of the points, text closer than 2 mm to the edge, and text under a size the creator picks (4 points to begin with, at 300 pixels to the inch). What a creator calls fine is kept on the computer, not in the project.

## Adjusting a single card

In the card editor, **Adjust this card** changes the layout for that card only, without touching the template: hide a layer, change a text size, or move and zoom the picture crop. Adjustments are kept when the card moves to a newer version, as long as the layer still exists.

## Saving as an image

**Save as PNG** in the card editor renders the card at the template's full size with fonts and images embedded and writes it to the chosen file. Existing files are only overwritten after the save dialog's confirmation. The same renderer draws the library grid, the editor preview and the designer, so what you see is what is saved.

## Where the data is

`templates` holds the working copy (`data`), `template_versions` holds the published versions, and `cards.template_id`, `cards.template_version` and `cards.layout` hold each card's choice, pinned version and adjustments. Rule set files carry each template's latest published version. See [database.md](database.md).
