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

## How one is run

`crates/cardforge-core/src/campaign.rs` runs it; the screens only show it. The
studio's **Test** tab uses the same code with a journey that is kept only on the
screen, where any stop can be entered and everything can be paid.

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

Player commands: `campaigns`, `campaign_step`, `start_campaign_match`,
`single_shop`. Studio commands: `test_campaign`, `test_campaign_battle`,
`test_campaign_fought`.

Publishing includes the decks battles need, and refuses a game with a campaign
that cannot work (a battle without a deck, a shop stop without a shop, a stop
nobody can reach).

## Tests

- `crates/cardforge-core/tests/campaigns.rs`
- `ui/src/campaigns.test.tsx`
- `e2e/specs/campaigns.e2e.js` (making and testing one) and
  `e2e/specs/player/player.e2e.js` (playing one)
