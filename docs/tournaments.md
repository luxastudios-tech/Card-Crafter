# Tournaments

A published game can offer tournaments against computer rivals. They are set up
in the **Rewards** tab under **Tournaments** and stored in
`rules.progression.tournaments`
(`crates/cardforge-core/src/setup/tournaments.rs`). A game without any is saved
as before.

| Field | What |
| --- | --- |
| `format` | `bracket` (single elimination) or `roundRobin` |
| `players` | 3 to 16 with the player; at most 8 for a draft |
| `decks` | `own`, `sealed` or `draft` |
| `bestOf` | 1, 3 or 5 games a match |
| `opponents` | Creator-made computer opponents that take part; the other rivals are unnamed and play at Normal, or Easy with `easy` |
| `entry` | A price in any currency, paid when entering |
| `prizes` | `place` ("this place or better") and `rewards` as in [rewards.md](rewards.md); a player gets the one with the lowest place that covers theirs |

## How one is run

`crates/cardforge-core/src/tournament.rs` runs it; the screens only show it.

- **Bracket**: when the number of players is not 4, 8 or 16, some rivals go
  through the first round without an opponent; the player always plays. Both
  who lose in the semifinals are 3rd. When the player is out, the rest is
  played out at once and the prize is given.
- **Round robin**: everyone meets everyone once. With an odd number one player
  rests each round. Places go by matches won, then games won minus games lost,
  then the match between two who are still level, then a lot.
- **Rivals' matches** are decided by chance when the player's match of the
  round ends. An opponent that plays at Normal wins twice as often as an Easy
  one.
- **Seeds**: every game of the player's has a fixed seed made from the
  tournament's, so leaving a match and starting again deals the same cards. A
  finished match counts only if it has that seed, and only once. A draw is
  played again with new cards. Conceding is a loss.
- **Decks**: with `own`, the player picks one of their decks for each match, and
  it must follow the game's rules. Rivals bring the premade decks in a random
  order. Sealed and draft tournaments use the packs and deck rules of the
  game's events ([limited.md](limited.md)), even when those events are off, and
  keep their cards apart from the player's own event.

One tournament runs at a time, in `tournaments/<game id>.json` in the Player's
folder, with the last 50 results. It keeps cards by card key and its own copy of
the format, so it survives an update of the game; prizes are read from the
version installed when it ends. Leaving gives up the fee and any prize.

Player commands: `tournaments`, `tournament_start`, `tournament_pick`,
`tournament_save_deck`, `tournament_leave`, `start_tournament_match`.

## Tests

- The tests in `src/tournament.rs` (every size of bracket and round robin,
  draws, standings, prizes) and `crates/cardforge-core/tests/tournaments.rs`
  (fees, matches at the table, an update in the middle, sealed)
- `ui/src/tournaments.test.tsx`
- `e2e/specs/player/player.e2e.js`
