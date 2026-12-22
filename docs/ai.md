# The computer opponent

CardForge has a computer player that can play any game made in CardForge: in Game Studio, in published games (CardForge Player) and on the test bench. It knows no game rules of its own. It reads the game's rules, tries its legal moves on a copy of the match, and keeps the best one. It has two built-in levels, Easy and Normal, and a game's creator can design their own opponents on top of them (see [Creator-made opponents](#creator-made-opponents) and [ai-opponents.md](ai-opponents.md)).

Earlier versions had Medium and Hard. Measured fairly, Hard played the same as Medium, so both are now **Normal**: saved choices, seats and match records that say `medium` or `hard` read as Normal. Hard's extra thinking is still available as the "thinks about your reply: full" setting of a creator-made opponent.

Code: `crates/cardforge-core/src/engine/ai.rs` (the player), `engine/bench.rs` (running it in a match), `ui/src/table/computer.tsx` (the screen side). Tests: `crates/cardforge-core/tests/ai.rs`, plus the "playing against the computer" UI tests in `ui/src/table.test.tsx` and `ui/src/bench.test.tsx`.

## Where to find it

- **Game Studio > Play** and **published games**: "Player 2 is played by" offers a person, or Computer (Easy or Normal). Against the computer there is no "pass the device" screen: you keep your seat, the computer moves on its own (a short pause between moves so you can follow them), and a status line says "Player 2 (Normal) is thinking…" (or the opponent's name, such as "Fire Devotee") and shows its last move. "What the computer read from the rules" (beside the log) lists what it learned from your game.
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
- **What a card is worth** comes from its total cost (the creator's own sense of its strength) and **what its abilities and keywords do**. The computer reads each ability's effects: damage and healing amounts, cards drawn or discarded, removal (destroy, sacrifice, move), stat changes, new cards (summon, tokens), keywords given, resources made, negation, and custom effects (counted as "something useful"). It weighs them by how often they can happen: an always-on ability counts fully, an ability that triggers each turn or can be used again and again counts a lot, and a "when this is played" ability counts little, because the computer sees that result directly when it tries playing the card. Keyword values (such as `{Cheaper 2}`) are used. It also reads **who each effect lands on**: damage, discard or destroy aimed at the opponent's side counts for the card, and the same aimed at its owner (or a gift such as "your opponent gains 2 Points") counts against it, so a card with a built-in drawback is worth less. Gaining or losing a resource follows the amount and the add/subtract mode. Getting rid of the card itself ("sacrifice this: draw 2") is treated as the price of the ability, not a drawback. The study lists cards it found drawbacks on ("Plays around the drawbacks of: ..."). Its current stats are added during the match, so a damaged card is worth less.
- **Sweepers.** A card whose ability targets *all* of the opponent's cards and damages or destroys them ("1 damage to each enemy Unit") is noted as a sweeper. During the match the computer works out the chance that you hold or draw one before its next turn, from the cards it hasn't seen yet (your deck list minus what has been shown, never the cards themselves), and holds back from putting many small cards that one sweep would clear onto the table at once. Normal is a little careful; Easy ignores it. A creator-made opponent's caution slider sets it.
- **Luck.** If any ability flips a coin, picks at random or runs a custom (Lua) effect, the study notes that the game has luck. During the match, a move whose simulation drew on the random generator is tried with up to 16 different outcomes and judged on the average, so a coin-flip card that is worse on average than a sure one isn't played on the strength of one lucky guess (`it_judges_a_gamble_on_its_average`). Moves with no luck in them cost nothing extra.
- **Cards a deck can't pay for.** If a card needs an element (paid from the pool) that none of its deck's mana sources makes, the study says so ("Player 1's deck has no mana source for: ..."). The computer keeps such a card low in its hand and discards it first. This also flags deck-building slips to creators.
- **Mana abilities.** Activated abilities that only make resources or elements (a land's "Tap: add one of this card's element") are marked as mana. The computer uses them only to pay for something, never on their own.

### 2. Thinking about a move

Each time the computer has to act (its turn, a choice, a chance to respond, a mulligan) it decides **one** command (`AiPlayer::choose`):

1. **Belief copy (fair play).** It copies the match and shuffles every card it may not see (the opponent's hand, both decks) among the unseen cards of the same player. It also scrambles the random generator. Every plan is tried on this copy, so it never learns your hand, the order of a deck, or how a coin flip will land.
2. **Candidate moves.** Playing each card in hand to each zone it may go to (face up and face down where the card allows), with picked payment cards for sacrifice-style element costs (its least valuable cards that can pay) and on each of its cards for "place on a card" (evolution) plays. Using each activated ability, revealing face-down cards, drawing (manual draw rules), discarding when over the hand limit, next phase, passing in a response window, and ending the turn. Each candidate is simulated with the real engine, and anything the engine refuses is dropped. So the computer only ever sends moves the rules allow. Two copies of the same unchanged card in the same place are tried only once.
   - **A person's order:** when making mana now or doing something else first (playing a land, attacking) lead to the same end of turn, it does the other thing first and taps its sources right before the card they pay for.
   - **Paying for a card like a person:** for each card it cannot pay for yet, it uses its mana sources one at a time (sources of the elements the card needs first) until the card can be played, then plays it. The whole line is scored, and the computer sends its first step. The next decision finds the rest again.
3. **Following through.** After a simulated move it plays out what follows: it answers its own target choices as well as it can, and expects the opponent to answer theirs (blocks, targets) in the way that is worst for the computer. Response windows are passed.
4. **Scoring a position.** Goal progress for itself minus goal progress for its opponents, plus material: cards in play (worth plus current stats, with tapped fighters worth a little less), cards in hand (its own hand by how good each card is, so it discards its weakest card, with a bonus for Response-speed cards in games with responding, so it holds an answer instead of spending it for little; an opponent's hand by count, since it can't see the cards), spendable resources and element pools. A won match scores highest, and an earlier win scores higher than a later one.
5. **Planning the turn.** Normal looks several moves ahead within the turn (for example tap lands, then play a card, then attack). They keep the best few moves at each step and stop when nothing beats ending the turn.
6. **Full reply thinking** (a creator-made opponent's setting; what used to be Hard): for its best three plans, it also plays out the opponent's likely reply on the belief copy and weighs the plan by how the board looks afterwards. It keeps about 45% of its thinking budget for this, every plan is checked against the same guesses of your hidden cards, and if time runs out before every plan has been checked, it compares them without the reply so the comparison stays fair. It also counts cards that can hit a player directly as damage already on the way (pressure), so it races and blocks more sensibly (pressure is a style setting too). In games with responding, when you get a chance to respond during its plan, it expects you to use your most damaging answer from the cards you might hold (if any beats passing), so it plays around tricks instead of walking into them.

7. **Normal's human touch:** among moves that are about as good as the best one, Normal picks one at random, favoring the better ones, so it doesn't play the same line every time. Easy adds a wider random spread and the odd outright mistake. A creator-made opponent with mistakes turned off always plays its best move.
8. **Explaining the move:** the last-move line says why, in plain words, from what its plan changes: "going for the win", "to push your Health down", "to gain Points", "to get closer to the win condition", "to remove one of your cards", "to build up its side of the table", "to draw more cards", or, when it ends its turn with cards left, "keeping its other cards for later". In developer test matches the bench also lists up to three other moves it weighed, with how much worse each looked than the move it made, in cards ("Also weighed: end turn (-0.8), play Ember Scout (-1.2)"). This shows creators how the computer reads their cards. Players never see it, since it can name cards in the computer's hand.
9. **Pace:** after each move the engine suggests how long the screen waits before the next one (`aiPauseMs`). It's short after making mana or passing (about 0.35 to 0.45 s), longer after playing a card (about 1.1 s) or using an ability, and it varies a little each time, so it reads like a person playing. After your move it waits a little before answering (about 0.9 s), and when you end your turn it takes about 1.3 s before its first move, like a person planning their turn.

**Mulligans** are decided by a simple hand check: keep a hand with at least two cards it can play early (total cost 3 or less). In decks built on free source cards (lands), keep a hand that has some but not only those. With the bottom mulligan style, once it keeps it puts back its most expensive card each time (never a card the opponent's plan always keeps), or a free card when the hand holds clearly more free cards than its deck does.

**Newer mechanics.** Choices such as the order of moved cards, which "instead" applies, or Yes/No questions are answered by trying each answer on a copy of the match and keeping the best result, so gaining control, excess damage, trample and player-wide "instead" are judged by what they actually do. When it weighs a card's text, it counts gain control (worth 2.5, good for the side that takes the card), trample (a 30% bonus on damage that tramples, and 0.8 for "excess damage goes through"), "can't be blocked" (good for the card that has it) and player-wide "instead" (0.5). Hexproof and Indestructible need nothing extra: the targets it may pick and the results of its tries come from the engine.

### 3. The levels

| | Easy | Normal |
| --- | --- | --- |
| Moves planned ahead in its turn | 1 | 3 (best 4 at each step) |
| Expects your best blocks and answers | No (assumes you pick the first option) | Yes |
| Plays out your likely reply | No | No (an opponent can turn it on: simple, or full) |
| Varies between near-equal moves | Wide random spread | Yes (weighted toward the best) |
| Counts direct-hit cards as pressure | No | Some |
| Avoids over-committing into a sweeper | No | A little |
| Weight on pushing you toward losing | 0.9 (relaxed) | 1.0 |
| Mistakes | Random spread on scores; 12% of moves a beginner's slip (a reasonable-looking move from the better half, never one of the worst) | None |
| Mulligans at most | 0 | 1 |
| Thinking limit per move | 400 simulated steps / 3 s | 3,000 / 10 s |

Every row can be changed by a creator-made opponent; see below.

## Creator-made opponents

A game's creator can design computer opponents in the **AI Opponents** section (its screens arrive in the next phase; the engine part is in place). Each one is a setup item of the project, so it is saved with the game, removed with the demo when it came from the demo, and copied into a match's seat when the match starts (so a match record replays the same even after the opponent is edited). The full list of settings and the data format is in [ai-opponents.md](ai-opponents.md). In short:

- **Base skill**: Easy or Normal. Every setting left alone comes from it.
- **Winning**: play to win; play for its own goals but take a win when it is there; ignore the win; or avoid winning (it never makes a move that wins, and its slips never win either). **Avoid losing** can be turned off, and a **win condition weight** mixes the rules' goals with its own.
- **Goals read from the rules** can be reweighted or turned off by key (`keepAbove:<resource>`, `reach:<resource>`, `keepCards:<zone>`, `lead:<resource>`, `condition:<n>`).
- **Its own goals**: reach, keep above or keep below a value of any resource; lead in a resource; control N matching cards in a zone; keep a zone at N cards or fewer; or a custom condition. Each is for itself, the opponents or the leader, with a weight and an optional range of rounds.
- **Staged goals**: a resource with checkpoints ("30 Health by round 5, 100 by round 20"). It aims at a straight line from one checkpoint to the next, scored as on track or behind, and every step toward the checkpoint counts. A checkpoint counts as missed when its round has passed and the resource is still short of it; then it moves on, keeps trying, gives up, or switches to playing to win. After the last checkpoint (its round passed or its target met) it holds the target, stops, or switches to playing to win.
- **Mistakes**: on or off, how often, how big, fewer when losing, and never past a winning move or into a loss.
- **Style**: aggression, caution, card hoarding, life value (how much staying safe counts), board value, pressure, risk appetite (gambles judged toward their best or worst outcome instead of the average) and focus (with three or more players, how much it goes after the leader).
- **Thinking**: look-ahead, moves compared, reply thinking (off, simple, full) and a time limit (at most 30 s a move).
- **Mulligans**: never, when the hand is bad, or picky.
- **Handicaps**: extra resources, element pool and cards at the start and each turn (from a chosen round), for whatever resources the game has. The engine applies them (logged, kept in records, within the game's maximums), so they are the one way an opponent gets more than a player; it still never sees hidden cards.
- **Deck**: the player chooses (with a suggested deck), or it always plays one saved deck.
- **Card preferences**: favorite cards (played eagerly and kept on the table) and avoided cards (played only when nothing else is reasonable, or never), by card or by type, element and keyword.

The demo comes with two: **Fire Devotee** (Normal, a little more aggressive, favors Fire cards and avoids other elements' Units, Spells and Equipment) and **Tutorial Bot** (Easy, avoids winning, does not defend, small slips, one move ahead).

Code: `setup/opponents.rs` (the document and its checks), `engine/ai.rs` (`Plan`, `Thinker::mode`, `creator_goals`, `Plan::stage`), `engine/mod.rs` (handicaps), `engine/bench.rs` (`seat_opponents`). Tests: `crates/cardforge-core/tests/opponents.rs`.

The thinking limits are caps. On the demo game a release build averages about 0.01 s per move on Easy, 0.1 s on Medium (at most about 0.3 s) and 0.3–0.4 s on Hard (at most about 1.2 s), measured after main's faster trial runs. So the pauses between moves (below), not the thinking, set the pace. Debug builds (`npm run dev`) are several times slower.

**Results on the demo game** (release build, `profile_levels`, 32 matches per pairing; each shuffle is played twice with the levels swapped, so the deal and the seat cancel out): (measured before Medium and Hard became Normal) Medium beat Easy 26 of 32, winning on turn 14.2 on average, and Hard beat Easy 28 of 32, on turn 14.7. Hard against Medium came out 16 of 32 (14 of 32 before the merge with main; a version with 2.5 times the thinking budget also scored 16): on this demo, 14 of the 16 deals were won by the same seat whichever level sat there, so the deal decides most games between two capable players. Easy's few wins were long games where the computer lost its board to a sweeper and then drew only lands. See Known limits.

**A game unlike the demo:** `it_learns_a_game_unlike_the_demo` builds a tiny game with no combat, lands or life. Whoever has 6 Points first wins, you play one card a turn, a Gem gives you 2 Points, a Thief takes 1 from your opponent, and a Dud does nothing. The computer reads "Reach 6 Points first", plays the Gem over the others, and the match is won on Points.

**A different goal, no code change:** a test changes the demo's win condition to "control five lands", and the same AI wins that way (`tests/ai.rs`, `it_plays_for_a_different_win_condition`).

## Running it in a match

The computer is a seat setting, not part of the rules: `MatchSetup.seats[i].ai` (`"easy" | "medium" | "hard"`). The engine ignores it, and the computer sends ordinary recorded commands, so records replay exactly, hidden information is still enforced by the engine, and online play (Phase 8) can seat a computer the same way.

`Bench` builds an `AiPlayer` for each computer seat when a match starts, restarts or resumes. The view carries `ai` (the seats with their study notes), `aiToAct` and `aiNote` (the last move in words). The screen asks for each move with **`table_ai_step`** (Game Studio and the Player) or **`test_match_ai_step`** (test bench):

1. `Bench::ai_job` copies what the computer needs (game definition, state, version), and the lock is released.
2. `AiJob::run` thinks on a background thread, so the app keeps responding.
3. `Bench::ai_apply` sends the move. A move chosen on an older match is dropped. If the engine refuses it, the computer falls back to the first allowed answer, Pass, End turn or Next phase, and concedes only if nothing at all works. After 120 commands in one turn it is made to end its turn. So a match never gets stuck on the computer. If asking for a move fails (for example the app's background thread stopped), the screen stops asking and shows **Let the computer try again**.

The computer is deterministic: the same match always gives the same move (the tests rely on this).

When a developer match ends and a computer seat lost, `Bench` adds `aiReport`: why it lost (see [AI Opponents: why it lost](ai-opponents.md#why-it-lost-loss-report)). `AiPlayer::assess` scores a position from its side, and the bench keeps each computer move's reason so deliberate mistakes can be counted.

## Measuring and tuning (developers)

The slow checks in `crates/cardforge-core/tests/ai.rs` are marked `#[ignore]` and run on demand, best in a release build:

- **Level against level:** `AI_MATCHUP=HM AI_SEEDS=32 cargo test --release -p cardforge-core --test ai profile_levels -- --ignored --nocapture`. The two letters are the players: E (Easy), M (Normal) or H (Normal with full reply thinking, what used to be Hard). Each deal is played twice with the levels swapped, so use an even number of seeds. Every line shows the winner, the last turn and the average and longest thinking time per move. Comparing the turn of the wins against Easy (`AI_MATCHUP=ME`, `HE`) is a steadier yardstick than head-to-head wins.
- **One match move by move:** `AI_SEED=4 AI_MATCHUP=ME ... print_match` prints every move with its reason and the log.
- **Many quick matches with every rule switch on:** `AI_STRESS=16 ... stress_many_matches`.
- **Try other settings** without changing code: `CF_AI_TUNE="aggr=1.0,pressure=0.3"` before the command. Keys: `depth`, `beam`, `sims`, `reply` (0/1), `samples`, `plans`, `rdepth`, `respond` (0/1), `aggr`, `pressure`, `caution`, `temp`, `margin`, `mulligans`, and the position weights `w.goal`, `w.hand`, `w.life`, `w.power`, `w.tapped`. It changes only opponents with reply thinking turned on (H in the matchups above), so the other side is a fixed reference.

The level comparisons run without the time limits (`time_limit: false`), so a busy machine doesn't favor the level with the longer limit. With about 32 games, differences under about 5 wins are within chance.

## Known limits

- Custom Lua conditions in win rules count only once met (no partial progress), and custom win conditions written in words can't be read.
- It knows the card list of both decks (not their order or what is in hand). This is like knowing an opponent's deck archetype.
- Opponents' face-down cards in play are valued as an average card.
- In a response window it compares each answer with what happens if it passes (the waiting ability resolves), so it counters a spell that would hurt it and passes otherwise (`tests/responses.rs`, `the_computer_answers_a_spell_that_would_destroy_its_unit`). In the simulation, opponents are assumed to pass their own response windows.
- Full reply thinking (what used to be Hard) is clearly stronger than Easy but, measured fairly, about even with Normal on the demo game, where the deal decides most games between capable players. Its reply look-ahead, deeper opponent model and answer-awareness help in tactical spots (racing, countering, not walking into an answer), but turning off one at a time did not change results beyond chance over 24 to 32 games. A stronger opponent needs a better sense of the position, not just more search; sweeper caution (above) is the first step of that kind.
- Three or more players: each computer seat plays legally (`three_computer_players_finish_a_points_race`) and weighs the opponent closest to winning most (half the average opponent, half the leader), so a card that hits one opponent goes to the leader (`it_targets_the_leading_opponent`). It does not make deals or alliances.
- In games with many Lua effects each simulated step costs more. The per-move caps keep it responsive, at the cost of shallower plans.
