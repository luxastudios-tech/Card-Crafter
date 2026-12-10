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
  }]
}
```

The pack picture is an asset reference (it blocks deleting the asset and is
copied into published games); rarity weights are soft references. Card ids
that no longer exist are ignored.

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

Commands: `pack_status`, `open_pack { packId, count? }` (count 1 to 5, default 1).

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
  "New!", and the deck editor limited to unlocked cards and owned copies.
