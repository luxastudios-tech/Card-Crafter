# Card packs

Card packs are optional. When a game turns them on, players of the
published game start with some cards, open packs to unlock the rest, and
build decks only from cards they have. Homebrew itself (the Deck Builder,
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
    "pointCost": 2,                // pack points per pack; missing: 1; null: not for points
    "price": 40,                   // price in the shop's currency; missing: not sold there
    "dates": { "from": "2026-12-24", "until": "2026-12-31" },  // can be got only then; missing: always
    "campaignOnly": true,          // found only in campaigns and runs; missing: everywhere
    "look": { "color": "#c92a2a", "color2": "#f08c00", "textColor": "#ffffff",
              "imageAssetId": "<asset id>", "imageFit": "window", "tagline": "Booster", "foil": true,
              "effects": true,                       // missing: on
              "specialRarities": ["<rarity id>"] }   // a big reveal for these
  }],
  "earning": {                     // pack points; missing: packs are opened freely
    "enabled": true,
    "startingPacks": 3,            // 0 to 10000, given the first time the Packs screen opens
    "perWin": 1,                   // 0 to 10000, for a match Player 1 wins
    "perLoss": 0,                  // 0 to 10000, for a finished match Player 1 does not win
    "perMatch": 0,                 // 0 to 10000, for every finished match, on top
    "minTurns": 3,                 // 0 to 1000: the turn a match must reach to earn anything
    "name": "Tokens", "icon": "T"  // optional: what players see the points called
  },
  "shop": {                        // missing: no shop
    "enabled": true,
    "currency": { "name": "Gold", "icon": "🪙", "starting": 0,
                  "perWin": 100, "perLoss": 0, "perMatch": 0, "minTurns": 3 },  // amounts 0 to 1000000
    "decks": [{ "deckId": "<deck id>", "price": 500 }]  // premade decks for sale, up to 100
  }
}
```

A pack is filled in one of three ways: its own `cards`, every card of a set
(`setId`), or every card that fits a `filter` (see below). `setId` and
`filter` cannot be used together, and either one makes `cards` ignored.

The pack picture is an asset reference (it blocks deleting the asset and is
copied into published games); rarity weights are soft references. Card ids
that no longer exist are ignored.

Sealed and draft events are made from the same packs; see
[limited.md](limited.md).

## Packs by filter

```jsonc
"filter": {                        // on a pack; every part is optional
  "elementIds": ["<element id>"],
  "onlyElements": true,            // all of the card's elements must be listed
  "tags": ["Dragon"],              // by name, ignoring case: tag and choice fields
  "cardTypeIds": ["<card type id>"],
  "rarityIds": ["<rarity id>"],
  "keywordIds": ["<keyword id>"],  // keyword fields, {Name} in text, and the type's own
  "setIds": ["<set id>"],
  "minCost": 2, "maxCost": 4,      // total cost; an X counts as nothing
  "exclude": ["<card id>"]         // left out by hand
}
```

- Every list that is not empty needs a match, by any of its entries. An empty
  filter (`{}`) fits every card. Cards of a type without a cost field never fit
  once a cost is set.
- The filter is worked out each time (`packs::pool_ids`), so cards made or
  changed later join or leave the pack by themselves. Cards found only in
  campaigns never come out, as with every pack.
- Elements, card types, rarities, keywords and sets in a filter are hard
  references: they cannot be deleted while a pack uses them, because a filter
  that lost its only element would hold every card. Tags are names, not items.
- Code: `setup/pack_filter.rs` (`PackFilter::fits`), and the same rules for
  the studio's lists and odds in `ui/src/packs/filter.ts`.
- Older versions of the app refuse rules with a `filter`; packs without one
  are saved exactly as before.

## Pack generator

**Card packs → Generate packs…** (`/packs/generate`) turns a few choices into
1 to 12 packs to review. It lives in the interface only
(`ui/src/packs/generate.ts`, pure and testable with seeded numbers): it makes
ordinary `CardPack`s and saves the kept ones with `save_rules`, after reading
the stored rules again. Nothing marks a pack as generated.

- **Themes.** Every element, tag, card type, keyword and set the allowed cards
  have is a theme. With mixing on, two themes of different kinds are combined
  when some but not all of their cards overlap, and two elements can share a
  pack. The kinds of pack take turns, and themes not used yet go first.
- A pack needs the chosen fewest cards, and at least as many as it gives when
  it holds no duplicates. No idea holds the same cards as another idea or as a
  pack the game already has, so fewer packs than asked for can come out; the
  screen says so.
- **Odds.** Weights follow the order of the game's rarities: 100, 35, 12…
  (rare cards are rare), 100, 60, 36… (often), or all the same. A promise is a
  guarantee of one card above the first rarity in every pack.
- **Look.** Colors come from the element, tag, type or set; the picture from
  one of the pack's rarest cards that has one.
- With **Add matching cards I make later** off, the pack gets a fixed list of
  `cards` instead of a `filter`.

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
  print -> copies, where the print of a plain foil is its kind id; see
  [Versions](cards.md#versions)); the pack test keeps them in its pretend
  collection.
- **Versions.** `packs::roll_versions` rolls each pulled card against the
  `packChance` of its versions, on a third stream of the seed, so it changes
  neither the cards nor the foils. `PulledCard.version` names the version.
- **Decks and the table.** A deck says how many copies of a card are which
  print (`prints`: card -> print -> copies). A player's own deck chooses by
  itself, one of each owned foil and version first, until the player chooses
  (`Library::set_deck_prints`, command `set_deck_prints { id, cardId,
  prints }`, `null` for automatic again), and never shows more than they own.
  Older decks with one foil per card (`foils`) are read as that choice.
  Premade decks keep the publisher's prints, and buying one gives them. In a
  match each copy keeps its own print (see [engine.md](engine.md)).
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
of 0 never comes out, except through a guarantee (below). The Player opens with a fresh random seed.

## Guaranteed pulls

```jsonc
"guarantees": [{                   // on a pack; missing: none. Up to 10
  "id": "g1",
  "rarityIds": ["<rarity id>"],    // any of these counts
  "count": 1,                      // cards promised, up to cardsPerPack
  "every": 10                      // 1: every pack; more: one pack in every so many (up to 1000)
}]
```

- A pack is pulled first as if it had no guarantees. Each guarantee that is
  due and did not come true then swaps in cards of its rarities, by their
  weights (evenly when they all weigh 0), using its own stream of the seed.
  Cards that keep an earlier guarantee are never swapped out for a later one.
- "Every N packs" counts the packs of that kind opened since the guarantee
  last came true, luck included, so a player never waits longer than N. The
  Player keeps the counts in the collection file (`guarantees`: pack id ->
  guarantee id -> packs), and the pack test in its pretend collection.
- `PackStatus.guarantees` says how soon each comes true; players see it under
  the pack.
- Sealed and draft packs keep "every pack" guarantees only.
- Rarities are soft references: deleting a rarity removes it from guarantees,
  and a guarantee left without rarities is dropped.

## Crafting

```jsonc
"crafting": {                      // on `packs`; missing: no crafting
  "enabled": true,
  "name": "Dust", "icon": "✦",
  "anyCopy": false,                // true: copies the player still needs can be broken down too
  "foilPercent": 400,              // what a foil or a card version gives, against a normal copy
  "rarities": { "<rarity id>": { "gives": 100, "costs": 400 } },  // a missing amount: not possible
  "other": { "gives": 5, "costs": 40 }   // cards without a rarity, and rarities not listed
}
```

- **Spare copies** are the ones beyond what the player keeps: 1 where a pull
  unlocks the card, the most a deck may hold where copies count, 0 for cards
  everyone starts with.
- **Making** a card costs its amount and gives one normal copy, only while the
  player can use another.
- **Break down all spares** never touches foils or copies a deck can use. A
  foil goes only when the player picks it; a deck that showed it shows the
  normal card again.
- Saving refuses amounts where breaking a card down gives more than making it
  costs.
- Code: `crafting.rs`; `Library::craft` and `packs::test_craft` run the same
  `CraftAction`. Commands: `craft { action }` in the Player,
  `test_craft { collection, action }` in Homebrew. The material is `dust` in
  the collection file.

## Pack points (earning packs)

With `earning.enabled`, players earn **pack points** by playing instead of
opening packs freely, and spend them on packs: each pack costs `pointCost`
points (1 when missing), or cannot be opened with points at all
(`pointCost: null`, shop only; without pack points such a pack is not free
either, as long as the shop is on and it has a price). Older games' "packs to open" are pack points
at 1 point a pack, so nothing needs migrating; while every pack costs 1 and
the points have no name of their own, players still see "packs to open".

- `Library::pack_status` gives a new player `startingPacks` the first time and
  reports `packsToOpen` (the points; `null` when packs are opened freely).
- `Library::open_packs` (and `open_packs_paying` with `PackPayment::Points`)
  refuses to spend more points than the player has, and takes them off.
- `Library::reward_match` pays a finished match: `perWin` when Player 1
  (seat 0) is among the winners, otherwise `perLoss`, plus `perMatch` either
  way, and nothing when the match ended before turn `minTurns` (turns count
  every player's turns). It is keyed by the match seed and remembered (the
  last 200), so a match pays once, also after a restart (same seed) or a
  resume. An unfinished match, or a game with neither pack points nor a
  shop, gives `None`.

## The shop

With `shop.enabled` (and card packs on), the published game has a
**currency** players earn the same way (`currency.perWin`, `perLoss`,
`perMatch`, from turn `minTurns`; `starting` for a new player) and spend:

- **Packs** with a `price`: `open_pack { packId, count, pay: "currency" }`
  (`Library::open_packs_paying` with `PackPayment::Currency`) pays the price
  times the count, then opens them like any other pack. A pack can be sold
  for points, for money, or both; the studio warns about a pack players can
  never get.
- **Premade decks** in `shop.decks`: hidden from the player's deck list until
  bought. `buy_deck { deckId }` (`Library::buy_deck`) takes the price, adds
  the deck's cards to the collection (each copy counts, so in copies mode
  the player owns enough to play it; the leader too), and from then on the
  deck shows among the premade decks. Purchases are kept by deck name in
  `collections/<game id>.json` (`currency`, `boughtDecks`), because an
  installed game's deck ids change with each install.
- `PackStatus` reports `currency`, `boughtDecks` (deck ids) and `shopDecks`
  (name, description, price, card count, a cover card, bought or not);
  `MatchReward` reports `currency` and `currencyTotal`.
- Publishing refuses a shop deck that is not among the premade decks being
  published (a deck deleted since it was listed is skipped); installing
  points the shop at the installed decks (`PublishedDeck.id` carries the
  publisher's deck id for this).
- The pack test in the studio does not simulate the shop. It does simulate
  crafting and guarantees.

## Pack carousel and deck opening

**Spin through packs** on the Packs screen opens a full-screen carousel of
the game's packs: the one in front is large, two on each side lean away, and
the arrows, the left and right keys, the mouse wheel or a click on a side
pack spin it. "Only packs I can open now" (on when any can be opened) hides
packs the player cannot pay for. The open and buy buttons under the front
pack are the same as on the screen, and opening plays over the carousel.

Buying a deck opens it on screen: a wobbling deck box with the deck's cover
card; clicking it fans the deck's cards out face down, and they turn over
one by one (a click turns the rest), with "New" on cards the player did not
have. Done is offered once every card is face up. Reduced motion skips the
box and the turning.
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

## Homebrew Player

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

Commands: `pack_status`, `open_pack { packId, count?, pay? }` (count 1 to 5, default 1; pay `"points"`, the default, or `"currency"`), `buy_deck { deckId }`, `table_match_reward`, `set_deck_prints { id, cardId, prints }`.

## In Homebrew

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
- `crates/cardforge-core/tests/progression.rs` and
  `ui/src/progression.test.tsx`: guarantees, crafting and statistics.
- `crates/cardforge-core/tests/pack_filters.rs`: what a filter picks, its
  checks, and a published game opening a filtered pack.
- `ui/src/packGenerator.test.tsx`: the filter in the studio, and the generator.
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
