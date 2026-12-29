# Rewards: currencies, looks, achievements and quests

What a published game gives its players to reach for. Everything here is
optional and off until a game uses it: a project that does not is saved
exactly as before. It all works offline.

Set up on the **Rewards** screen (`ui/src/routes/Rewards.tsx`), stored in the
game rules as `rules.progression` (`crates/cardforge-core/src/setup/goals.rs`),
and published with the game.

| Part | What it holds |
| --- | --- |
| `currencies` | Up to 20 currencies next to the shop's: name, icon, a picture (`iconAssetId`, shown by the Realms front end; the icon stays for places that are only text), what a new player starts with, and what matches earn (as in the shop) |
| `looks` | Up to 300 looks: `avatar`, `outline`, `deckBox`, `sleeve`, `cardBack`, `playmat` or `table` (one of the front end's table looks). Each is `free`, has a `price`, or is only given as a reward |
| `deckStyles` | Premade deck id to the `box`, `sleeve`, `back` and `mat` it wears |
| `achievements` | Goals a player reaches once |
| `tournaments` | See [tournaments.md](tournaments.md) |
| `quests` | `enabled`, `perDay`, `perWeek`, and the `daily` and `weekly` goals they are picked from |

A currency id of `""` always means the shop's currency, which exists only when
card packs and the shop are on. Packs (`priceCurrency`) and decks for sale
(`currency`) can be priced in any of them.


**Event currencies**: with `dates` (as on shop items), matches pay a currency
only on those days. With `expires` too, nothing is left after the last day,
rewards of it give nothing outside the event, and an event that begins after
the last one ended starts anew. Making a running event longer keeps what players
have. The amount's event is kept in the player's collection file
(`progress.events`). `converts` turns what is left into another currency instead.
Both are usually set by an event: see [events.md](events.md), which also covers
login gifts and reward tracks.

## Rewards

`Reward` is one thing given: a currency, pack points, card packs, a card, a title, a
look, a `deck` or an `unlockPack`. Achievements, quests, prizes, campaign stops, daily
gifts, reward tracks, [bonus codes and Unlock Packs](events.md#bonus-codes) all
take the same list, and shops sell the same things.

A deck that is a reward anywhere is hidden from players until they get it. It
travels with the published game even when it was not picked as a premade deck.
Its name and cover card are written into the reward when the rules are saved, so
the game can show it to players who don't have it.

## Goals

| Kind | Counts |
| --- | --- |
| `win`, `play`, `streak` | Matches won, finished, or won in a row |
| `playCards` | Cards played that fit `cards` |
| `damage` | Damage done to other players |
| `openPacks`, `craft` | Packs opened, cards crafted |
| `collect` | Different cards owned that fit `cards`; 0 means every one |

Match goals can count only some matches: `deck` (every card of the player's
deck must fit), `opponentId`, `computerOnly`, `maxTurns`, and `oneMatch` for
goals that must be done in a single match. `cards` and `deck` list elements,
card types, rarities, sets or cards; each list that is not empty must match.
For `deck`, all of a card's elements must be in the list, so a Water and Fire
card is not "only Water".

A `secret` achievement shows as a count until it is reached.

Rewards are currency, pack points, packs to open at no cost, cards, a title or
a look, up to ten for one goal. They are given at once, without a button to
press, and the player is told in the corner of the screen.

## Quests

The day and the week (from Monday) follow the player's own clock. Each new day
picks `perDay` quests from the daily list, spread so that they do not repeat
until the list has been round. Setting the clock back brings no new quests; a
board dated more than 31 days ahead is taken as a clock that was wrong and
starts over.

## Looks at the table

A player's deck keeps its style in `decks/<game>.json`; a copy of a premade
deck starts with the creator's. The style is copied into the match seat
(`Seat.style`) and sent to every viewer as `PlayerView.style`. It has no effect
on the rules and shows nothing hidden.

- The sleeve's color is an edge around the deck's cards, front and back.
- The back shown is the card back look's picture, else the sleeve's picture,
  else the game's own back.
- The deck box stands next to the player's name, and the playmat lies under
  their half.

An avatar look joins the avatars of the profile, a title the titles, and a
table look appears under Table design only once it is owned.

## Outlines around avatars

An `outline` look is drawn over the edge of the player's avatar wherever it
shows: the profile, the badge or top bar, their portrait at the table and
tournaments. `outline` says how: `shape` (`metal`, `solid`, `double`, `beads`,
`rope`, `rays`, `flames`, `laurel` or `gems`), `color2` next to the look's own
`color`, `width` (2 to 16 percent of the avatar), `glow` and `motion` (`none`,
`spin` or `pulse`). What is missing is standard. With a picture (`assetId`),
that picture is laid over the avatar instead, `scale` percent of its size (100
to 200). `ui/src/progression/outlineArt.tsx` draws them all. The player's
choice is `outlineId` in their profile, a look id; the core refuses one they do
not have. Movement stops when the player turns animations off.

## What a player has

`collections/<game id>.json` has a `progress` part: currencies, looks, titles,
packs to open, the state of each achievement, the quest board and news not yet
shown. It is one file with the collection, so a reward and what earned it are
saved together. Goals, looks and currencies are kept by id, so they survive
updates and renames. A match counts once, by its seed.

Player commands: `player_progress`, `take_progress_news`, `buy_look`,
`set_deck_style`. Homebrew's **As a player** preview uses `sample_progress`.

## Tests

- `crates/cardforge-core/tests/goals.rs` and the tests in `src/progress.rs`
- `ui/src/goals.test.tsx`
- `e2e/specs/rewards.e2e.js` (setting it up, and the look of a deck in Game
  Studio) and `e2e/specs/player/player.e2e.js` (earning, buying and wearing)
