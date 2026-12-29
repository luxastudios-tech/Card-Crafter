# Game setup

Game setup is where a game creator defines the building blocks of their game. It lives in **Game setup** in the sidebar and in `crates/cardforge-core/src/setup/`. Nothing here encodes the rules of a particular game: every item is data the creator configured.

## Categories

| Category | What it holds | Notes |
| --- | --- | --- |
| Card types | Description, color, a **default template**, an ordered list of **fields**, summoning requirements, restrictions (copies per deck, kept out of decks and the collection, zones it can be played to) | Fields decide what a card of this type has. Name is always present. A type can also have **innate keywords**: every card of the type has them in play (behaviors, face-down rules and "has keyword" checks count them), but they aren't printed on the card. It can also have **visual effect** defaults, and a **default back template** for cards with a back side. |
| Visual effects | Layers (projectile, beam, burst, ring, particles, glow, shake, flash, text) with colors, a glyph or image, size, timing and easing | Animations for the table. Card types set defaults for played, destroyed and per action; cards override them on their Effects tab. See [visual-effects.md](visual-effects.md). |
| Elements | Description, color, icon, **interactions** with other elements | An interaction is a label per other element ("strong", "weak", "immune" or any word up to 24 characters). What a label does in play is decided later by effects and rules. |
| Resources | Description, color, icon, starting value, minimum, optional maximum, generation (amount per turn, the phase it happens in, whether unspent amounts are lost) | Health, gold, energy, actions: nothing assumes mana. |
| Keywords | Kind (passive, triggered, activated), reminder text, description, **parameters**, **behavior** and an optional **status group** | Behavior is a list of abilities the keyword gives a card, built with the visual ability editor; parameters (**Values per card**) are values each card sets, such as the 2 in `{Cheaper 2}`. See [mechanics.md](mechanics.md). |
| Summoning requirements | Description and a **condition tree** | See below. Attached to card types, or to single cards through a "Summoning requirements" field. |
| Rarities | Name, color, icon, order | The icon is drawn by rarity symbols on cards as a solid silhouette in the rarity color (see [templates.md](templates.md)). |
| Tags | Every tag the cards use (from their tag fields and choice fields), with how many cards have it; each tag can have an optional **color** and a **note** | Tags stay free words typed on cards. Settings are kept in the rules (`rules.tags`), matched by name ignoring case, and only exist for tags you set something on. A template color of **Tag color** follows them (see [templates.md](templates.md)). A tag with no color still works in effects, conditions and deck rules, such as a secondary deck that may only hold Raccoon cards. "Set up a tag no card has yet" prepares a tag before cards use it. |
| Rules | What element interaction labels do to damage (weakness, resistance, immunity; see [mechanics.md](mechanics.md#weakness-and-resistance)), players, zones, turn phases (each can be skipped on the first turn), starting hand, mulligans, a bonus for players going later, opening deals into zones, draws per turn and the phase they happen in, maximum hand size, first player, words for card states, win conditions (including condition-based rules and a turn limit), state checks, deck-building limits (size, copies, copies per rarity, allowed elements, most elements per deck, custom rules, an optional leader rule, an optional second deck with its own rules and names; see [decks.md](decks.md#primary-and-secondary-decks)), **resources in matches** (each resource on, off or on the demo's settings), **combat** (what can be attacked, blocking) | One document per project. The draw phase and state checks have no editor yet (see [engine.md](engine.md)). |

### Field types

Text, long text (both with an optional maximum and recommended length), number (optional minimum and maximum), yes/no, choice (with options, optionally several values), tags, image (an asset), element (one or several, in order; the first decides a template's element color), keywords, rarity, cost (an amount per resource), element cost (an amount per element, plus "Any", drawn with element icons), summoning requirements, abilities (built with the visual ability editor, see [mechanics.md](mechanics.md)) and **X value** (how the card's X is worked out, see [X values](mechanics.md#x-values)).

A number field and any amount of a cost or element cost can be **X** (the X button beside the input). X is worked out when the card is played and drawn as an X in a circle.

Turning on "several values" for an element or choice field turns each card's single value into a one-entry list. Turning it off is refused while any card has more than one value, and the message names the cards. Each field has a stable key (`a-z`, digits and `_`, starting with a letter), a label, a required flag and an optional default.

### Conditions

Summoning requirements are built visually from these blocks, nested up to 8 levels and 64 conditions:

- **All of these / Any of these / Not**: groups.
- **Pay a resource**: a fixed amount, or the card's own cost.
- **Have at least an amount of a resource**, without paying it.
- **Count cards in a zone**: whose zone (yours, the opponent's, anyone's), which zone, optionally only one card type, element and/or keyword, compared with at least / at most / exactly a number. This covers board-state, card-based and elemental requirements.
- **Custom**: a description in words, with an optional effect id for when custom effects can be attached.

Requirements are validated now (every resource, zone, type and element they name must exist). They are enforced when the game engine can play cards.

### Zones

Each zone has a key, a name, a role (deck, hand, play area, discard, other; at most one deck and one hand), who can see its cards (everyone, owner only, nobody), whether order matters, whether it is shared by all players, and an optional card limit. The visibility setting is what the engine will use to enforce hidden information.

### Resources in matches

Rules > **Resources in matches** sets each resource (`rules.resourceModes`, by resource id; missing means on):

- **On**: the resource's own settings.
- **Demo settings** (offered for resources the demo content also has, matched by id, else by name): the demo's starting amount, generation and limits are used in matches, whatever the resource's own settings say. Switching back to On uses the resource's settings again; they are never overwritten. For the demo's Energy this is "starts at 0, +2 each turn, up to 10".
- **Off**: the resource is not part of matches. Players don't have it, it is not shown on the table (even in the developer view), costs in it are free (card costs, "Pay a resource" requirements, ability costs, elements it pays for fall back to their pool), "have at least" requirements on it pass, win conditions on it never happen, and effects that change it do nothing. Its settings are kept for when it is turned back on.

This is how a game turns Energy on, off or back to the demo's Energy. Deleting a resource removes its mode (a soft reference).

### Combat

Rules > **Combat** (`rules.combat`) says which attacks may be used: **opposing creatures and the opposing player** (default), **only the opposing player**, **only opposing creatures**, or nothing, whether **defenders may block** (default on), and whether **"can't be targeted" also stops being attacked and blocking** (default off, so Hexproof-style protection only stops spells and abilities). It applies to abilities marked as attacks and to targets marked as blockers in the ability editor (see [mechanics.md](mechanics.md#attacks-and-blockers)); the section counts how many card type and keyword abilities are marked.

### Table

Rules > **Table** sets how the game table looks and where zones sit (`rules.table`). Everything is optional; an untouched table is left out of the rules file.

- **Card back**: the image shown for cards a player may not see (decks, the opponent's hand, face-down cards). Without one, a plain patterned back is drawn.
- **Table background** image with a fit (fill, show whole, repeat), and a **background color**.
- **Playmat** image and color, drawn under each player's side.
- **Zone color**, **zone outline**, **text color**, **highlight color** (whose turn it is, selected cards, drop targets), and a **font** installed on the computer.
- **Zone placement**: for each zone, where it sits on its owner's side (middle, side column, player's edge) and how its cards are shown (pile, row, fan, or **held in a hand**). "By role" places hands at the edge as a fan, decks and discard piles in the side column as piles, and play areas in the middle as rows. Shared zones always sit in the middle of the table.
  - **Held in a hand** fans the cards out on a curve, tilted like cards held in a real hand. **Spread** is the angle from the first card to the last (0 to 120 degrees, default 30); each card tilts at most 14 degrees from its neighbour, and big hands tuck the cards further under each other. The pointed-at card lifts and straightens. The other player's hand of card backs is drawn upside down, as if held across the table.
  - **Cards drawn from here** (every zone but hands): how a card that moves from this zone into a hand travels there, and an optional visual effect where it lands. Motions: **Slide to the hand** (default), **Slide and turn over** (it leaves face down and turns over on the way, for cards the viewer may see), **Fade in**, or **No movement**. The effect is any visual effect from Game setup, with the usual color, size and speed options. Each zone sets its own, so drawing from the deck and returning a card from the discard pile can look different.

#### Battle screen

The **Battle screen** settings under the zone table change how the match looks while it is played:

- **Enlarge on hover**: a card the pointer rests on is drawn large with the card renderer (20 to 95 percent of the window's height) after the delay (0 to 10 seconds), above it, or below or beside it when there is no room. It is on by default, and players turn it on or off with the **Enlarge on hover** switch on the Play screen and the test bench (kept on this device). These settings only say how it looks; when a game has none, every face-up card is enlarged after half a second at 55 percent. **Every face-up card** includes cards in play and the top of discard piles; turned off, only cards in hands are enlarged. It works in every hand arrangement. Card backs are never enlarged, so it shows nothing a player may not see. A double-sided card is enlarged with both sides next to each other, the side that is up first, for every player who can see its front. Its card details have a **Front | Back** switch as well, whatever these settings say. While it is on, the browser's name tooltip is not shown, so the two do not overlap.
- **Pop-ups in the middle of the screen** (`centerPopups`): "may respond" prompts and the match result show in a box over the middle of the table instead of in the side panel. The player can send one to the side panel with **Show in the side panel instead**. Off by default; on in the demo. A person's choices (targets, blockers, "you may") always show in the middle of the screen, with the rest dimmed, until answered, whatever this says; cards on the table can still be clicked to pick them.
- **Seconds to answer a decision** (Rules > Turns, `turn.decisionSeconds`): a countdown on each decision, 5 by default, 0 for none. When it runs out, a "you may" is declined, an optional pick is skipped, and anything else is picked at random; the log says so. **Decision timer** on the test bench and the table's start screen switches it off for a match.
- **Show element icons on cards on the table**: small icons (or colored letters, for elements without an icon) in the corner of each card, from the card's element field.
- **How amounts look**: for each resource (Energy, Health and so on) and each element pool:
  - **Shown as**: **Name and number** (default), **Bar** (fills up to the full bar, with the number on it), **Pips** (one icon or dot per point, up to 20, then "+N"), or **Hidden** (not shown to players; the developer view shows it dimmed with its − and + buttons).
  - **Color** and **Icon** replace the resource's or element's own. **Full bar** is the amount of a full bar or row of pips (1 to 1000); empty uses the resource's maximum, else its starting amount (an element pool's maximum, for pools). **Hide** leaves the name out (the number stays readable to screen readers).

These are only for show: the engine never sees them. Looks name resources and elements, and draw effects name visual effects, as soft references: deleting the resource, element or visual effect removes the look or effect instead of being blocked. The draw animations follow the table bar's **Animations** checkbox and the system's reduced-motion setting, like every other visual effect.

A small preview beside the settings shows the colors and images. The card back and the table images are references like any other: an image in use cannot be deleted, and addon export carries them.

**Automatic layout** places zones by the settings above. **Designed layout** (`mode: "free"`) uses what was placed in the table designer.

### Realms layout and match backgrounds

`rules.table.mode`: `auto` (left out), `free` (the table designer) or `realms`. `realms` is drawn by `ui/src/table/RealmsTable.tsx` with sizes that follow the window, so the whole match is on one screen; `ready.rs` gives it to games made with the ready-made front end. An existing game keeps its layout. `theme.backgroundScene` names one of Homebrew's pictures (`ui/src/hub/scenes.ts`), used when there is no `backgroundAssetId`.

`rules.table.realms` holds what the creator changed on it in the table designer: `zones` (zone id to `box` for the viewer's side and `opponentBox` for the other), `parts` (`you`, `opponent`, `actions`, `menu`, `log`, `banner`, each a box) and `layers` (images, text and shapes between the background and the cards, the same format as `rules.table.layers`). Boxes are percent of the match screen without the log. Only what was moved is stored; `ui/src/table/realmsPlaces.ts` works out the usual place of everything else, so zones added later get a place too. Once anything is moved, every piece is drawn in its own box and its cards are fitted to it. With several opponents, the other players share the area of the opponent's boxes side by side, and only the viewer's own pieces follow their boxes. The boxes of the free layout (`zones.*.box`) and its `layers` are kept apart, so switching between the layouts loses nothing.

`tableBackground` (`{scene}` or `{imageAssetId}`) on a campaign, a battle, a run, a tournament or an event replaces the table's background for its matches. The core puts it in the match setup (`MatchSetup.background`), so a saved match and its replay keep it. An event's is added by the table when a match starts outside of the others.

### Table designer

Rules > Table > **Open the table designer** (`/table-designer`) lays the table out on a canvas, the way the Template Designer lays out cards. The canvas is the real table renderer drawing a sample match with the project's own zones and cards, seen by Player 1 (so the other hand shows card backs).

When the table is a **Realms** table the designer edits it in place: every zone, both players' info, the turn and buttons, the menu, the log button and the boss bar have a handle, presets are "The usual places", "Mirrored" and "Large play area", and "Back to its usual place" undoes a move. The rest of this list is about the designed layout; layers, selecting several pieces, snapping, undo and the 2 to 4 player preview work the same on both.

- **Start from** a preset (Classic, Wide arena, Compact). A preset places every zone, adds a playmat for each side and a player info box, and keeps the look and any decorations.
- **Zones**: drag a zone's box to move it, drag its corner to resize, or type Left, Top, Width and Height (percent of the table). Each zone can set how its cards show, the card height, a label shown instead of its name, frame fill, outline, corner rounding and opacity, and can hide its name or its frame. Zones not placed yet are listed under "Not placed yet" and sit below the table until placed.
- **The other player's side** mirrors yours (turned half a turn) unless "Designed separately" is chosen; then each zone gets a second box for the opponent. Shared zones have one box.
- **Layers**: images, text and shapes with position, size, rotation, opacity, order (bring forward, send backward), duplicate and delete. "Repeat on the other player's side" draws a layer again, turned, for the opponent (a playmat). Layers are drawn under the zones and never take clicks.
- **Player info** (each player's name and resources) can be placed on the table; the opponent's is the mirror. Without it, player info shows above the table.
- **Side panel** puts card details, choices and the log on the right or the left. A **font file** from the project's assets can be used for the table's text, so the font travels with the game.
- **Select several pieces** with Shift-click or Ctrl-click (zones, layers and player info), or by dragging a box over empty space: every piece it touches is selected (hold Shift or Ctrl to add them to the selection; a plain click on empty space clears it). Dragging one moves them all; the panel then offers Align left, Center across, Align right, Align top, Center up and down, Align bottom, Duplicate selected layers and Clear selection.
- **Preview players** shows the table with 2, 3 or 4 players. With more than one opponent, each opponent gets a seat across the top of the table: their side of the design is shrunk into a slot of its own, side by side, with their player info. Handles show only in the 2-player preview.
- Snap to a 1%, 2.5% or 5% grid, undo and redo (Ctrl+Z, Ctrl+Y), Discard changes, and Save table. Saving reads the latest rules and replaces only `rules.table`, so other rule changes saved meanwhile are kept.

Positions are percent of a 16:9 table that scales to the window, so a design looks the same on any screen size. In a zone without a card height, cards fit the zone's height.

## References and deleting

Items refer to each other: a card type names requirements and zones, a requirement names resources, zones, types and elements, a card names its type, elements, keywords, rarity and resources, rules name resources, zones and rarities, and elements, resources and rarities can name an icon asset.

All of these references are listed by one function, `setup::refs::collect`. It is used to:

- refuse a save that would point at something that does not exist (the whole save is rolled back);
- refuse a rules change that would remove a zone or phase something still uses;
- list an item's usages before deleting it;
- refuse to delete an item, or to remove an asset, while something still depends on it;
- report problems in the setup check shown at the top of the screen.

Two kinds of reference are **soft**: an element interaction pointing at another element, and a copy limit for a rarity. Deleting the target removes those automatically, and the confirmation dialog says so. Every deleted item is written in full to the project's audit log.

## Demo content

New projects include demo content by default (a checkbox in **New project**). Existing projects can add it from **Add demo content**. It contains three rarities, two resources (Energy for Unit abilities, Health), seven elements (Fire, Water, Earth, Air, Shadow, Light, Arcane), four keywords, three summoning requirements, four card types (Unit, Spell, Artifact and Land; the first three have Supertype and Subtypes fields shown in the type line, for example "Legendary Unit - Giant", an element cost and an Abilities field; spells go to the discard pile after play; a Unit's element is optional, so colorless Units are allowed, and Units may have 0 Health), example rules (a starting hand of 7, a Lands zone, Units with no Health left are destroyed, a Leader zone and a commander-style leader rule) and 119 cards without artwork, 13 of them with two or three elements. Iron Blade, Guardian Shield and Traveler's Lantern are Artifacts with the Equipment subtype ("Artifact - Equipment"); they have no element, so any deck can use them.

**Artifacts.** The type that used to be called Equipment is now **Artifact** (its frame is the **Artifact frame**). Equipment is a subtype of Artifact. **Artifact creatures** are Units with the supertype **Artifact** ("Artifact Unit - Construct"), so they attack and block like any Unit; they have no element and cost only "any element", so any land pays for them. Projects with the older demo see the rename as an ordinary demo update (the demo keeps the item's first addon key, see `FIRST_KEYS` in `addons/demo.rs`).

- **Lands pay for cards.** Every card costs elements (for example 1 Fire and 2 of any element). A **Land** card type has an innate ability, "Tap: add 1 of this land's element to your pool", and each player may play one Land a turn (Restrictions > Plays per turn). A land with two elements asks which one each time. Unspent elements empty from the pool at the End phase. There is a basic land per element (Ember Crag, Tidepool Grotto, Mossy Hollow, Windswept Peak, Gloomfen, Sunlit Meadow, Leyline Ruins) and four dual lands for the commander decks.
- **Combat is the Unit type's innate abilities**, built from ordinary abilities so it can be changed like anything else: in your Main phase a Unit taps to **attack an enemy Unit** (both deal damage equal to their Attack, the strike back dealt by the defender; a Ranged attacker takes none back) or to **attack the player**. When it attacks the player, the defender may **block** with one of their untapped Units (choosing none takes the damage). The attacks and the blocker are marked in the ability editor, so Rules > Combat can allow only attacks on the player, or turn blocking off. A Unit arrives tapped, so it cannot attack or block until your next turn, unless it has **Swift**. The targets of these abilities decide what a Unit can attack and block. A Unit with **Flying** can only be attacked or blocked by Units with Flying or Ranged: an **only if** condition on those targets (see [mechanics.md](mechanics.md#only-if-comparing-a-target-with-this-card)). **Rally** takes a value: your other Units get +N Attack this turn. **Guard**: while a player controls a Unit with Guard, enemies can only attack their Units with Guard, not their other Units or the player (a "count cards in a zone" condition with a keyword, on the attack abilities).

- **Leader rule:** each deck is led by a card with the Legendary supertype. The leader starts the match in its owner's **Leader zone** and can be played from there; every card in the deck must match the leader's elements (cards with no element are always allowed). Leaders do not count toward the deck size. See [decks.md](decks.md).
- A single-element **demo deck for every element** (seven decks of 75 cards: 45 spells, Units and Equipment, and 30 basic lands), each built around a subtype and led by the legendary Unit that boosts it:
  - **Fire, Imps:** fast Units and burn. Pyros, the Undying Flame gives your other Imps +1 Attack and deals 1 damage to the enemy whenever you play a Fire Spell. Kindle gives your Imps +2 Attack this turn.
  - **Earth, Golems:** sturdy Units that grow together. Stone Brute gives your other Golems +1 Attack and +1 Health. Stoneskin gives your Golems +2 Health.
  - **Water, Spirits:** card draw and healing. Nereus, Tide King gives your other Spirits +1 Attack and +1 Health, and heals you and draws a card at the start of your turn.
  - **Air, Birds:** fast and active. Birds spend Energy on activated abilities (Gale Hawk), Updraft returns a Unit to replay its "when played" ability, and Zephyr, King of Storms gives your other Birds Swift and pays Energy to strike enemy Units.
  - **Light, Knights and Clerics:** Units that grow together and heal. Aurelius, Dawn Paladin gives your other Knights +1 Attack and +1 Health and gives you 2 Health at the start of your turn. Radiant Charge gives your Knights +2 Attack this turn; Temple Healer and Beacon of Hope heal.
  - **Arcane, Mages:** spells and card draw. Archmage Velor gives your other Mages +1 Attack and draws a card whenever you play a Spell. Mana Surge adds 2 Arcane to your pool, Arcane Barrage burns the enemy and draws.
  - **Shadow, Undead:** Units that want to die. Death triggers (Grave Rat, Wailing Wraith), sacrifice for value (Dark Pact, Ghoul), Skeleton tokens (Bone Caller) and Raise Dead. Morvane, the Bone King gives your other Undead +1 Attack and makes a Skeleton whenever one of your Units is destroyed. The Skeleton card exists for tokens and is not in any deck.
- An **Artifact demo deck** (75 cards, colorless): eleven artifact creatures (Constructs) plus the three Equipment, with 30 lands of every element. Forgemaster Automaton (a Legendary Artifact Unit) gives your other Constructs +1 Attack and +1 Health. Because the demo leader rule only checks cards whose cost names an element (**Only check cards that have an elemental cost**), a colorless leader can use any lands.
- Two **75-card commander decks** (45 cards and 30 lands, dual lands included), mixing single-element cards with two- and three-element ones:
  - **Dawnstorm Crusade (Fire, Air, Light):** led by Solaron, Dawnstorm Herald, who gives your other Units +1 Attack and burns the enemy whenever you play a Spell. Knights (Lightbringer Captain), Angels (Skyglass Seraph), Swift Units (Ashwing Drake, Prism Phoenix) and spells (Cinder Gale, Dawn Wind, Purifying Flame).
  - **Veilborn Covenant (Shadow, Arcane):** led by Malzeth, the Veiled Lich, who makes a Skeleton at the start of your turn and draws a card whenever one of your Units is destroyed. Undead that pay off when they die (Veil Wraith, Bone Hound), Skeletons (Hexbound Ghoul, Grimoire of Bones) and Mages that draw (Rune Scholar, Spellweaver).
- Mirror Tide (Water and Arcane), Sanctum Golem (Earth and Light) and Tide Warden (Water and Earth) are extra multi-element cards to build your own decks with.

The decks are stored in [`crates/cardforge-core/demo/decks.json`](../crates/cardforge-core/demo/decks.json). Adding the demo content also adds them as saved decks (flagged as demo), and removing the demo removes the demo decks the user has not edited. A demo deck finds each card by its demo id, or else by its name, so the decks can also be added to a game installed from an addon (where the cards have new ids). The demo rules allow 40 to 75 cards plus the leader and 4 copies of a card (2 of a Rare or an Equipment, 40 of a Land), so the demo decks are valid. Every description starts with "Example" or "Demo" so it is easy to replace.

Demo items are ordinary project data with a demo flag:

- Editing a demo item makes it the user's own; the flag is cleared.
- **Remove demo content** deletes the demo cards and every demo item that the user's own content does not use, and reports the ones it kept. The demo rules are removed only if nothing left over uses their zones or phases.
- Adding demo content twice adds nothing the second time. Items with the same name as existing ones are not duplicated.
- **Keep demo content…** makes all of it the project's own in one step, edited or not: every demo item, card, deck and the demo rules lose the demo mark, so **Remove demo content** no longer removes them and later demo updates no longer change them (the project stops tracking the built-in demo addon). Code: `setup::demo::promote`.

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
- Deck limits are checked against saved decks (see [decks.md](decks.md)).
- Element pools are set on each element (starting amount, maximum, the phase when the active player's pool empties, or a resource that pays the element instead). How element costs are paid is set in Rules, and each card type with an element cost field can choose its own way, including a custom payment effect. A card type can also send its cards to a zone after they are played (spells to the discard pile). Rules also set the phase in which cards are drawn and the checks run after every action.
- **Drawing cards** (Rules > Drawing cards): "Cards drawn each turn" is the draw limit. The turn's cards are drawn automatically when the draw phase starts, or by the player clicking their deck during the draw phase, with "Draw any cards left when the draw phase ends" on or off. Card effects that draw are never limited. See [engine.md](engine.md#drawing).
- **Innate abilities** (each card type): abilities every card of the type has, on top of its own abilities and its keywords' behaviors, built with the same ability editor. Examples: a Trap that is always played face down (Played: Always face down), a Land that taps for its element, and a Unit's attack and block abilities, whose targets set what it can attack or block. "Using an ability taps the card" adds "tap this card" to the cost of every activated ability of the type. **Plays per turn** (Restrictions) limits how many cards of the type each player may play a turn, such as one Land; cards put into play by effects do not count. See [mechanics.md](mechanics.md#innate-abilities-of-card-types).
- **Face-down cards** (Rules > Face-down cards): whether cards can be played face down at all, and whether players may reveal their own face-down cards on their turn. Each card type sets **Played**: face up (default), face down, or the player's choice, and a keyword can override it ("Cards with this keyword are played"). See [engine.md](engine.md#face-down-cards).
- **Responding** (Rules > Responding): turn it on to let players answer each other's actions, choose whether everything waiting resolves after one round of passing or one item at a time, and whether players with nothing to respond with are skipped. Each phase can then let players respond before it ends. A card type's **Speed** (Normal or Response) says whether its cards can be played in response, and activated abilities have the same Speed setting plus "Can be used while face down" for traps. See [engine.md](engine.md#responding).
- Card layouts are covered in [templates.md](templates.md).

## Style

The **Style** tab names the game's colors and fonts once (`rules.style`: `colors` with `id`, `name`, `color`; `fonts` with `id`, `name`, `family` and an optional `assetId`). Template colors, the table (`rules.table` and the table looks) and the front end follow a color by storing `#rrggbb@id`, and a font through `namedFont` (`namedHeadingFont` for headings). Elements, rarities, tags and visual effects keep their own colors. Saving the style also refreshes the color kept before each `@` in the rules, so removing a color leaves the last one in place. The style is presentation only: the engine never reads it.

## Rulebook

**Rulebook** (under Share) writes the game's rulebook from its settings: how to win, building a deck, setting up, the turn, playing and paying, combat, buying from markets, match states, kinds of cards, the play area, resources, elements, keywords and other rules. A section about something the game does not have stays empty and is not printed.

Any section can be renamed, hidden, moved or rewritten, and you can add your own. Text you wrote is never replaced: when the rules behind an edited section change, it is marked **Rules changed** and shows what the app would write now. **Card with its parts explained** adds a card with numbered parts. **Print or PDF…** prints it (pick "Save as PDF" as the printer for a file); **Save web page…** writes one HTML file with everything inside; **Save text…** writes Markdown.

Only the changes are kept (`rules.rulebook`: `title`, `intro`, `sections`, `look`); an untouched rulebook saves nothing. A section has `part` for one the app writes, `text` when the creator changed it, and `basis`, a mark of the written text it started from. The text is written by `ui/src/rulebook/generate.ts` and drawn by `page.ts`, one page for the preview, the printer and the file. The engine never reads any of it.
