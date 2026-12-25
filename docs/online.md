# Online play

Status: **milestone 2 of 4**. Two copies of Homebrew Player on one network (or
joined by a VPN) can play a match without any server and without internet.
Playing over the internet comes next. The plan is the approved
[Phase 8 plan](https://claude.ai/artifact/VdPfwiD3MreHhw2gM8FAx7).

| Milestone | What | State |
| --- | --- | --- |
| 1 | Messages, host's side, player's side, fair shuffles, the check after the match | Done |
| 2 | Connecting two computers, invite codes, the online screens | Done |
| 3 | Playing over the internet, the wait for a player who dropped out, saving on the host, timers | Next |
| 4 | Match history, watching along; the separate server program is for later | |

## Who runs the match

One of the players' computers, the host's, runs the match. The other players'
apps send commands and draw the views they get back; they never work out
rules. The host's own player goes through the same messages and checks.

```
ClientSession  ── ClientMessage ──►  HostSession ─► engine Game
(one a player) ◄── HostMessage ───   (one a match)
```

Both live in `crates/cardforge-net` and know nothing about connections or
screens: they take in bytes and give back messages. The module `net` connects
them and proves each player's identity (`key`) to the host.

| File | What |
| --- | --- |
| `protocol.rs` | The messages (JSON), their size limits and `PROTOCOL_VERSION` |
| `game.rs` | A game as this computer has it, whether two computers' copies match, and the deck check |
| `fair.rs` | The shuffle nobody can rig, and the match setup everybody works out from it |
| `host.rs` | Seats, promises, commands, views, players dropping out and coming back |
| `client.rs` | What a player's app sends, and what it remembers for the check |
| `verify.rs` | The check after the match |
| `fresh.rs` | When a click on an earlier view still counts |
| `net/identity.rs` | The player's key, made on first use |
| `net/invite.rs` | Invite codes |
| `net/host.rs` | The host's door: lets players in, answers what is played, sends the game's file |
| `net/join.rs` | Lobbies on the network, looking up a code, fetching the game, joining |
| `net/table.rs` | A player's place, as a `Snapshot` for the screen |

The Player's commands are in `crates/cardforge-player/src/online.rs`, its
screens in `ui/src/online`. The match shows at the usual game table: online
play is a third `MatchConnection` (`ui/src/table/connection.ts`).

## Connections

Connections use [iroh](https://docs.rs/iroh): encrypted QUIC, dialed by the
other computer's key instead of its address. Nothing runs before a player
opens the online screen. Relays and lookups on the internet are switched off
in this milestone, so no server is contacted at all.

- **Player key.** An Ed25519 key in `online/player.key` in the Player's data
  folder, made on first use. There is no account. A damaged file is kept as
  `player.key.damaged` and a new key is made.
- **Invite code.** `HB1-` and base32 of the host's key, the lobby's secret, up
  to four addresses of the host, and a checksum. Only private addresses (and
  those of VPNs like Tailscale) go in, so a code does not tell where the host
  is on the internet. Whoever has the code can join until the lobby is full or
  closed; every lobby has a new secret.
- **Lobbies on the network.** With **Show it on my network** on, the host tells
  its own network (mDNS) about the lobby, secret included: anyone on that
  network can join it. Players looking for lobbies announce nothing.
- **Other game or version.** The player's app asks what is played before it
  joins. If this computer has another version or no copy at all, the screen
  says so and offers to fetch the host's `.cfgame`. It must have the package
  hash the host named, its signature is checked, and the player sees the
  publisher before anything is installed. A Player exported for a single game
  does not fetch others.
- **Limits.** At most 16 connections and two file transfers at a time; the first
  message must come within 15 seconds; about 20 messages a second per player.
- **A lost connection** is tried again for three minutes, and the match goes on
  where it was. Closing the Player ends its place: coming back after a restart
  is part of milestone 3.
- The other player learns this computer's address, as with any direct
  connection.

On Windows the firewall asks once whether Homebrew Player may use the network;
without it, others cannot reach a lobby hosted there.

## A match, step by step

1. **Hello.** The player's app sends the invite's secret, its protocol version
   and its copy of the game. The host turns it away with a reason when
   something differs: the game, its version, the package hash, the rules
   engine, or the rules and cards as installed (`GameDef::fingerprint`).
2. **Welcome.** The player gets a seat, the format, and the host's promise: the
   hash of a random secret.
3. **Commit.** Each player picks a deck, and their app sends the hash of the
   deck and a random secret.
4. **Committed.** Once everyone has, the host sends everyone the whole list.
   Nothing can be swapped from here on.
5. **Open.** Each app checks that its own promise is in the list, and only then
   sends the deck and the secret, to the host alone. The host checks them
   against the promise and the game's deck rules.
6. **Play.** The seed is the hash of every secret. A command names the view it
   was chosen on; one chosen on an old board is refused. Each accepted command
   sends every player their own new view, with only the new lines of the log.
7. **Finished.** The host sends the secrets, the decks and every command, and
   each app plays the match again to check it.

A player who loses the connection during the match says hello again with the
same key and gets the same seat and the current view.

## What is safe

**Against a changed app of another player.** It can only send commands. The
host accepts them for that player's own seat, refuses developer commands, and
refuses commands on cards the player cannot see with one fixed answer, so
trying cards out tells nothing. Messages over 512 KB, unreadable ones and ones
that make no sense are counted, and the connection is closed after 20. A
command that crashed the rules engine would leave the match as it was.

**Against a host that cheats with the match.** Afterwards every player's app
finds out when the host changed its secret or anybody's deck, used a deck the
game does not allow, broke a rule, left a move out, made a move for the
player, or showed something that was not so. Changing the agreed players,
decks or format during the match stops it at once.

**Hidden cards.** A player's app never receives the other hands, any deck's
order, face-down cards or the seed. Passing is never automatic online, because
it would tell that the player has no answer. Card numbers are shuffled apart
from the deck's order, so they do not tell when a card was drawn. A test reads
every message of whole matches and looks for the other deck's cards.

**What cannot be prevented.** The match runs on the host's computer, so the
host with a changed app could look at the other player's hand. Nothing in the
match shows that, and the check afterwards cannot find it. A host can also
call a match off when it sees the first cards. Play hosted matches with people
you trust; a separate server that no player controls comes later.

Two more things the host cannot check, because they are kept on the player's
own computer: whether a player has unlocked the cards in their deck (games
with card packs), and whether they own the foils and looks they show.

## The same game on both computers

A game installed from a `.cfgame` gets ids worked out from the game's id and
each item's key, so every computer gives a card the same id and a match can be
played again anywhere. Players that installed a game before this have ids of
their own; `Library::share_ids` installs the game again from its own file and
keeps the match saved on its table. The Player calls it when it opens a game.

## Tests

`cargo test -p cardforge-net` plays whole matches of the published demo game,
installed twice, through the real messages: honest ones, with a search of
every message for cards its receiver must not know; players whose apps swap
decks, send commands they may not or send nonsense; and hosts that rig the
shuffle, the record or a view. `tests/network.rs` plays over real connections:
a whole match with the game fetched from the host, a connection lost in the
middle, wrong codes and versions, and lobbies on the network.

`e2e/specs/player/online.e2e.js` runs two copies of the Player side by side:
one hosts, the other finds the lobby, installs the game from the host, plays
some turns, and both see that the match checked out.
