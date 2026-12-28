# Campaigns

A campaign is a map of connected stops a player travels through in a published
game. Campaigns are made in the studio's **Campaigns** page and stored in
`rules.campaigns` (`crates/cardforge-core/src/setup/campaigns.rs`). A game
without any is saved as before and shows nothing new.

| Field | What |
| --- | --- |
| `list` | The campaigns (up to 20) |
| `shops` | Shops for single things (up to 60); one with `campaign` is open only at that campaign's shop stops |
| `onlyCards` | Cards found only in campaigns: never in packs, never crafted, and left out of the player's collection until a campaign gives one |
| `runs` | Runs of fights with a growing deck (see [runs.md](runs.md)) |
| `battleDecks` | Filled in when a published game is installed: decks only battles use, which are kept off the list of premade decks |

## A campaign

| Field | What |
| --- | --- |
| `name`, `description`, `imageAssetId` | For the list of campaigns |
| `map` | What lies under the stops: a front-end screen, so background, movement, scenery, images and texts all work (see [front-end.md](front-end.md)) |
| `paths` | Solid, dashed, dotted or hidden lines, their color and width |
| `stops` | Up to 200 |
| `ownDeck` | Players build a deck only for this campaign, from `starterDeck`, `cards` and what they find on the way; `rules` are the deck's size, free cards and copy limits. Missing: players use their own decks |

Every stop has a place, size, color and picture on the map, and:

- `after`: the stops it waits for. One of them is enough, or all with
  `needsAll`. With an `option`, only that answer of a choice opens it.
- `secret`: not on the map until it opens.
- `rewards`: any rewards from [rewards.md](rewards.md), given the first time it
  is done. In a campaign with its own deck a card can stay there (`stays`)
  instead of also joining the collection.
- `screen`: what the player sees there. Missing: a plain screen that borrows the
  map's scenery.

| Stop (`does`) | What it does |
| --- | --- |
| `battle` | A match against a computer opponent and its deck. `playerDeck`: the player has to use this deck. `first`: who begins. `scenario`: a saved scenario whose board it starts from; both sides keep the decks chosen here, and the scenario says whose turn it is. `retry`: what trying again costs after a loss. `everyWin`: what each win pays, in any currencies |
| `conversation` | `lines` with a speaker, a portrait and a side |
| `reward` | Gives its rewards; with `pick` the player chooses so many of them |
| `shop` | Opens one of the `shops`, with the shop's own screen |
| `choice` | Up to six options. The first answer counts |

Screens are made with the front end's blocks plus the campaign's own
(`BlockKind::Campaign`): the conversation, the choices, the rewards, the goods,
the player's money, the stop's name and the button to go on. Front-end buttons
can open a campaign, the list of campaigns, or a shop that belongs to none.

## Shops

A shop (`shops`) is a storefront players scroll through (`ui/src/shop`). The
**Shop** page builds the game's own shops; the Shops tab of **Campaigns** has
all of them.

| Field | What |
| --- | --- |
| `tabs` | Up to 12, each with an id, a `label` and what it `shows`: `packs` or `decks` (all of them, or a list), `items`, or `collection` (what the player has). Missing: one page with the items. A campaign's shop has only `items` tabs |
| `columns` | Things side by side, 2 to 8. Missing: as many as fit |
| `items` | Up to 300 things: any reward, a `price`, a `limit` per player, a `badge` such as "New", the `tab` it stands on, and `dates` it is on sale. An item whose tab is gone stands on the first items tab |
| `featured` | Up to 10 banners at the top that take turns: `banner` (title, text, picture, color), `dates` with a countdown, and a button that buys an `item` or opens a `tab` |
| `daily` | `title`, `slots` a day and `picks` of `{ item, off, only }`: items at a lower price for one day. `only` keeps an item off the shelf |
| `screen` | What lies around it, made in the designer |

**Bundles**: `with` (more rewards) and `decks` (premade decks) on an item come
with it for the same price, and `name` and `imageAssetId` say what it is called.
**Limits**: `limitEvery: "day"` or `"week"` (from Monday) counts `limit` anew.

**Daily deals** (`crates/cardforge-core/src/deals.rs`) are dealt from a list that
is shuffled by the day, so every player gets the same ones without a server, and
every pick has its turn before any comes back. Each can be taken once a day.
`featured` and `daily` are for the game's own shops, not a campaign's.

**Limited time**: `dates: { from, until, yearly }` on an item, a card pack, a deck
for sale or a campaign, set by hand or by an event (see [events.md](events.md)). Days are written `2026-12-31`, both count, and either may be missing.
They are the player's own days, by their own clock, like the daily quests
(`setup/dates.rs`, `ui/src/shop/dates.tsx`), so no server is needed and a player
who changes the clock can get around them. Players see how long is left and
nothing that is over or yet to come; the studio shows everything and says when.
The core refuses a purchase on other days. Packs a player was given stay theirs.

Packs and decks on a tab keep the prices from `rules.packs` (see
[card-packs.md](card-packs.md)), so they cost the same everywhere.

## Card packs in a campaign

A pack with `campaignOnly` is left out of Open packs, shops for the whole game,
goals and tournaments; the core refuses rules that offer one there. Stops,
campaign shops and runs may give it. Packs found in a campaign can be opened
right away on the map: `campaign_open` in the Player, `test_campaign_open` in
the studio, where the pulls are kept in the test journey only.

## Making one

- **Ready-made maps** (`ui/src/campaigns/ready.ts`): The road, Fork in the road,
  The tower and Grand journey, on any scenery. They are filled with the game's
  own decks, AI opponents, currency, packs and cards. Without a currency a
  chest stands where a shop would be.
- **Stops** come off the strip above the map by click or drag, from a
  double-click on an empty place, or by dropping a stop's arrow there. **Card
  pack** is a reward stop with a pack filled in.
- **Still to do** lists what `problemsOf` finds, each with a way to its stop.
- **Tidy up the map** spreads the stops out in the order they open.

## How one is run

`crates/cardforge-core/src/campaign.rs` runs it; the screens only show it. The
studio's **Test** tab uses the same code with a journey that is kept only on the
screen, where any stop can be entered and everything can be paid.

- **A campaign is finished** when an end stop is done and no end stop that can
  still be reached lies further along. A chest or a shop on a side road is an
  end stop too, but does not finish the campaign.
- **Battles** have a fixed seed until they are finished. Leaving one deals the
  same cards again and costs nothing more. A finished match counts only if it
  has that seed, and only once. Trying again after a draw is free.
- **A battle already won** can be fought again and pays `everyWin`, not the
  stop's rewards.
- **Starting over** opens the map again. What a player already got for a stop is
  not given twice, and shop limits go on counting. Only a campaign with its own
  deck starts its shops again too, because its cards are gone.

Player data is in `campaigns/<game id>.json`: stops by id and cards by card key,
so progress survives an update. A stop that an update takes away is forgotten,
and a new one opens by the usual rule.

A battle left "to go on later" goes on from there (`Bench::start_or_go_on`).
Starting another one while a match is not over is refused with `match_waiting`,
and the screen asks before it ends that match. Runs, tournaments, sealed and
draft, puzzles and tutorials start the same way.

Player commands: `campaigns`, `campaign_step`, `campaign_open`, `start_campaign_match`,
`single_shop`. Studio commands: `test_campaign`, `test_campaign_battle`,
`test_campaign_fought`, `test_campaign_open`.

In a game with a second deck, every deck named in a campaign brings the
secondary deck it is paired with: the opponent's, `playerDeck` and
`starterDeck` (as long as the player keeps its leader). The editor says under
each deck choice which one that is, or that it is missing. See
[decks.md](decks.md#building-a-main-deck-and-its-secondary-deck-together).

Publishing includes the decks battles need, and refuses a game with a campaign
that cannot work (a battle without a deck, a shop stop without a shop, a stop
nobody can reach).

## Tests

- `crates/cardforge-core/tests/campaigns.rs`
- `ui/src/campaigns.test.tsx`, `ui/src/ready.test.ts`
- `e2e/specs/campaigns.e2e.js` (making and testing one) and
  `e2e/specs/player/player.e2e.js` (playing one)
