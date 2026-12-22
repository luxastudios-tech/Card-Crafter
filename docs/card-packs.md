# Card packs

Card packs are optional. When a game turns them on, players of the
published game start with some cards, open packs to unlock the rest, and
build decks only from cards they have. CardForge itself (the Deck Builder,
the test bench and Game Studio) always uses every card, so a creator can
test everything.

## Where the settings live

Packs are part of the game rules (`GameRules.packs`, `PackRules` in
`setup/model.rs`). That means they need no migration, travel with rule set
files, game addons and published games, and card and asset ids inside them
are turned into keys on export and back into ids on install like everything
else in the rules. When packs are off and nothing else is set, no `packs`
key is written, so older rules stay byte for byte the same.

```jsonc
"packs": {
  "enabled": true,
  "collection": "copies",          // missing: "unlock"
  "lockedCards": ["<card id>"],    // must be pulled; every other card is unlocked by default
  "packs": [{
    "id": "<uuid>",
    "name": "Emberfall",
    "description": "Fire cards.",
    "cardsPerPack": 5,             // 1 to 30
    "cards": ["<card id>"],        // what the pack can hold
    "rarityWeights": { "<rarity id>": 20 },  // missing rarities weigh 10
    "noDuplicates": true,
    "look": { "color": "#c92a2a", "color2": "#f08c00", "textColor": "#ffffff",
              "imageAssetId": "<asset id>", "imageFit": "window", "tagline": "Booster", "foil": true,
              "effects": true,                       // missing: on
              "specialRarities": ["<rarity id>"] }   // a big reveal for these
  }],
  "earning": {                     // missing: packs are opened freely
    "enabled": true,
    "startingPacks": 3,            // 0 to 100, given the first time the Packs screen opens
    "perWin": 1,                   // 0 to 100, for a match Player 1 wins
    "perLoss": 0,                  // 0 to 100, for a finished match Player 1 does not win
    "minTurns": 3                  // 0 to 1000: the turn a match must reach to earn anything
  }
}
```

The pack picture is an asset reference (it blocks deleting the asset and is
copied into published games); rarity weights are soft references. Card ids
that no longer exist are ignored.

Sealed and draft events are made from the same packs; see
[limited.md](limited.md).

## Foils

A foil is a shine on the copy a player pulls, never on the card itself:
the project keeps one card, and the player's collection keeps its normal
and foil copies apart.

```jsonc
"packs": {
  "foils": [{                       // up to 12 kinds
    "id": "<uuid>", "name": "Holo",
    "area": "art",                  // "art" (the picture), "full" (the whole card) or "frame" (all but the picture)
    "weight": 1,                    // how likely, against the other kinds a pack allows (0 to 1000)
    "look": { "pattern": "holo",    // "rainbow", "sparkle", "lines" or "holo"
              "colors": ["#ff6b6b", "#4dabf7"],   // 1 to 6
              "intensity": 0.45,    // 0 to 1
              "angle": 120,         // degrees
              "speed": 4,           // seconds per sweep; 0: still
              "textureAssetId": "<asset id>" }    // optional, tiled into the shine
  }],
  "packs": [{ "foilChance": 5,       // percent per pulled card, 0 to 100
              "foilKinds": ["<foil id>"] }]       // missing or empty: every kind
}
```

- **Pulling.** `packs::roll_foils` rolls each pulled card against the
  pack's chance, then picks a kind by weight among the kinds the pack
  allows. It uses its own stream of the opening's seed, so a pack pulls the
  same cards whether or not it has foils. `PulledCard.foil` names the kind.
- **Collection.** A foil copy counts as a copy (`pulled`), and
  `CardOwnership.foils` says how many of them are each foil kind. The
  Player stores them in `collections/<game id>.json` as `foils` (card key ->
  foil kind id -> copies); the pack test keeps them in its pretend
  collection.
- **Decks and the table.** A player's own deck can show one owned foil per
  card (`Library::set_deck_foils`, command `set_deck_foils { id, foils }`,
  stored as `foils` on the deck by card key; premade decks cannot). The
  game table draws the player's cards with the foil their deck chose.
- **Drawing.** The shared card renderer draws the shine as a layer on top
  (`render/foil.tsx`): clipped to the template's picture windows (image
  components bound to a card field) for an art foil, the whole card for a
  full-art foil, and the card with the picture windows masked out for a
  frame foil. A card whose template has no picture window gets the whole
  card for an art foil and no mask for a frame foil. Movement is SVG
  animation and stops with the system's reduced-motion setting.
- **Opening.** A foil card flips with a glow and a "<Foil name>!" label.
- **Collection screen.** The completion bar, a count per foil kind of the
  different cards owned in it, foil badges on each card, a **Foils**
  filter, and a Normal / foil switch when enlarging a card.
- **In CardForge.** Card packs > **Foils** lists the kinds, edits each
  one's name, area, weight, pattern, colors, strength, angle, speed and
  texture with a live preview on any of the game's cards; each pack has
  **Foils in this pack** (chance and kinds). Try opening shows foils too.

## Collection modes

| Mode | Pulling a card | Deck limit |
| --- | --- | --- |
| `unlock` (default) | Unlocks it for good | As many copies as the deck rules allow |
| `copies` | Adds one copy | The copies pulled (unlocked-by-default cards have no limit) |

## Opening a pack

`packs::open(state, pack_id, seed)` draws `cardsPerPack` cards from the
pack's live cards, each weighted by its rarity, with the engine's seeded
generator. With `noDuplicates` a card leaves the pool once drawn, so a pack
can come out short when it holds fewer cards than it pulls. A rarity weight
of 0 never comes out. The Player opens with a fresh random seed.

## Earning packs

With `earning.enabled`, players earn packs by playing instead of opening them
freely. Earned packs are one count, spent on any pack of the game.

- `Library::pack_status` gives a new player `startingPacks` the first time and
  reports `packsToOpen` (`null` when packs are opened freely).
- `Library::open_packs` refuses to open more packs than the player has, and
  takes them off the count.
- `Library::reward_match` pays a finished match: `perWin` when Player 1
  (seat 0) is among the winners, otherwise `perLoss`, and nothing when the
  match ended before turn `minTurns` (turns count every player's turns). It
  is keyed by the match seed and remembered (the last 200), so a match pays
  once, also after a restart (same seed) or a resume. An unfinished match or
  a game that opens packs freely gives `None`.
- The Player calls `reward_match` in the core after every accepted table
  command, so a reward does not depend on the screen; the
  `table_match_reward` command reads the same (idempotent) result to show
  "you earned N packs" under the match result.

The count lives in `collections/<game id>.json` (`packsToOpen`, `rewarded`),
on the player's own computer, like the rest of the collection.

## Opening effects

With `look.effects` on (the default) and animations allowed (the table's
animations switch, and the system's reduced-motion setting), opening shows
sparks along the tear and a shake while dragging, a burst of light and
flying bits as the pack opens, and a glow in each card's rarity color as it
flips. Cards of a rarity in `specialRarities` get rotating rays, a pulse and
a "<Rarity>!" label. Everything is CSS and display only.

## Opening several packs

A player can open 1 to 5 packs of one kind at once
(`Library::open_packs`, `open_pack { packId, count }`). They tear as one
stack, and the cards come out pack by pack (`PackOpening.packs`). A card
pulled twice in one go is "New!" only the first time. Try opening in the
studio can preview several packs too.

## CardForge Player

The Player stores what a player has pulled in
`collections/<game id>.json`, by card key, so it survives updates of the
game, like players' decks:

```json
{ "cards": { "ember-scout": 2 }, "packsOpened": 3 }
```

- **Open packs** (next to Play and Decks, only for games with packs on):
  every pack with its look, an "Open pack" button, and the player's
  collection with locked cards greyed out. Opening a pack is dragging across
  the tear line at the top of the pack (or the Tear open button); the cards
  then come out face down and flip when clicked. Cards that were locked
  before show "New!".
- **Decks**: the card list shows only unlocked cards, and in copies mode
  "+" stops at the copies owned.
- **Deck checks** (`Library::check_deck`) add a `locked` problem for cards
  the player does not have, premade decks included, so the table will not
  start a match with them. `start_table_match` checks the dealt decks again
  in the core (`Library::check_match_decks`), so the rule does not depend on
  the screen.

Commands: `pack_status`, `open_pack { packId, count? }` (count 1 to 5, default 1), `table_match_reward`, `set_deck_foils { id, foils }`.

## In CardForge

- **Card packs** (its own tab): the on/off switch (saved at once), the
  collection mode, the list of packs, each pack's look with a live preview
  and **Try opening** (a pretend opening that unlocks nothing), its
  contents with search, filters, rarity weights and the chance of each card
  per pull, and the **Unlocked by default** list with a warning for locked
  cards that are in no pack.
- **Game setup, Rules, Deck building** has the same switch; both read and
  write `rules.packs.enabled`.
- **Pack test** (its own tab, and **Test as a player** on the Card packs
  tab): the Player's Packs screen (`packs/PacksScreen.tsx`, shared with the
  Player) on a pretend collection. It starts from the cards unlocked by
  default, lists every pack, and opens them with the engine
  (`packs::test_open`, the same `packs::open_into` that `Library::open_packs`
  uses), so odds, duplicates, copies mode and "New!" match the published
  game. The screen keeps the collection (in local storage, by project id, so
  it survives switching tabs) and sends it with each command; nothing is
  written to the project. **Start over** forgets it. Commands:
  `test_pack_status { collection }`, `test_open_packs { collection, packId, count }`,
  where `collection` is `{ "cards": { "<card id>": 2 }, "packsOpened": 3 }`.

## Tests

- `crates/cardforge-core/tests/packs.rs`: saving and validation, rarity
  weights and duplicates, deck problems in both modes, and a published game:
  locked premade decks, opening packs until everything is unlocked, refusing
  locked decks at match start, and the collection surviving an update.
- `ui/src/packs.test.tsx`: the tab, the shared switch, building and saving a
  pack, drag-to-open in the preview, odds.
- `ui/src/packTest.test.tsx`: the Pack test tab, opening packs into the
  test collection and carrying it from pack to pack and across visits, Start
  over, and nothing saved to the rules.
- `e2e/specs/pack-test.e2e.js`: the Pack test in the real app with engine
  openings.
- `crates/cardforge-core/tests/packs.rs` also covers `test_status` and
  `test_open`.
- `ui/src/playerPacks.test.tsx`: the Player's Packs screen, drag-to-open,
  "New!", the deck editor limited to unlocked cards and owned copies, and
  earned packs (count shown, opening limited to it).
- `crates/cardforge-core/tests/packs.rs` `packs_can_be_earned_by_playing`:
  starting packs, refusing to open more, nothing for an unfinished match or an
  instant concede, a win and a loss, and paying a match only once.
