# Runs

A run is a line of fights a player wins with a deck that grows on the way: one
loss ends it. Runs are made in the studio's **Campaigns** page and stored in
`rules.campaigns.runs` (`crates/cardforge-core/src/setup/runs.rs`, up to 20).
`crates/cardforge-core/src/run.rs` plays them, for the studio's Test tab and
for Homebrew Player. A game without any is saved as before and shows nothing
new.

| Field | What |
| --- | --- |
| `name`, `description`, `imageAssetId` | For the list of runs |
| `screen` | What lies behind it: a front-end screen (see [front-end.md](front-end.md)). Missing: a plain one |
| `starters` | Decks to start with; the player picks one |
| `fights` | Wins it takes to finish (1 to 50) |
| `foes` | Who can turn up: `deck`, and `opponent` (a creator-made one) or `easy`, `name`, the fights `from` and `to`, `boss` |
| `first` | Who begins; missing: the game's rules decide |
| `cards`, `cardOffers` | Cards that can be offered after a win (`weight`, `from` how many wins), and how many to choose from (0: none) |
| `upgrades`, `upgradeOffers` | The same for upgrades (below) |
| `canRemove`, `minCards` | The player may remove a card instead, down to this many cards |
| `carry` | A resource that carries over (below) |
| `prizes` | `wins` and `rewards` (see [rewards.md](rewards.md)). When the run ends the player gets every prize they have enough wins for |

## Fights

Each fight draws one opponent among those that can turn up in it. While a boss
can, only bosses are drawn. Nobody comes twice until everyone who can turn up
has come. The opponent and its match are fixed as soon as the fight is next, so
leaving cannot change either; a drawn match is fought again with new cards.

## Offers

After a win (except the last) the player takes one card, one upgrade, removes a
card, or takes nothing. What is offered is drawn once and stored. The game's
deck rules do not apply: the deck is the run's own.

In a game with a second deck, the starter and every opponent bring the
secondary deck theirs is paired with. It stays the same through the run.

## Starting boards

An opponent's `scenario` names a saved scenario whose board its fight starts
from. The decks stay the run's and the opponent's own. The resource that goes
on from fight to fight and the upgrades count on top of the board.

## Upgrades

An upgrade has a `name`, `text` and `iconAssetId`, and any of:

- `bonus`: extra resources, element pools and cards, at the start and each turn,
  as in a computer opponent's head start.
- `cardId`: a card that lies beside the table all match long. Its triggered,
  ongoing and usable abilities work from there without being played. It cannot
  be moved, attacked or paid for.

`limit` is how often one run can have it (1 if missing). A match with upgrades
has one more zone, **Upgrades**, which both players see; other matches are
unchanged, and so are old match records.

Tick **Never found elsewhere** to put an upgrade's card in
`campaigns.onlyCards`: it is then never in packs, never crafted, and left out
of the player's collection.

## What carries over

`carry.resource` starts each fight where the last one ended. `afterWin` gives
back that percentage of what is missing; `restEvery` fights a rest stop gives
back `rest` percent more. Whoever wins goes on with at least 1.

## Where it is kept

Homebrew Player keeps `runs/<game id>.json`: the run being played, the last
results and the most fights won in each run, by card key, so an update to the
game keeps it. One run is played at a time. If an update removes the run being
played, it is dropped; cards that are gone leave its deck.
