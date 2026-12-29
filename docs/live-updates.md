# Live updates

A published game can look at a web address of its creator for a new version,
news, and events or shop items that were switched on or off. The creator's
steps are in the [user guide](user-guide.md#live-updates); this page is how it
works.

Homebrew has no server for this. Each creator uploads plain files to a web
site of their own, and only games published with an address ever look.

## The parts

| Part | Where |
| --- | --- |
| The live file, its signature, the upload folder, what a player's copy accepts | `crates/cardforge-core/src/updates.rs` (never goes online) |
| Fetching from a web address | `crates/cardforge-web`, the only crate that does |
| The creator's screen | `crates/cardforge-app/src/updates.rs`, `ui/src/routes/LiveUpdates.tsx` |
| Asking, connecting, updating and news in the game | `crates/cardforge-player/src/updates.rs`, `ui/src/player/LiveUpdates.tsx` |

## The address

The address is in the signed manifest of a published game
(`live: {"address": …}`), so nobody but the publisher can point a game
elsewhere. It must be `https`; plain `http` works only for this computer and
only in debug builds. A game published without an address, or before live
updates existed, never looks anywhere.

## The files

**Make the update files** writes `exports/live-updates/` in the project, with
`HOW TO UPLOAD.txt` beside the folder to upload:

```
upload-this-folder/
  homebrew-live.json       the live file
  index.html               a page for people who open the address
  …                        the published game, cut into files of 8 MiB
```

The pieces are that small because free hosts limit the size of a file. The
settings behind it (address, news, switches, checks) are in
`<project>/live-updates.json`.

`homebrew-live.json` is an envelope: the content as text, and an Ed25519
signature over it by the publisher key that signs the game. The content holds:

| Field | Meaning |
| --- | --- |
| `gameId` | The game it is for |
| `sequence` | Goes up with every file made; an older one is refused |
| `release` | Version, package hash, size, lowest Homebrew Player version, what's new, and the hash of each piece |
| `news` | Up to 20 entries |
| `switches` | Per event, shop item, card pack or deck for sale (by name): off, or on between two days. Per look with a price of its own: off |
| `checks` | Look when the game opens, look again before online matches and in shops, need the newest version online |

Switched off, `news`, `switches` and `checks` are left out, so the copies
players have stop waiting for the address and show the game as it was
published. That takes one last upload. A version published meanwhile has no
address and is still offered in that file.

When the creator chose the folder of their site on this computer, the files
are copied there too. Only Homebrew's own files in it are replaced or removed,
and an `index.html` of the creator's own is kept. The choice is in
`config.json` (`liveSites`), because it differs on every computer.

A copy of the game ignores a file that is unsigned, signed by another key, for
another game, changed on the way, or older than the last one it took.
The pieces are checked one by one, and the whole package goes through the same
checks as a file opened by hand (see [player.md](player.md#installing-and-updating)).

## When a game looks

- The player is asked once, before the first look, and can change the answer
  in the game's settings or in the library.
- **When the game opens**, it shows "Connecting to server…" for a few seconds
  and offers a new version. "Play without connecting" goes straight on. The
  screen follows the game's theme, and creators can design it: see
  [The loading screen](front-end.md#the-loading-screen).
- **Before an online match and when a shop opens**, it looks again, unless it
  did less than 20 seconds ago. Before an online match it also checks that the
  installed copy is still the one the publisher signed.
- An address that does not answer never keeps anyone from playing.

Nothing about the player or the game is sent. The web host sees the player's
internet address, as with any web site.

## Switches

A switch changes only when something is there or for sale, never cards or rules,
so players with different switches can still play each other. The rules as
published are kept in the installed game (`rules-as-published.json`), and the
switches are applied to those each time. A look that a switched shop item sells
loses its own price as well, or the shop would go on selling it. When the
switches change while the game is open, it offers to show them. Homebrew
Players from before December 29, 2026 ignore switches of packs, decks and looks. The player's answer, the last file and
which news were read are in `live/<game id>.json` in the Player's data folder.

## What it cannot do

The address holds files, not a program. It can say what is newest, and the
game can tell whether its own copy is whole. It cannot check what a player owns:
collections and coins are still kept on the player's computer.

## Tests

`crates/cardforge-core/tests/updates.rs`, `crates/cardforge-web/tests/web.rs`,
`ui/src/liveUpdates.test.tsx`, `ui/src/playerUpdates.test.tsx`, and in the real
programs `e2e/specs/live-updates.e2e.js` and
`e2e/specs/player/updates.e2e.js`, both against a web server on this computer.
