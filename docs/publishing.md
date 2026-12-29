# Publishing games

Publishing turns a project into a signed, read-only `.cfgame` file that
Homebrew Player opens without any editor. The author keeps editing the
original project and publishes again for a new version. Core module:
`cardforge-core::publish`. Screen: **Publish** in the sidebar.

## The publisher key

- An Ed25519 key pair, made the first time the person publishes, stored at
  `<Homebrew config folder>/publisher/key.json`, outside every project.
  All of a person's games share one identity.
- It carries the publisher name shown in published games. The name can be
  changed; the key cannot.
- **Back up key…** writes a `.cfkey` file. The Publish screen warns until a
  backup exists. Losing the key means no more updates to those games under
  the same identity.
- **Restore from a backup…** puts a key back on a new computer. It is refused
  while a different key is in use, so a working identity is never replaced.
- The key is never replaced by accident: making a key when one exists is
  refused, and a damaged key file is an error, not a reason to make a new one.

## What a `.cfgame` holds

A zip with exactly these files:

| File | What |
|---|---|
| `game.json` | Manifest: game id, name, version, description, publisher name and public key, publish time, compatibility (minimum Homebrew version, content format, rules engine version, scripting API), deck mode, cover path, the notes of past versions (`whatsNew`), and the SHA-256 of every other file |
| `game.sig` | Ed25519 signature of the exact bytes of `game.json` |
| `content/game.cfaddon` | The whole game as a complete `game` addon (rules, every setup item, every card, the published template versions, referenced assets and the custom Lua effects in use), built by the addon exporter with every item copied in, so nothing depends on another addon |
| `content/decks.json` | The premade decks the author picked and the decks battles need, naming cards by their addon keys. `secondary` on a deck is the id of the secondary deck it is paired with, which is always included |
| `content/faces.json` | Per-card layout adjustments (text size, crop, replacement text, hidden parts), by card key, which the addon format does not carry |
| `cover.png/jpg/webp` | Optional cover image |

Draft templates, trashed cards, backups and unused assets are left out.
Players' own decks are saved by the Player, never in the package.

**Package hash**: the SHA-256 of `game.json`. Since `game.json` pins every
other file, two players with the same package hash run identical rules
(used by online play, Phase 8).

## Checks before publishing

Shown live on the Publish screen; any error blocks the publish:

- A name, a version like `1.2.0`, newer than the last published version.
- The project's setup is consistent (no broken references).
- There are cards, and every card is drawn with its template's latest
  published version (a published game always carries the latest version;
  review the update on the card first).
- Premade-only games pick at least one deck, and every picked deck follows
  the deck rules.
- In a game with a second deck, a picked deck without the secondary deck the
  game needs, or whose secondary deck breaks the rules, is a warning.
- Everything the addon exporter checks: rules exist, every custom effect
  can run, every referenced asset exists, no dependency on another addon.
- The cover is a PNG, JPEG or WebP image of at most 20 MB.

The built package is then read back with the same reader the Player uses
before anything is written. An existing file is never overwritten.

## What's new

The Publish screen compares the cards with the last version published from this
project (`published-cards.json` in the project folder, written at each publish)
and lists what is new, changed and gone. The notes written for a version are
added to those of earlier ones (at most 20 versions, 4,000 characters each),
so a player who skips a version still reads them all. The Player works out the
card changes itself when it installs the update (see [player.md](player.md)).

## Opening a published game

`publish::game::read` refuses, with a clear message:

- anything that is not a zip, has files outside the layout, or exceeds the
  size limits;
- a package made by a newer Homebrew (game format, content format, rules
  engine version or minimum app version), checked before anything else;
- a missing or wrong signature, or any file whose hash differs from
  `game.json`: "this game was modified after it was published";
- game content that is not a complete game addon, or whose id or version
  does not match `game.json`.

The game content then goes through every check of the addon reader.

`publish::install_game` installs a verified package into a fresh project
(game content with cards, layout adjustments, premade decks), which is what
Homebrew Player plays. The Player's library, its update rules and
standalone zips are described in [player.md](player.md).

Every computer gives the installed game's items the same ids, worked out from
the game's id and each item's key, so that two computers can play a match with
each other ([online.md](online.md)).

`publish::check_update` decides whether a newer package may replace an
installed game: same game id, same publisher key, and a newer version.

## Terms for players

Every game needs terms of its creator's own, written under **Player terms**.
They are in the signed manifest (`terms`), and players accept them before the
game opens. See [terms.md](terms.md).

## Live updates

A game can carry its creator's web address in the signed manifest (`live`) and
look there for new versions and news. See [live-updates.md](live-updates.md).

## Goods for real money

A game that sells something for real money names its store in the signed
manifest (`store`) and carries the purchases addon as
`plugins/purchases.cfplugin`. See [purchases.md](purchases.md).

## Ids and versions

- The game id looks like `author.game-name`. It can be chosen on the Publish
  screen until the first publish or addon export; after that it is fixed (it
  is the project's addon id), so players' copies update. Custom effects in
  the game must start with the same first part.
- Publishing records the item keys the same way an addon export does, so
  the next version keeps the same keys (premade decks and players' decks
  keep pointing at the same cards).
- `<project>/publish.json` remembers the last choices (name, description,
  decks, deck mode, cover), the last version, its package hash and file.

## Limits

A signature proves who made a file and that it is unchanged. It does not
hide the contents: someone determined can unzip a package and look at card
data and art, or copy it into a new game under their own key. Encrypting the
package would only slow them down, since the key would have to ship inside
the Player.
