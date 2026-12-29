# Homebrew Player and standalone games

Homebrew Player is a second, small program that plays games published from
Homebrew ([publishing.md](publishing.md)). It is built from the same core
engine and the same card and table renderer as Homebrew, so a game plays
exactly as it did in Game Studio. It cannot open, create or change projects.

```
React UI, player.html  (ui/src/player/, shares routes/GameTable.tsx and the card renderer)
      │  invoke(...)   same command names as Homebrew for cards, decks and the table
      ▼
Tauri shell            (crates/cardforge-player)   commands.rs, protocol.rs, state.rs
      ▼
cardforge-core         player::Library, publish, engine
```

## Screens

- **Your games**: the library. "Open a game file…" checks a `.cfgame` and
  shows who published it, then offers Install, Update, or says why it is
  refused. Remove takes a game out of the library and keeps the player's
  decks for it.
- **A game with a front end** (see [front-end.md](front-end.md)): opens on
  the creator's start screen; its buttons lead to the screens below, plus
  Collection, Profile and Settings, all in the game's theme. With the Realms
  front end the Player's own things reach the screens through
  `ui/src/player/hubDriver.tsx`.
- **Decks of opponents**: an opponent that always plays a deck brings it in the
  installed game, also when that deck is not one of the premade ones. Decks get new ids when a
  game is published, and the opponents' decks are renamed with them. `rival_decks` lists
  those only opponents have: players can see and fight them, not play or copy them.
- **A game**: Play (the hotseat table with the hand-over screen, or against
  the computer at Easy or Normal, see [ai.md](ai.md); developer
  testing is not available) and Decks (premade decks, read-only, and, when
  the game allows it, the player's own decks with a search-and-count
  editor and the game's deck rules; any deck exports to a `.cfdeck` file,
  files import as the player's own decks, and Print sheets saves its cards
  at real size for printing, see [decks.md](decks.md)), and, for games with card packs, Open
  packs (see [card-packs.md](card-packs.md)), and, for games with sealed or
  draft events, Sealed & draft (see [limited.md](limited.md)), and, for games with
  tutorials or puzzles, Tutorial and Puzzles, and, for games that keep them, Replays.

- **Statistics**: the player's record in the game (below). A designed front
  end shows it where the creator adds a Statistics button.

- **Achievements** and **Looks**: goals, quests, and the looks a player has or
  can get, in games that have them (see [rewards.md](rewards.md)).

- **Events**: what is on now, login gifts, reward tracks, bonus codes and Unlock
  Packs, in games that have them (see [events.md](events.md)). The day's gift is offered when the game opens.

- **Tournaments**: brackets and leagues against computer rivals, in games that
  have them (see [tournaments.md](tournaments.md)).

- **Campaigns**: maps of battles, conversations, shops and choices, in games
  that have them (see [campaigns.md](campaigns.md)).

- **Collection**: binders to flip through, one for each set, in games that
  have them (see [front-end.md](front-end.md)); games with card packs show
  them under Open packs.

- **Runs**: fights in a row with a deck that grows on the way, in games that
  have them (see [runs.md](runs.md)).

- **What's new**: what the last updates added and changed (below).

## Statistics

`Library::match_ended` runs after every table command, the computer's moves
included. When a match is over it pays the reward and records the match once,
by its seed, for Player 1 (seat 0): won, lost or drawn, who went first, turns,
damage dealt, the deck, the opponent and the cards played. `stats.rs` works
the facts out from the match itself. Streaks count wins in a row; a draw ends
one. The deck is found by comparing the match's cards with the player's decks,
and a computer opponent the creator made is counted by name. Cards are kept by
card key, so the record survives updates. Commands: `player_stats`,
`clear_player_stats`.

## What's new after an update

When an update is installed, `whats_new.rs` compares the cards of the version
that was installed with the new one, by card key: added, removed, and which
fields, cost, stats, words or abilities changed. The result is kept with the
creator's notes for every version in between, newest first, up to 20 updates.
It is shown once by itself after the update (`unseen`) and stays in the
section. A first install shows nothing. A creator can publish without the card
list (`whatsNew.hideCards` in the manifest); then only the notes are kept, and
nothing about the cards is stored. Commands: `game_changes`,
`game_changes_seen`.

## Data folder

The Player keeps its own folder, separate from Homebrew's and from the
program:

| OS | Folder |
| --- | --- |
| Windows | `%APPDATA%\com.cardforge.player\` (logs in `%LOCALAPPDATA%\com.cardforge.player\logs\`) |
| Linux | `~/.local/share/com.cardforge.player/` |

```
games/<game id>/installed.json   what is installed: name, version, publisher key, package hash
games/<game id>/game.cfgame      the installed file, unchanged
games/<game id>/cover.<ext>      its cover, if any
games/<game id>/project/         the game installed as a project (engine and renderer read it)
decks/<game id>.json             the player's own decks, by card key
collections/<game id>.json       cards pulled from card packs, by card key (see card-packs.md), and rewards (see rewards.md)
stats/<game id>.json             the player's record: matches, streaks, decks, opponents, cards played
tournaments/<game id>.json       the tournament being played and past results (see tournaments.md)
campaigns/<game id>.json         how far the player is in each campaign, by stop and card key (see campaigns.md)
runs/<game id>.json              the run being played, past runs and the most fights won in each, by card key (see runs.md)
changes/<game id>.json           what the last updates changed, by card key
limited/<game id>.json           the current sealed or draft event, by card key (see limited.md)
puzzles/<game id>.json           the puzzles the player solved, by their published key
tutorials/<game id>.json         whether the tutorial was offered, and which ones the player finished, by published key
replays/<game id>/               the last 20 matches and the ones the player keeps, as `.cfreplay` content with a favorite mark
agreements/                      what the player agreed to, signed (see terms.md)
purchases/<game id>.json         receipts for what the player bought, and when the store was last asked (see purchases.md)
computer.json                    a random secret that this computer's names in stores are made from
plugins/                         the purchases addon, brought by a game that sells something
live/<game id>.json              live updates: the player's answer, the last file, news already read (see live-updates.md)
profile.json                     the player's name, and per game their avatar, its outline, title and favorite card (see front-end.md)
```

`CARDFORGE_PLAYER_DATA_ROOT` points everything at another folder (used by
tests).

## Installing and updating

`player::Library::check` reads the file with every check of the `.cfgame`
reader, then decides:

| Situation | Action |
| --- | --- |
| Game not in the library | Install |
| Same game, same publisher key, newer version | Update from the installed version |
| Same game, same package hash | Already installed |
| Different publisher key | Refused: only the original publisher can update a game |
| Same or older version | Refused |

An install builds the new game in a staging folder and swaps it in only when
everything succeeded, so a failed install or update leaves the library as it
was. The game's open match is closed first.

A game that carries its creator's web address can fetch its own updates. They
go through the same checks; see [live-updates.md](live-updates.md).

## Players' decks

Players' decks name cards by the stable keys the publisher's Homebrew
recorded, not by database ids, and live outside the game's folder. An
update replaces the game but keeps the decks. A deck card that is no longer
in the new version is reported as missing, and the deck rules decide if
the deck can still be used.

In a game with a second deck, a player's main deck names the secondary deck
built together with it (`secondary` in the file), and every match brings both.
See [decks.md](decks.md#building-a-main-deck-and-its-secondary-deck-together).

## Standalone games

On the Publish screen, **Standalone game** packs a published `.cfgame` into
one zip, `<Game>-<version>-windows.zip`:

```
Five Realms/
  Five Realms.exe                  Homebrew Player, renamed
  demo.five-realms-1.0.0.cfgame    the signed game, unchanged
  builtin/effects/…                Homebrew's official effects
  README.txt
```

A player unpacks it and runs the program. When the Player finds a `.cfgame`
next to itself, it installs it into its library (or updates the installed
copy, with the same rules as above) and opens straight into that game,
without the library screen. The window carries the game's name.

Because decks live in the Player's data folder, a player can delete the
unpacked folder and unpack a newer version without losing them, and a newer
zip from someone else's key is refused.

Where Homebrew finds the Player to pack: `CARDFORGE_PLAYER_EXE`, then the
copy installed with Homebrew (`player\cardforge-player.exe` in the install
folder), then next to Homebrew itself (a development build). The packed
program is the Player for the system Homebrew runs on, so Homebrew on
Windows makes Windows zips.

`publish::standalone::pack` checks the game first and writes to a temporary
file, so a damaged game or a missing Player never leaves a zip behind.

## Building

| Command | What it does |
| --- | --- |
| `npm run dev:player` | The Player with hot reload |
| `npm run build:player` | Release Player at `target/release/cardforge-player(.exe)` |
| `npm run build:installer` | Release Player, then the Homebrew installer with the Player inside |
| `cargo run -p cardforge-core --example publish_demo -- <folder> [version] [key folder] [--rewards] [--pack <player>]` | Publishes the demo game (fixed id `demo.five-realms`, key kept in the key folder) and optionally packs a standalone zip; `--rewards` adds a currency, looks, an achievement, quests, tournaments and a changed card |
| `cargo run -p cardforge-core --example agree_for_check -- <profile data folder> <game.cfgame>` | Writes the agreements an automated check needs into its own Player profile; the Player itself has no way around the terms |

Build the Player with the Tauri CLI (`tauri build`), not plain `cargo
build`: a plain cargo build loads the UI from the dev server and shows a
blank window when run on its own.

## Tests

- `crates/cardforge-core/tests/player.rs`: install, update, publisher
  check, damaged files, players' decks across updates, premade decks
  read-only, the standalone zip (contents, unpacking, install) and refusals.
- `ui/src/player.test.tsx`: library, install prompt, refusal, removal, and
  opening straight into a bundled game.
- `e2e/specs/player/player.e2e.js` (`npm run test:player` in `e2e/`): the
  real Player as a standalone export: opens into its game, plays a hotseat
  match with the other hand hidden, builds a deck, and takes an update only
  from the same publisher while keeping the deck, then earns a reward and
  dresses the deck.
- `scripts/windows-standalone-check.ps1` (CI, Windows): unpacks and runs a
  standalone zip built with the release Player, updates it from a newer zip
  while keeping a deck, and refuses a zip signed by another key.
