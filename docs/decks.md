# Decks

Each project keeps its own decks in its database (`decks` table, schema version 5; see [database.md](database.md)). The core code is in [`crates/cardforge-core/src/decks/mod.rs`](../crates/cardforge-core/src/decks/mod.rs).

## A deck

A deck has an id (UUID), a unique name (ignoring case, 1 to 60 characters), a description and a list of entries, each a card id and a count. Repeated entries for the same card are merged and zero counts dropped when a deck is saved. Limits: 500 different cards, 99 copies of one card, 1,000 decks per project.

Decks can be created, renamed, duplicated ("Name (copy)", "Name (copy 2)", ...) and deleted. Deleting needs confirmation and writes the deck to the audit log.

A deck may be saved while it breaks the game's rules, so unfinished decks can be kept. Checking reports the problems.

## Checking a deck

`decks::check` compares a deck with the game's deck rules (Rules > Deck building) and returns a report: whether the deck is valid, its size, the elements it uses, a count for every custom rule, and a list of problems. Each problem has a kind, a message and the cards involved.

| Kind | Problem |
| --- | --- |
| `missingCard` | The deck names a card that was deleted or is in the trash |
| `tooFew` / `tooMany` | Fewer cards than the minimum, or more than the maximum |
| `copies` | Too many copies of one card. The limit is the card type's "copies per deck", else the lowest limit of the card's rarities, else the game's "copies of a card" |
| `element` | A card has an element that is not in the allowed list (an empty list allows every element) |
| `elementCount` | The deck mixes more elements than "most elements in one deck" |
| `rule` | A custom rule's count is below its minimum or above its maximum |

### Custom rules

A custom rule has a name, a filter and a minimum, a maximum or both. The filter picks cards by one of: card type, element, keyword (set on the card or written in its text), rarity, or tag (in a Tags field, ignoring case). For example "Spells: card type Spell, at most 3", or "Champions: tag Champion, at least 1". Copies count: two copies of a Spell count as 2.

Game rules that name an element, card type, keyword or rarity in deck rules block deleting that item, like other references.

## Demo decks

Adding the demo content adds the five demo decks as saved decks flagged as demo. Entries for demo cards the project no longer has are left out. Editing a demo deck makes it the user's own. Removing the demo content removes the demo decks that are still flagged as demo.

## Deck files

A deck exports to a JSON file (`.cfdeck`):

```json
{
  "format": "cardforge-deck",
  "formatVersion": 1,
  "exportedWith": "CardForge 0.1.0",
  "name": "Fire demo deck",
  "description": "...",
  "cards": [{ "cardId": "cf0de007-...", "name": "Ember Scout", "count": 3 }]
}
```

Importing creates a new deck. Each entry is matched to a card by id, then by name (ignoring case; cards in the trash are ignored). The result lists entries matched by name and entries with no matching card, which are left out. A taken deck name gets "(copy)". Files over 2 MB, of another format, or from a newer format version are refused.

## Deck Builder screen

**Deck Builder** in the navigation lists the project's decks with their size and whether they follow the rules. Picking one opens it next to the collection:

- **Collection:** every card in the project, with a search box and card type and element filters. "+" adds a copy; clicking a name shows the card.
- **Deck:** name, description, and the cards grouped by card type with − and + for copies. Cards involved in a problem are marked. A box shows the size, the allowed size, each custom rule's count and every problem, updated as the deck changes.
- **Save deck**, **Duplicate**, **Export** and **Delete** (with confirmation). Leaving a deck with unsaved changes asks first.
- **New deck** and **Import deck** at the top. With no decks, the screen offers to add the demo decks.

## Test bench

The test bench picks a saved deck for each player. A deck that breaks the rules shows its problems and stops the match from starting, unless "Allow decks that break the rules (testing)" is ticked.

## App commands

`list_decks`, `get_deck`, `add_demo_decks`, `save_deck`, `rename_deck`, `duplicate_deck`, `delete_deck`, `check_deck` (a saved deck), `check_deck_cards` (unsaved cards, for the editor), `export_deck`, `import_deck`.
