# The computer opponent

CardForge has a computer player that can play any game made in CardForge: in Game Studio, in published games (CardForge Player) and on the test bench. It knows no game rules of its own. It reads the game's rules, tries its legal moves on a copy of the match, and keeps the best one. It has three levels: Easy, Medium and Hard.

Code: `crates/cardforge-core/src/engine/ai.rs` (the player), `engine/bench.rs` (running it in a match), `ui/src/table/computer.tsx` (the screen side). Tests: `crates/cardforge-core/tests/ai.rs`, plus the "playing against the computer" UI tests in `ui/src/table.test.tsx` and `ui/src/bench.test.tsx`.

## Where to find it

- **Game Studio > Play** and **published games**: "Player 2 is played by" offers a person, or Computer (Easy, Medium or Hard). Against the computer there is no "pass the device" screen: you keep your seat, the computer moves on its own (a short pause between moves so you can follow them), and a status line says "Player 2 (Hard) is thinking…" and shows its last move. "What the computer read from the rules" (beside the log) lists what it learned from your game.
- **Test bench**: "Player 1 is played by" and "Player 2 is played by", so the computer can play either side, or both (to watch two computers play your game). **Pause the computer** stops it so you can look at the board or act for it. In a developer match you can still act for a computer seat yourself.
- A saved table match remembers which seats the computer plays, so resuming a match carries on against the same computer.

## How it decides

### 1. Studying the game (before the match)

When the match starts, the computer reads the game's definition and the two decks (`AiProfile::study`). This takes milliseconds.

- **Goals come from the win conditions.**
  - "A resource at or below N loses" (life): bring the opponent's down, keep its own up. Each point matters more the closer a player is to losing.
  - "A resource at or above N wins" (points): race to it. The last steps count most.
  - "Drawing from an empty zone loses": don't run its deck low.
  - Turn limit with a resource: be ahead in that resource, more and more as the limit gets closer.
  - Condition win rules: it measures progress where it can, such as "control 5 Units" (how many it has) and "have at least N of a resource". Other kinds count only once they are met.
  - Custom win conditions written in words can't be read. The study notes this, and it plays for board strength instead.
- **The meaning of card stats comes from the rules and abilities.**
  - A number field that a state check removes cards by ("health at or below 0 goes to the discard pile"), or that damage lowers, keeps a card **alive**.
  - A field used as an amount (`{"$field": "attack"}`) is its **strength**.
  - A field used as the amount of damage to a player's goal resource (an attack on the player) is a **direct hit** on that goal.
- **What a card is worth** comes from its total cost (the creator's own sense of its strength) and its number of abilities. Its current stats are added during the match, so a damaged card is worth less.

### 2. Thinking about a move

Each time the computer has to act (its turn, a choice, a chance to respond, a mulligan) it decides **one** command (`AiPlayer::choose`):

1. **Belief copy (fair play).** It copies the match and shuffles every card it may not see (the opponent's hand, both decks) among the unseen cards of the same player. It also scrambles the random generator. Every plan is tried on this copy, so it never learns your hand, the order of a deck, or how a coin flip will land.
2. **Candidate moves.** Playing each card in hand to each zone it may go to (face up and face down where the card allows), using each activated ability, revealing face-down cards, drawing (manual draw rules), discarding when over the hand limit, next phase, passing in a response window, and ending the turn. Each candidate is simulated with the real engine, and anything the engine refuses is dropped. So the computer only ever sends moves the rules allow.
3. **Following through.** After a simulated move it plays out what follows: it answers its own target choices as well as it can, and expects the opponent to answer theirs (blocks, targets) in the way that is worst for the computer. Response windows are passed.
4. **Scoring a position.** Goal progress for itself minus goal progress for its opponents, plus material: cards in play (worth plus current stats, with tapped fighters worth a little less), cards in hand, spendable resources and element pools. A won match scores highest, and an earlier win scores higher than a later one.
5. **Planning the turn.** Medium and Hard look several moves ahead within the turn (for example tap lands, then play a card, then attack). They keep the best few moves at each step and stop when nothing beats ending the turn.
6. **Hard only:** for its best three plans, it also plays out the opponent's likely reply on the belief copy and weighs the plan by how the board looks afterwards. It also counts cards that can hit a player directly as damage already on the way (pressure), so it races and blocks more sensibly.

**Mulligans** are decided by a simple hand check: keep a hand with at least two cards it can play early (total cost 3 or less). In decks built on free source cards (lands), keep a hand that has some but not only those.

### 3. The levels

| | Easy | Medium | Hard |
| --- | --- | --- | --- |
| Moves planned ahead in its turn | 1 | 3 (best 4 at each step) | 4 (best 5 at each step) |
| Expects your best blocks and answers | No (assumes you pick the first option) | Yes | Yes |
| Plays out your likely reply | No | No | Yes (top 3 plans) |
| Counts direct-hit cards as pressure | No | Some | More |
| Weight on pushing you toward losing | 0.9 (relaxed) | 1.0 | 1.35 (aggressive) |
| Mistakes | Random spread on scores, 12% of moves a random legal move | None | None |
| Mulligans at most | 0 | 1 | 2 |
| Thinking limit per move | 400 simulated steps / 3 s | 3,000 / 10 s | 12,000 / 25 s |

The thinking limits are caps. On the demo game a release build averages about 0.03 s per move on Easy, 0.3–0.6 s on Medium and 1.5–4 s on Hard. Debug builds (`npm run dev`) are several times slower.

**Results on the demo game** (release build, both decks, both seats, 8 matches each): Medium beat Easy 8 of 8, and Hard beat Easy 8 of 8. Hard against Medium is closer (about 5 of 8); see Known limits.

## Running it in a match

The computer is a seat setting, not part of the rules: `MatchSetup.seats[i].ai` (`"easy" | "medium" | "hard"`). The engine ignores it, and the computer sends ordinary recorded commands, so records replay exactly, hidden information is still enforced by the engine, and online play (Phase 8) can seat a computer the same way.

`Bench` builds an `AiPlayer` for each computer seat when a match starts, restarts or resumes. The view carries `ai` (the seats with their study notes), `aiToAct` and `aiNote` (the last move in words). The screen asks for each move with **`table_ai_step`** (Game Studio and the Player) or **`test_match_ai_step`** (test bench):

1. `Bench::ai_job` copies what the computer needs (game definition, state, version), and the lock is released.
2. `AiJob::run` thinks on a background thread, so the app keeps responding.
3. `Bench::ai_apply` sends the move. A move chosen on an older match is dropped. If the engine refuses it, the computer falls back to the first allowed answer, Pass, End turn or Next phase, and concedes only if nothing at all works. After 120 commands in one turn it is made to end its turn. So a match never gets stuck on the computer.

The computer is deterministic: the same match always gives the same move (the tests rely on this).

## Known limits

- It doesn't try plays that need picked payment cards (sacrifice-style element costs) or placement on another card (evolution). It plays everything else.
- Custom Lua conditions in win rules count only once met (no partial progress), and custom win conditions written in words can't be read.
- It knows the card list of both decks (not their order or what is in hand). This is like knowing an opponent's deck archetype.
- Opponents' face-down cards in play are valued as an average card.
- Hard is clearly stronger than Easy, but only somewhat stronger than Medium on the demo game. The biggest gains would come from a longer look across turns (several replies, averaged over several belief copies), which would cost more thinking time.
- In games with many Lua effects each simulated step costs more. The per-move caps keep it responsive, at the cost of shallower plans.
