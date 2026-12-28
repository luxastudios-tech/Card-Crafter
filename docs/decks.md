# Decks

Each project keeps its own decks in its database (`decks` table, schema version 5; see [database.md](database.md)). The core code is in [`crates/cardforge-core/src/decks/mod.rs`](../crates/cardforge-core/src/decks/mod.rs).

## A deck

A deck has an id (UUID), a unique name (ignoring case, 1 to 60 characters), a description and a list of entries, each a card id and a count. Repeated entries for the same card are merged and zero counts dropped when a deck is saved. Limits: 500 different cards, 99 copies of one card, 1,000 decks per project.

Decks can be created, renamed, duplicated ("Name (copy)", "Name (copy 2)", ...) and deleted. Deleting needs confirmation and writes the deck to the audit log.

`formatId` is the format of the game the deck is built for (`GameRules.formats`, see [engine.md](engine.md#formats)); none is the main one. Duplicating, renaming, restoring a version and the paired secondary deck keep it.

A deck may be saved while it breaks the game's rules, so unfinished decks can be kept. Checking reports the problems.

## Checking a deck

`decks::check` compares a deck with the game's deck rules (Rules > Deck building) and returns a report: whether the deck is valid, its size, the elements it uses, a count for every custom rule, and a list of problems. Each problem has a kind, a message and the cards involved.

| Kind | Problem |
| --- | --- |
| `missingCard` | The deck names a card that was deleted or is in the trash |
| `tooFew` / `tooMany` | Fewer cards than the minimum, or more than the maximum |
| `copies` | Too many copies of one card. The limit is set by a keyword of the card with **Copies in a deck** (see below), else the card type's "copies per deck", else the lowest limit of the card's rarities, else the game's "copies of a card" |
| `element` | A card has an element that is not in the allowed list (an empty list allows every element) |
| `elementCount` | The deck mixes more elements than "most elements in one deck" |
| `rule` | A custom rule's count is below its minimum or above its maximum, or the deck holds a card that is kept out of decks (its type's `restrictions.keptOut` or the card's own `$keptOut` is on) |
| `leader` | The game has a leader rule and the deck has no leader, its leader was deleted, or its leader may not lead |
| `leaderElement` | A card does not match the leader's elements (with "match the leader's elements" on) |
| `section` | With a secondary deck rule: a card type that may not be in a secondary deck, or one that may only be there found in a primary deck |
| `locked` | Games with card packs (Homebrew Player): a card the player has not unlocked, or more copies than they own |
| `format` | The deck is built for a format the game no longer has (it is then checked by the main rules) |
| `pool` | Sealed and draft: a card the player did not open or pick, or more copies than they have (see [limited.md](limited.md)) |

### Custom rules

**Keywords that change the copy limit.** A keyword can set **Copies in a deck** (`deckCopies` on the keyword): any number (up to the 99 any deck can hold), a set number, or the number the card gives as one of the keyword's values. For example a keyword "Swarm" with a number value "Copies" (default 20) and "Copies in a deck: as many times as the card's value says" lets `{Swarm 20}` written on a Rat put 20 Rats in a deck, whatever the game's limit. The keyword counts in a keywords field, written in the card's text, or as an innate keyword of its card type, and it replaces every other copy limit for that card; with several such keywords the most generous wins.

A custom rule has a name, a filter and a minimum, a maximum or both. The filter picks cards by one of: card type, element, keyword (set on the card or written in its text), rarity, or tag (in a Tags field, ignoring case). For example "Spells: card type Spell, at most 3", or "Champions: tag Champion, at least 1". Copies count: two copies of a Spell count as 2.

Game rules that name an element, card type, keyword or rarity in deck rules block deleting that item, like other references.

## Leader rule

A game can turn on a leader rule (Rules > Deck building > Leader), like a commander in other games. Each deck then names one card as its leader, kept apart from the deck's cards (`leaderId` on the deck). The creator sets:

| Setting | What it does |
| --- | --- |
| Name for the leader | What the game calls it ("Leader", "Commander", "Hero"…). Problems, the Deck Builder and the table use this name. |
| Which cards can lead | Tags it must have (all of them), card types (any of them) and rarities (any of them). Nothing set: any card. Tags come from tag fields, or from the words of a one-line text field, so a Supertype of "Legendary" counts as the tag Legendary. |
| Starts the match in | A zone (for example a "Command zone" with the Other role, or the play area). Default: the hand. The leader is never shuffled into the deck. |
| Can be played from there | The leader can be played from its starting zone as if from the hand, while it is there. |
| Never leaves that zone | The leader stays in its starting zone for the whole match: effects, state checks and plays can't move it (the log says "X never leaves the Leader zone."), and it can't be played. Developer moves on the test bench still can. Needs a starting zone other than the hand, and can't be on with "can be played from there". Its triggered abilities about other cards work there when they name the zone in **Works while this card is in** (see [mechanics.md](mechanics.md#where-abilities-work)). |
| Counts toward the deck size | Off by default (a 60-card deck plus its leader). The leader always counts as one copy of its card for copy limits, elements and custom rules. |
| Every card must match the leader's elements (a double-sided leader has the elements of both sides: a Water leader whose back is Fire is Water/Fire) | Each element of a card must be one of the leader's elements, or always allowed. A card's elements are its element fields plus the elements named in its element cost ("any" does not count). Cards with no element are always allowed. |
| Only check cards that have an elemental cost | For games where the element cost is what matters: cards whose element cost names no element are allowed whatever their element fields say. |
| Elements always allowed | Exceptions: these elements may be in any deck, whatever the leader is. |
| Leaders can set player stats | Off by default. When on, each card can turn on its own leader stats in the card editor (see below). When off, the card editor hides the section and matches and deck checks ignore any saved stats. |

### Leader stats

For games where the leader decides how a player plays (a wizard that sets your health, your mana and your starting spells). Turned on per game by "Leaders can set player stats", then per card with "This card has its own stats as a …" in Card configuration. Cards that leave it off play with the game's normal numbers, so some leaders can change stats and others not. Every number is optional; a blank uses the game's rules.

| Setting | Effect |
| --- | --- |
| Resources: starts with, gain each turn, maximum | Replace the resource's starting value, per-turn generation and maximum for this player only. The maximum holds for the whole match (effects cannot raise the resource above it). |
| Starting hand | Replaces the rules' starting hand for this player (mulligans and the later-player bonus still apply). |
| Cards drawn each turn | Replaces the rules' draws per turn (automatic draw, and the limit for manual draw). |
| Starting cards | Copies of cards shuffled into the player's deck when the match begins. They are extra: not part of the saved deck, and not counted for its size or limits. A card that is gone from the project is skipped. |
| Proficiencies and deficiencies | Counted deck rules (like the game's custom rules) checked only for decks this card leads, such as "at most 0 Water cards". The Deck Builder lists them with the game's rules. |
| Deck size | Fewest and most cards for decks this card leads, in place of the game's. |
| Secondary deck (games with a second deck) | Fewest and most cards, the card types allowed in it (in place of the rule's list; "only there" then uses this list too) and extra counted rules, for secondary decks built for this card. |

Leader stats are stored on the card in the reserved value key `$leader` (like `$visuals`), so they travel with the card through duplication, type changes, card import and export (CSV names resources and filter items by name), rule sets, addons and publishing. Stats naming a resource or element the project does not have are refused when saving and left out (with a warning) when importing. The match log says what each leader set ("Player 1's Wizard sets: Health 30; starting hand 6"). The stats apply for the whole match, wherever the leader card goes.

Cheaper or pricier cards under a leader are made with an ongoing ability on the leader card (for example "Change a cost" on the player's Fire cards) that works in the leader's starting zone.

The check report has a `leader` part with the leader's elements and the elements cards may use, which the Deck Builder shows. Rules that name a card type, rarity, element or zone in the leader rule block deleting it.

## Primary and secondary decks

A game can let each player bring a second deck with its own rules (Rules > Deck building > Second deck), like an extra deck of special cards that sits beside the main deck. Every saved deck is then tagged as one or the other (`kind` on the deck: `primary`, the default, or `secondary`), and the Deck Builder has a **Deck kind** picker. The creator sets:

| Setting | Effect |
| --- | --- |
| Name for the main deck / the second deck | What the game calls them ("Primary" and "Secondary" by default; "Main deck" and "Extra deck", for example). The Deck Builder, the deck pickers and problems use these names. |
| Starts the match in | A zone of the player's own that is not the deck, the hand or a play zone (for example an "Extra" zone with the Other role, seen only by its owner). |
| Shuffle it at the start | Off: the cards start in the order they are listed. |
| Every player must bring one | On: a match does not start until each player has picked one. Off: "None" is allowed. |
| Cards can be played straight from it | On: its cards can be played as from the hand, paying their costs. Off: only effects take them out (for example "Play a card" with a filter on that zone, or a summon that uses materials). |
| Cards go back to it instead of the discard pile | On: a card from the second deck that would go to its owner's discard zone goes back to the second deck's zone instead, on the bottom or shuffled in (**They go back**). Only cards that started in the second deck do this, and only on the way to a discard zone. |
| Fewest and most cards, copies of a card | The secondary deck's own size and copy limits (copies left empty: the game's usual limits). |
| Card types allowed in it | Only these card types may be in a secondary deck; "those card types can only go in it" also keeps them out of primary decks. |
| Deck rules for it | Counted rules (like the custom rules) checked only for secondary decks. The game's custom rules and leader rule apply to primary decks only; element limits and rarity copy limits apply to both. |

### Deck rules with several kinds of cards

Every counted deck rule (the game's custom rules, the second deck's rules and a leader's own rules) counts one kind of card: a card type, element, keyword, rarity or tag. **+ Or another kind of card** adds more kinds (`orFilters`, up to 10 in all), and a card then counts when it matches any of them. **Every card must be one of these** (`everyCard`) turns the rule into "only these cards": every card in the deck must match one of its kinds, the minimum and maximum are not needed, and a deck that breaks it names the cards that don't fit. For example a leader whose spell book may only hold Alteration cards, Prankster cards or Raccoons:

```json
{"name": "Tim's spells", "filter": {"elementId": "<Alteration>"}, "orFilters": [{"keywordId": "<Prankster>"}, {"tag": "Raccoon"}], "everyCard": true}
```

### Building a main deck and its secondary deck together

A main deck can be paired with a secondary deck (`secondaryId` on the main deck), so the two are built side by side. In the Deck Builder, a main deck shows a section named after the second deck (for example **Spell book**) with **Paired Spell book**: None, a new one, or an existing secondary deck. While one is paired, every card in the collection has a second button (**+ Spell book**) that adds it there, the section lists its cards with − and +, and it is checked live as a secondary deck built for the main deck's leader. **Save deck** saves both in one step (`decks::save_pair`, command `save_deck_pair`); the secondary deck is always saved as built for the main deck's leader.

- Picking a paired main deck on the Test bench or the Play screen also picks its secondary deck (which can still be changed).
- Duplicating a paired main deck copies its secondary deck too, so the copies can change without touching the originals. Renaming keeps the pair.
- Deleting the secondary deck leaves its main deck unpaired.
- Published games keep the pairing (`secondary` on a deck in `decks.json`, naming the other deck's id). Wherever a main deck is played, its secondary deck comes along: campaign battles, runs, tournaments, the opponents' own decks and online matches. A secondary deck that nobody ticked for publishing is sent along with its main deck. It is listed where a main deck shown to the player uses it, and bought together with it.
- In Homebrew Player, players build their own secondary deck in the same section (`Library::save_deck_pair`). A game that needs a second deck starts a new deck with an empty one.
- The Realms front end builds such decks in its own builder: first the leader (only cards the leader rule allows), then the main deck, then the second deck, each named as the game names it. Changing a deck there: − and + on each line, the card enlarged under the pointer, cards that break a rule marked, only cards that fit the leader offered (where cards must match its elements; a button shows the rest), and a leader picked again before saving gets back the second deck it had. Its deck list shows main decks only, with their second deck in the panel, and deleting a deck takes its second deck along unless another deck uses it. Games with several formats still build on the full Decks screen.
- **Another leader**: where leaders can set deck rules (`leaderStats`), picking another leader for a main deck keeps its cards and empties the paired secondary deck, which was built for the old leader. Nothing is saved until **Save deck**. A secondary deck that another main deck also uses is left alone, and a new one takes its place. In games whose leaders don't set deck rules, nothing is emptied.
- Deck files (`.cfdeck`) don't carry the pairing: each deck travels on its own.

`decks::check_kind` checks a deck as its kind. A secondary deck can name the leader it is built for (optional, picked with ★ like a leader): that card's leader stats can then set the secondary deck's size, card types and rules. It never starts the match; the deck pickers refuse a secondary deck built for another leader than the player's main deck. The Test bench and the Play screen show a second picker for each player under the primary deck, and start the match with `secondary` in the match setup (card ids per player); those cards start in the rule's zone after the primary decks are shuffled, so matches without secondary decks replay exactly as before. Deck files, published games and Homebrew Player keep a deck's kind.

## Demo decks

Adding the demo content adds the ten demo decks (one per element, an artifact deck and two commander decks, all of 75 cards, 30 of them lands), with their leaders, as saved decks flagged as demo. Cards are found by their demo id, or else by name (for a game installed from an addon). Entries for demo cards the project no longer has are left out. Editing a demo deck makes it the user's own. Removing the demo content removes the demo decks that are still flagged as demo.

## Deck files

A deck exports to a JSON file (`.cfdeck`):

```json
{
  "format": "cardforge-deck",
  "formatVersion": 1,
  "exportedWith": "Homebrew 0.1.0",
  "game": { "id": "demo.five-realms", "name": "Five Realms" },
  "project": { "id": "6c1f…", "name": "Five Realms" },
  "name": "Fire demo deck",
  "description": "...",
  "cards": [{ "cardId": "cf0de007-...", "key": "ember-scout", "name": "Ember Scout", "count": 3, "prints": { "v:3f9a01bc": 1 } }],
  "leader": { "cardId": "cf0de007-...", "key": "pyros-the-undying-flame", "name": "Pyros, the Undying Flame", "count": 1 }
}
```

`game` names the published game the deck was made for, and each card then carries its `key` in that game (the stable key the publisher's Homebrew recorded, which survives updates). A project that was never published has no `game` and no keys. `project` names the Homebrew project the deck came from; files from the Player have none. `prints` says how many of the copies are which foil or version ([cards.md](cards.md#versions)). `game`, `project`, `key`, `prints` and `leader` are optional, so older files still import.

Importing creates a new deck. Each entry, and the leader, is matched to a card:

1. by id (the same project, or the same installed copy of a game),
2. by key, when the file names a game this project published (or has installed as an addon), or the game open in the Player,
3. by name, ignoring case. Cards in the trash are ignored.

`playFormat` (`id` and `name`) is the format the deck is built for; left out for the main one. Importing looks for the format's id, then its name; when the game has neither, the deck goes to the main format.

So a deck moves both ways between a project and its published game in Homebrew Player, whatever the ids. The result lists entries matched by name, entries with no matching card (left out), and `otherSource`, the name of the game or project the file was made for when it is not this one. A taken deck name gets "(copy)". Files over 2 MB, of another format, or from a newer format version are refused.

In Homebrew Player, any deck (premade or the player's own) can be exported, and a file can be imported as one of the player's own decks in games that allow building decks.

## Print sheets

**Print sheets** (Deck Builder, and a deck in the Player) saves every card of the deck at its real size on printer pages, as PNG files in a folder: `<deck> - sheet 1 of 9.png`, … Existing files are never replaced.

- Templates are designed at 300 dpi (a 2.5 × 3.5 in card is 750 × 1050 pixels), so each card is drawn at its template's own pixel size, and the PNG records 300 dpi. Printed at actual size (100%, not "fit to page") the cards come out at their real size.
- Paper: US Letter or A4 (Letter is the default in the US, Canada, Mexico and a few other countries). The page turns sideways when that needs fewer pages, for example for landscape cards.
- A gap between cards, 2 mm by default (0 to 20 mm), for cutting them apart. A 4 mm border around the page is left clear for the printer. Nine standard cards fit on a Letter or A4 page.
- The leader comes first, then every copy of every card in deck order. Cards that are gone, have no template or are larger than the page are left out and listed.
- The sheets are drawn by the same renderer as the editor and the table (`ui/src/render/printSheet.ts`); the core writes the files (`images::write_png_at` with a dpi, which sets the PNG's `pHYs` chunk).

## Deck tools

- **Versions** (`decks::versions`): every save that changes a deck's name, description, cards or leader adds a version, and a deck saved for the first time since versions exist keeps its earlier state too. The newest 100 without a note are kept, and all with one. Putting one back is an ordinary save: the deck keeps its name and its paired deck.
- **Sample hands** (`ui/src/decks/sampleHand.ts`): uses the starting hand, mulligan, draw and opening deal rules, and the leader's own numbers in games with leader stats. The odds are exact (at least one of N copies among the cards seen) and leave out mulligans and cards that draw more.
- **Deck as text** (`ui/src/decks/deckText.ts`): reads `3 Name`, `3x Name`, `Name x3` and `Name`, skips headings and comments, and takes `Leader: Name` (or the game's own word). A card's full name wins over a count in it.
- **Deck picture** (`ui/src/decks/deckPicture.ts`): drawn on a canvas with the shared card renderer.

### Finish my deck

`decks::finish` adds one copy at a time. Each card gets a score from the deck rules with an unmet minimum, how far its card type and cost are from the wanted share, the balance of the deck's elements, its worth to the computer player and the copies already there; the best one is added if `check_kind` finds no new problem with it, else it is closed for good (more cards never lift such a problem). The wanted shares are the average of the game's other valid decks of the same format and kind, or of the cards themselves without any. Equal scores go by name, so the answer is always the same. In the Player, cards beyond what the player owns are not suggested.

### Low-ink playtest slips

In the studio, **Print as: Low-ink playtest slips** prints plain black text at the card's size (name, type, every filled-in field and the rules text; what the abilities do when nothing is written), for this deck or for every card once. Each slip has a fingerprint of its text; after printing, the fingerprints are kept in the project (`print.slips` in the `meta` table), so cards are marked **NEW** or **CHANGED** and can be printed alone next time. Changing artwork or a template does not change a slip. Both faces of a double-sided card are on one slip. See `ui/src/render/slips.ts`.

## Tabletop Simulator

**Tabletop Simulator** (Deck Builder) writes a deck as that program's custom deck: JPEG sheets of card faces at most 4096 pixels a side, up to 10 × 7 places with the last one kept for the hidden card, a back, and a saved object (`<deck>.json`) that holds every copy with its name and rules text. Cards of different sizes go on separate sheets, landscape cards are turned on their side, and double-sided cards get a sheet of backs. A leader is placed face up beside the deck. The saved object points at the local images (`file:///…`); the program's Cloud Manager uploads them for online play. See `ui/src/render/tabletopSim.ts`.

## Deck Builder screen

**Deck Builder** in the navigation lists the project's decks with their size and whether they follow the rules. Picking one opens it next to the collection:

- **Collection:** every card in the project, with a search box and card type and element filters. "+" adds a copy; clicking a name shows the card, and its back side beside it when it is double-sided. The search and filters are kept for the project on this device until "Clear filters".
- **Enlarge on hover:** resting the pointer on a card in the collection or the deck enlarges it, both sides for a double-sided card, with the game's own enlarge-on-hover delay and size (Table look) and the viewer's "Enlarge on hover" switch from the game table. Homebrew Player's deck builder (search, card type and element filters, kept per game) and the sealed and draft deck screen do the same.
- **Leader** (games with a leader rule): ★ next to a card in the collection makes it the deck's leader; the leader box shows it, its elements and which elements cards may use. "Only cards that fit the leader" filters the collection.
- **Deck:** name, description, and the cards grouped by card type with − and + for copies. Cards involved in a problem are marked. A box shows the size, the allowed size, each custom rule's count and every problem, updated as the deck changes.
- **Deck stats** (below the check box), updated as the deck changes:
  - **Cost curve**: how many cards cost 0, 1, 2… (10 and more share one bar), with the average. A card's cost is everything in its cost and element cost fields added up; cards whose type has no cost field (such as lands) are left out and counted under the curve. When costs are paid in more than one thing (several resources, or elements), a menu shows the curve for one of them only.
  - **Elements**: how many cards have each element, from their element fields and their element cost; a card with several elements counts for each. Cards with none are "No element".
  - **Card types**: how many cards of each type, when there is more than one.
  - A game without costs or elements just shows fewer parts. The stats are worked out in the screen (`routes/DeckStats.tsx`) from the deck and the game setup; nothing is stored.
- **Save deck**, **Duplicate**, **Export**, **Print sheets** and **Delete** (with confirmation). Leaving a deck with unsaved changes asks first.
- **New deck** and **Import deck** at the top. With no decks, the screen offers to add the demo decks.

## Test bench

The test bench and the game table pick a saved deck for each player, and show each deck's leader when the game has a leader rule. The leader is passed to the match (`leaders` in the match setup) and starts in the leader rule's zone; the table marks it with the leader's name. A deck that breaks the rules shows its problems and stops the match from starting, unless "Allow decks that break the rules (testing)" is ticked.

## App commands

`list_decks`, `get_deck`, `add_demo_decks`, `save_deck`, `save_deck_pair` (a main deck and its paired secondary deck), `rename_deck`, `duplicate_deck`, `delete_deck`, `check_deck` (a saved deck), `check_deck_cards` (unsaved cards and leader, for the editor), `export_deck`, `import_deck`, and `write_png` (with `dpi` for print sheets). The Player has `export_deck`, `import_deck`, `save_deck_pair`, `check_deck_cards` and `write_png` with the same names.

## Print-shop files

**Print as: Print-shop files** (`ui/src/render/printShop.ts`) writes a PDF of sheets (US Letter, A4, Tabloid, A3 or SRA3), a PDF with one card per page (with trim and bleed boxes), or a PNG per card. The corners a rounded frame leaves open are filled with the color of the frame beside them, and the edges are mirrored outwards to make the bleed. On sheets the bleeds touch, the block is centered, and cut marks stand only where they do not cross another card. Backs are placed for the chosen turning edge (mirrored left to right, or top to bottom and upside down); a double-sided card gets its own back, others the game's card back. The PDF writer (`ui/src/render/pdf.ts`) stores each different card once as an RGB JPEG at 300 or 600 dpi and draws the marks as lines.
