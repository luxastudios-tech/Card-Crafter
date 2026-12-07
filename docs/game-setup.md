# Game setup

Game setup is where a game creator defines the building blocks of their game. It lives in **Game setup** in the sidebar and in `crates/cardforge-core/src/setup/`. Nothing here encodes the rules of a particular game: every item is data the creator configured.

## Categories

| Category | What it holds | Notes |
| --- | --- | --- |
| Card types | Description, color, a **default template**, an ordered list of **fields**, summoning requirements, restrictions (copies per deck, zones it can be played to) | Fields decide what a card of this type has. Name is always present. |
| Elements | Description, color, icon, **interactions** with other elements | An interaction is a label per other element ("strong", "weak", "immune" or any word up to 24 characters). What a label does in play is decided later by effects and rules. |
| Resources | Description, color, icon, starting value, minimum, optional maximum, generation (amount per turn, the phase it happens in, whether unspent amounts are lost) | Health, gold, energy, actions: nothing assumes mana. |
| Keywords | Kind (passive, triggered, activated), reminder text, description, **parameters** and **behavior** | Behavior is a list of abilities the keyword gives a card, built with the visual ability editor; parameters (**Values per card**) are values each card sets, such as the 2 in `{Cheaper 2}`. See [mechanics.md](mechanics.md). |
| Summoning requirements | Description and a **condition tree** | See below. Attached to card types, or to single cards through a "Summoning requirements" field. |
| Rarities | Name, color, order | |
| Rules | Players, zones, turn phases, starting hand, draws per turn and the phase they happen in, maximum hand size, first player, win conditions, state checks, deck-building limits (size, copies, copies per rarity) | One document per project. The draw phase and state checks have no editor yet (see [engine.md](engine.md)). |

### Field types

Text, long text (both with an optional maximum and recommended length), number (optional minimum and maximum), yes/no, choice (with options, optionally several values), tags, image (an asset), element (one or several, in order; the first decides a template's element color), keywords, rarity, cost (an amount per resource), element cost (an amount per element, plus "Any", drawn with element icons), summoning requirements and abilities (built with the visual ability editor, see [mechanics.md](mechanics.md)).

Turning on "several values" for an element or choice field turns each card's single value into a one-entry list. Turning it off is refused while any card has more than one value, and the message names the cards. Each field has a stable key (`a-z`, digits and `_`, starting with a letter), a label, a required flag and an optional default.

### Conditions

Summoning requirements are built visually from these blocks, nested up to 8 levels and 64 conditions:

- **All of these / Any of these / Not**: groups.
- **Pay a resource**: a fixed amount, or the card's own cost.
- **Have at least an amount of a resource**, without paying it.
- **Count cards in a zone**: whose zone (yours, the opponent's, anyone's), which zone, optionally only one card type and/or element, compared with at least / at most / exactly a number. This covers board-state, card-based and elemental requirements.
- **Custom**: a description in words, with an optional effect id for when custom effects can be attached.

Requirements are validated now (every resource, zone, type and element they name must exist). They are enforced when the game engine can play cards.

### Zones

Each zone has a key, a name, a role (deck, hand, play area, discard, other; at most one deck and one hand), who can see its cards (everyone, owner only, nobody), whether order matters, whether it is shared by all players, and an optional card limit. The visibility setting is what the engine will use to enforce hidden information.

## References and deleting

Items refer to each other: a card type names requirements and zones, a requirement names resources, zones, types and elements, a card names its type, elements, keywords, rarity and resources, rules name resources, zones and rarities, and elements and resources can name an icon asset.

All of these references are listed by one function, `setup::refs::collect`. It is used to:

- refuse a save that would point at something that does not exist (the whole save is rolled back);
- refuse a rules change that would remove a zone or phase something still uses;
- list an item's usages before deleting it;
- refuse to delete an item, or to remove an asset, while something still depends on it;
- report problems in the setup check shown at the top of the screen.

Two kinds of reference are **soft**: an element interaction pointing at another element, and a copy limit for a rarity. Deleting the target removes those automatically, and the confirmation dialog says so. Every deleted item is written in full to the project's audit log.

## Demo content

New projects include demo content by default (a checkbox in **New project**). Existing projects can add it from **Add demo content**. It contains three rarities, two resources (Energy, Health), three elements (Fire, Water, Earth), four keywords (Rally takes a value and has a real behavior: your other Units get +N Attack this turn), three summoning requirements, three card types (Unit, Spell, Equipment, each with Supertype and Subtypes fields shown in the type line, for example "Legendary Unit - Giant", and an Abilities field; spells go to the discard pile after play), example rules (Units with no Health left are destroyed) and eight cards without artwork. Fireball, Healing Rain and Iron Blade have working abilities. Swift, Guard and Ranged describe combat, which each game defines in its own rules; they stay labels until the game table (Phase 7). Every description starts with "Example" so it is easy to replace.

Demo items are ordinary project data with a demo flag:

- Editing a demo item makes it the user's own; the flag is cleared.
- **Remove demo content** deletes the demo cards and every demo item that the user's own content does not use, and reports the ones it kept. The demo rules are removed only if nothing left over uses their zones or phases.
- Adding demo content twice adds nothing the second time. Items with the same name as existing ones are not duplicated.

The demo is stored as a rule set file, [`crates/cardforge-core/demo/demo.json`](../crates/cardforge-core/demo/demo.json), embedded in the app and imported through the same code as user rule sets. The UI tests load the same file, so the Rust and TypeScript models cannot drift apart unnoticed.

## Rule set files

**Export rule set** writes the project's setup (not its cards) to a JSON file:

```json
{
  "format": "cardforge.ruleset",
  "formatVersion": 1,
  "exportedWith": "0.1.0",
  "name": "My Game",
  "items": [{ "id": "<uuid>", "kind": "element", "name": "Fire", "data": { } }],
  "rules": { },
  "cards": []
}
```

**Import rule set** checks the whole file first and imports in one transaction:

- items whose id already exists are kept (or replaced, if the user ticks that and confirms);
- items whose name matches an existing item of the same kind are not duplicated: the existing item is used and references are remapped to it;
- the file's rules are imported only when the project has none, or when the user chooses to replace them;
- icons that are not in the project are left out, with a warning;
- if anything imported would point at something missing (for example zones, when the rules were not imported), nothing is imported and the message says why.

Files from a newer format version are refused with a clear message.

## Cards

A card's values are checked against its type: required fields, unknown fields, value types and limits, and references. Default values fill in fields left empty when a card is created. Creating, editing, searching, importing and exporting cards is described in [cards.md](cards.md).

## What is not here yet

- Summoning requirements are enforced by the game engine when a card is played (see [engine.md](engine.md)); custom requirements run when they name a condition effect. Abilities and keyword behaviors run in matches (see [mechanics.md](mechanics.md)).
- Deck limits are stored; the Deck Builder will check them.
- Card layouts are covered in [templates.md](templates.md).
