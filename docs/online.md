# Online play

Status: **milestone 1 of 4**. The rules of an online match are built and
tested between two simulated computers. There is no connection between real
computers yet, and no screen: the Play screen still says that online play is
in progress. The plan is the approved
[Phase 8 plan](https://claude.ai/artifact/VdPfwiD3MreHhw2gM8FAx7).

| Milestone | What | State |
| --- | --- | --- |
| 1 | Messages, host's side, player's side, fair shuffles, the check after the match | Done |
| 2 | Connecting two computers, invite codes, the online screens | Next |
| 3 | Playing over the internet, the wait for a player who dropped out, saving on the host, timers | |
| 4 | Match history, watching along; the separate server program is for later | |

## Who runs the match

One of the players' computers, the host's, runs the match. The other players'
apps send commands and draw the views they get back; they never work out
rules. The host's own player goes through the same messages and checks.

```
ClientSession  ── ClientMessage ──►  HostSession ─► engine Game
(one a player) ◄── HostMessage ───   (one a match)
```

Both live in `crates/cardforge-net`, which knows nothing about connections or
screens: they take in bytes and give back messages. The transport added in
milestone 2 has to prove each player's identity (`key`) to the host.

| File | What |
| --- | --- |
| `protocol.rs` | The messages (JSON), their size limits and `PROTOCOL_VERSION` |
| `game.rs` | A game as this computer has it, whether two computers' copies match, and the deck check |
| `fair.rs` | The shuffle nobody can rig, and the match setup everybody works out from it |
| `host.rs` | Seats, promises, commands, views, players dropping out and coming back |
| `client.rs` | What a player's app sends, and what it remembers for the check |
| `verify.rs` | The check after the match |
| `fresh.rs` | When a click on an earlier view still counts |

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
keeps the match saved on its table. The online screens will call it when a
player opens them.

## Tests

`cargo test -p cardforge-net` plays whole matches of the published demo game,
installed twice, through the real messages: honest ones, with a search of
every message for cards its receiver must not know; players whose apps swap
decks, send commands they may not or send nonsense; and hosts that rig the
shuffle, the record or a view.
