# Computer opponents (AI Opponents)

A game's creator can design computer opponents: what each one tries to do, how well it plays and how it behaves. Homebrew ships two built-in levels, **Easy** and **Normal**; every creator-made opponent starts from one of them. The design (all phases) is in the "AI Opponents tab: design" document; this page describes what is built.

Status: **phases 1 to 4 are done**: the engine, the screens, the advanced settings and talk lines, and the testing tools (Watch a match, Play against it, Quick check, and staged goals in the thinking panel). Still to come: sharing single opponents (phase 5).

How the AI plays in general (studying the rules, planning, fairness) is in [ai.md](ai.md).

## Where opponents live

An opponent is a setup item of kind `aiOpponent` (table `ai_opponents`, schema version 9, see [database.md](database.md)). Like other setup items it has a stable id, a unique name, an order and a demo flag, and its settings are a JSON document, `setup::opponents::AiOpponentData`. It is saved with the project, packaged in addons (`contents.aiOpponents`), and removed with the demo when it came from the demo.

References are checked like any other setup item's: the resources, zones, card types, elements and keywords an opponent names (goals, staged goals, handicaps, card preferences) must exist, they list the opponent in their uses, and they cannot be deleted while an opponent uses them. Cards and decks an opponent names are checked when a match starts.

## Playing against one

`BenchSetup.opponents` names a creator-made opponent for each seat by id (`null` keeps the seat as given). When the match starts the core:

1. copies the opponent into the seat (`Seat.opponent`, an `OpponentSnapshot` with its id, name and settings), so the match record replays the same even after the opponent is edited;
2. sets the seat's level (`Seat.ai`) to its base skill and its name, if the seat has none, to the opponent's;
3. copies its handicap into `Seat.handicap`, which the engine applies;
4. replaces the seat's deck (and leader) with the opponent's deck when it always plays one. If that deck was deleted, the match is refused with a message naming the opponent.

The view's `ai` list names the opponent (`AiSeat.name`), and the status line shows that name instead of the level. `AiSeat.study` starts with the plan in words ("Plays to win.", "Aims for its own Health: 30 by round 5, then 100 by round 20; then plays to win.") followed by what it read from the rules.

Built-in levels in old saves: `medium` and `hard` read as `normal`.

## The settings

Every setting is optional; one left out comes from the base skill. Weights are 1 for a normal goal, 2 for a high one, 0.5 for a low one (0 to 5).

| Setting (JSON) | Values | What it does |
| --- | --- | --- |
| `description` | text | Shown to players when they pick an opponent |
| `iconAssetId` | asset id | Portrait |
| `hidden` | bool | Only for testing, not offered to players |
| `freeplay` | bool | Can be picked on the Play tab of the Realms front end, under Against the computer |
| `base` | `easy`, `normal` | The level every other setting starts from |
| `win` | `playToWin`, `goalsFirst`, `ignoreWin`, `avoidWin` | Play to win; its own goals first but always take a win; ignore the win; never make a move that wins |
| `avoidLosing` | bool (default true) | Off: it does not defend (for tutorials) |
| `winWeight` | 0 to 2 (default 1) | How much the rules' goals count against its own |
| `ruleGoals` | `[{key, weight, off}]` | Reweight or turn off a goal read from the rules, by key: `keepAbove:<resource>`, `reach:<resource>`, `keepCards:<zone>`, `lead:<resource>`, `condition:<n>` |
| `goals` | list, below | Its own goals |
| `staged` | list, below | Goals whose target changes by round |
| `mistakes` | `{on, rate, size, fewerWhenLosing, neverBlunderTheGame}` | Off: always its best move. Rate and size 0 to 1 (defaults 0.4). Never-blunder (default on) keeps slips away from a winning move and from a loss |
| `style` | `{aggression 0–2, caution 0–1, cardHoarding 0–2, lifeValue 0–2, boardValue 0–2, pressure 0–1, risk −1–1, focus 0–1}` | Play style sliders (below) |
| `thinking` | `{lookAhead 1–5, movesCompared 1–8, reply off/simple/full, timeLimitSecs 1–30}` | Thinking limits |
| `mulligan` | `never`, `whenBad`, `picky` | Mulligans: none, at most 1, at most 2 |
| `handicap` | `{start, perTurn, startPools, perTurnPools, startCards, cardsPerTurn, fromRound}` | Extras for the computer (below) |
| `deck` | `{type: "playerChooses"}` or `{type: "always", deckId}` | Whether players pick its deck |
| `suggestedDeckId` | deck id | Picked first when the player chooses |
| `cards` | `{favorite, avoid, neverPlayAvoided}` | Card preferences (below) |

### Its own goals

Each goal has a `type` and its fields, plus `target` (`me`, `opponents` or `leader`), `weight`, and optionally `fromRound` and `toRound`.

| `type` | Fields | Met when |
| --- | --- | --- |
| `reach` | `resourceId`, `value` | The resource is at the value (progress counts from the starting value, the last steps most) |
| `keepAbove` / `keepBelow` | `resourceId`, `value` | The resource is at or above (below) the value; it costs more the further past it is |
| `lead` | `resourceId`, `margin` | It has more than every other player, by the margin |
| `control` | `zoneId`, `count`, `cards` (a card filter) | At least `count` matching cards in the zone are the target's |
| `zoneAtMost` | `zoneId`, `count` | The target has at most `count` cards in the zone ("keep the opponent's hand under 3": target `opponents`, count 2) |
| `condition` | `condition` | The same condition builder rules and effects use, measured for the target |

A goal for the opponents can only count what a player can see: the AI never looks at hidden cards to score it.

### Staged goals

```json
{
  "resourceId": "<Health>",
  "target": "me",
  "checkpoints": [{"round": 5, "value": 30}, {"round": 20, "value": 100, "weight": 2}],
  "ifMissed": "keepTrying",
  "afterLast": "switchToWinning",
  "count": "rounds"
}
```

- **Aim.** At any moment it aims at the next checkpoint whose round has not passed, on a straight line from the previous checkpoint (or the starting value at round 0) to it. On round 3 with 20 starting Health and 30 by round 5, it wants 26. Being on that line scores full marks and being behind costs in proportion; every step toward the checkpoint itself also counts, so it spreads its effort instead of rushing at the last round.
- **Missed** (`ifMissed`). A checkpoint counts as missed when its round has passed and the resource is still short of it. Then it moves on (`moveOn`, default), carries the missed target forward until met (`keepTrying`), stops caring about this goal (`giveUp`), or drops its own goals and plays to win (`switchToWinning`).
- **After the last checkpoint** (`afterLast`), once its round has passed or its target is met: hold the target (`hold`, default), stop (`stop`), or play to win (`switchToWinning`).
- **Rounds or turns** (`count`): `rounds` (every player has had a turn; default) or `ownTurns` (the opponent's own turns).
- Checkpoints going down (a target below the starting value) work the same way, in the other direction.

The state of each staged goal is available as `Plan::stages` (on track, behind, met, off, switched) for the thinking panel (phase 4).

### Winning intent

The rules' goals are split into progress toward winning (its own reach and lead goals, win conditions, and the opponents' safety goals) and staying safe (its own keep-above and keep-cards goals, loss conditions).

| `win` | Toward winning | Staying safe | A winning move |
| --- | --- | --- | --- |
| `playToWin` | × win weight | × life value | Always taken |
| `goalsFirst` | × 0.35 × win weight | × life value | Always taken |
| `ignoreWin` | not counted | × life value | Judged like any other position |
| `avoidWin` | slightly avoided | × life value | Never made, and never a slip |

With `avoidLosing` off, staying safe is not counted and a lost match is judged like any other position. A staged goal that switches to winning overrides all of this: the rules' goals count fully and its own goals stop counting.

### Style

| `style` | Base (Normal) | Effect |
| --- | --- | --- |
| `aggression` | 1 | How much pushing the opponents toward losing counts |
| `caution` | 0.25 | How much it holds back small cards when a sweeper is likely |
| `cardHoarding` | 1 | Worth of a card in hand (× the base) |
| `lifeValue` | 1 | How much staying safe counts |
| `boardValue` | 1 | Worth of card stats on the table (× the base) |
| `pressure` | 0.3 | How much cards that can hit a player count as damage on the way |
| `risk` | 0 | Gambles (coin flips, random picks) judged on the average; toward the best outcome above 0, the worst below |
| `focus` | 0.5 | With 3+ players: 0 weighs every opponent evenly, 1 only the leader |

### Handicaps

Handicaps change the game for this opponent rather than how it plays. They are seat data the engine applies, so they show in the log ("Player 2's handicap applies.", "Player 2 draws 1 extra (handicap)."), stay in match records, respect each resource's and pool's maximum, and allow negative amounts.

- `start` / `startPools`: added to resources / element pools when the first turn begins (after mulligans and opening deals). `startCards`: extra cards drawn then.
- `perTurn` / `perTurnPools`: added at the start of each of its turns, from round `fromRound` (default 1). A resource the game makes or resets during the turn gets its extra right after, and a pool that empties at a phase gets it right after emptying, so the extra is never wiped. `cardsPerTurn`: extra cards in its draw phase.

### Boss battles

`boss` makes an opponent a boss (`setup/boss.rs`; `engine/boss.rs` runs it). Missing means a normal opponent.

- `resource`, `amount`: what it is beaten by losing, and its start (also its most). `Game::new` sets it before handicaps, so a handicap can still add to it.
- `perPlayer`: `amount`, `startCards` and `cardsPerTurn` for each other player beyond the first.
- `abilities`: the boss is their controller; there is no "this card" and nothing to activate.
- `phases`: `at` is `{kind: "percent", percent}` of the start or `{kind: "amount", amount}`; then optional `line`, `style`, `draw`, `summon` and `abilities`. Phases begin in order, once, after state checks and win conditions, one at a time: what the first one starts is settled before the next begins. Each writes a `bossPhase` event.

The match state keeps `bosses` (the start and how many phases have begun) only when there is a boss, so other matches and their records are unchanged. Players see `bosses` in the match view: the resource, the start and where the phases begin.

### Card preferences

`favorite` and `avoid` are card filters: `cardIds`, `cardTypeIds`, `elementIds`, `keywordIds`. A card matches when it is one of the listed cards, or when it matches every trait list that is set (so "Units, Spells and Equipment of Water, Earth or Air" is two lists). Favorites in play count 1.2 cards extra (and 0.25 in hand), so it plays them eagerly and keeps them on the table; avoided cards in play count 1.5 cards against it, so it plays them only when nothing else is reasonable. With `neverPlayAvoided` it never plays them at all.

## Opening hand, responses and pacing (phase 3)

- `mulligan` (`never`, `whenBad`, `picky`) and `opening`: `keepCards` (always keep a hand holding any of them) and `freeMin` / `freeMax`, the range of cards that cost nothing to play (such as lands) a good hand holds. A range replaces the AI's own guess for decks built on free cards.
- `responses.uses`: `never` (it always passes response windows), `whenGood` (an answer must beat letting it happen by about a card), `worthwhile` (the base: any gain). `responses.holdBack` (0 to 1) sets how much holding a card that can answer is worth (0.5 is the base, 0.35 cards per card); higher saves them for the opponent's turn.
- `pacing.pace`: `fast` (half the usual pause), `normal`, `slow` (1.8 times) or `custom` with `pacing.pauseMs` (100 to 10,000). It changes `BenchView.aiPauseMs` only, never a decision.

## Talk lines (phase 3)

`talk` is a list of rules. Each has `when` (a trigger), `lines` (up to 10, each up to 200 characters; one is picked at random), `chance` (0 to 1, default 1) and `cooldownTurns` (turns before the rule may speak again).

| Trigger | Fires when |
|---|---|
| `matchStarts` | the match begins |
| `turnStarts` | its own turn begins |
| `wins` / `loses` | it wins or loses (once per match) |
| `cardPlayed {whose, cards}` | a card is played |
| `cardDestroyed {whose, cards}` | a card goes from a Play zone to a Discard zone |
| `cardMoved {zoneId, whose, cards}` | a card arrives in that zone |
| `statCrosses {resourceId, whose, value, below}` | a player's resource goes to `value` or past it, down (`below`) or up |

`whose` is `me`, `opponent` or `anyone` (the card's controller, or the stat's player). `cards` is a card filter like a goal's; empty means any card.

How it works (`engine::talk`): the bench gives each opponent seat with talk rules a `Talker`, which reads the match log after every command **as that seat's view shows it** (`view::redact`), so it never reacts to a card it may not see. It says at most one line per command, chosen with the match seed, so the same match always says the same things; undo hears the remaining commands again one by one. Talk never changes the match and is not stored in match records. `BenchView.aiTalk` carries the latest 40 lines (`player`, `name`, `text`, `turn`, `seq`, where `seq` is the log line it follows). The table shows the newest line in a speech bubble for six seconds and every line in the match log, in place.

## Trying an opponent out (phase 4)

The editor's **Try it out** panel works on the saved opponent (it asks you to save first). It picks its deck (unless it always plays one), the other side's deck, and who it plays against (Easy, Normal or another opponent).

- **Watch a match** saves a test bench setup (the other side played by the chosen computer, this opponent in seat 2) and opens `#/bench?watch=1`, which starts it at once with the thinking panel open.
- **Play against it** saves a Game Studio setup (you as Player 1, this opponent as Player 2) and opens `#/game?start=1`, which starts it at once. A match already in progress is not replaced.
- **Quick check** (`quick_check_ai_opponent`, `engine::quick`) plays 10 matches in the background with a small thinking budget (`AiPlayer::hurried`: at most 800 simulated steps and 0.12 s a move), switching who goes first, and reports wins, losses, draws, unfinished matches (still going after 80 turns or 3,000 commands), the average length in rounds, and how often each goal was met. A reach or lead goal counts as met if it was reached at some point (inside its rounds), and a keep goal if it held the whole time. A staged checkpoint counts if it was reached by its round. Goals on custom conditions are not measured. It takes 3 to 6 seconds a match. The project is only read while the check is prepared, so the app keeps working meanwhile.
- **The thinking panel** ("What the computer read from the rules") lists each staged goal's state now (`AiSeat.stages`), for example "Health: aiming for 26 now, 30 by round 5; has 27, on track."

Simulated checks of the demo (10 matches each, release build): Fire Devotee with the Fire deck won 8 of 10 against Easy (Earth deck) and 6 of 10 against Normal (Water deck). Tutorial Bot never won against Easy: it lost 6, and 4 were still going at the limit because it avoids winning. Run them with `cargo test --release --test opponents -- --ignored --nocapture`.

## Why it lost (loss report)

After a **developer** test match (test bench, or Game Studio's developer test match), a computer seat that lost explains why in a **Why … lost** panel under "Match over". Hotseat and normal matches against it get no report. It works for built-in levels and creator-made opponents alike.

The report (`engine::report::loss_report`, `BenchView.aiReport`) is worked out once, when the match ends, from the match record: the match is played again command by command, and a neutral judge (the Normal computer's own evaluation, from the loser's side) scores the position after every command. Undo takes the report back; it comes again if the match ends again. It takes about 0.1 to 0.3 seconds in the demo.

- **How it lost**: the turn and round, and the engine's reason (such as "Health reached 0", "Conceded").
- **On purpose**: when it was set to avoid winning or not to defend, the report says it lost on purpose. Ignoring the win or playing for its own goals first is noted too.
- **Standing**: its advantage at the end of each round, in roughly cards (above 0: ahead), drawn as a small line. The report names its best moment, its worst round, and the round it fell behind for good, with what happened then (cards the winner played, its own cards that left play; spells that resolve and leave are not counted as lost).
- **Deliberate mistakes**: moves its level or settings made on purpose ("on a hunch"), by round, compared with the winner's when the computer played the winner too, and the ones that cost it at least a card of advantage right away.
- **Draws**: its free (cost 0) cards drawn, up to the round it fell behind, against what its deck would give. 20 percentage points or more off counts as too many (flood) or too few (screw). Draws that were much more expensive than its deck's average are noted too.
- **Matchup**: the main element of each deck (at least half its cards) and the elements' relations: the winner's element "strong" against the loser's, or the loser's "weak" against the winner's, is a bad matchup.
- **The verdict** picks the first that applies: lost on purpose, conceded, bad draws, a costly deliberate mistake in the round it fell behind, many more deliberate mistakes than the winner, a bad matchup, behind from the start, outplayed from round N.

Example (Easy with the Fire deck against Normal with the Water deck): "Its own mistakes: it made 14 deliberate ones (its level or settings allow them) to Water demo deck's 0." Points: at its best it was ahead by about 5 cards (round 7); it fell behind for good in round 8, when Water played Tide Seer and Brook Sprite and it lost Pyros; its draws were about normal; its Fire deck is weak against Water.

## The demo's opponents

| | Fire Devotee | Tutorial Bot |
| --- | --- | --- |
| Base | Normal | Easy |
| Winning | Play to win | Avoid winning, does not defend |
| Style | Aggression 1.3 | — |
| Thinking | — | One move ahead |
| Mistakes | Base | On: rate 0.5, size 0.3, never blunders the game |
| Cards | Favors Fire; avoids Units, Spells and Equipment of the other elements | — |
| Pacing | Base | Slow |
| Talk | At the start; sometimes when one of its Fire cards is destroyed; when it loses | At the start; now and then when its turn starts; when it loses |

## Tests

`crates/cardforge-core/tests/ai.rs` has the loss report tests (`the_losing_computer_explains_why`, `a_computer_that_avoids_winning_lost_on_purpose`) and an ignored `print_loss_reports` that prints reports for six demo matches.

`crates/cardforge-core/tests/opponents.rs`: old level names, the demo's opponents, checks and references, seating with handicap and deck, per-turn handicaps and replay, winning intent with and without mistakes, never-played cards, staged goal states, switching to winning, and Easy with mistakes off.

## Screens (phase 2)

- `#/opponents` (`ui/src/routes/AiOpponents.tsx`): the list. Built-in levels first (Copy makes a new opponent starting from one), then the game's opponents in their sort order (Edit, Duplicate, move up or down with `reorder_setup_items`, Delete).
- `#/opponents/:id` (`ui/src/routes/AiOpponentEditor.tsx`): the editor. Its sections follow the design: Identity, Base skill, Winning, Goals, Staged goals, Play style, Mistakes, Thinking, Opening hand, Responses, Handicaps, Deck, Card preferences, Pacing and talk; only Identity, Winning and Goals start open. Play style sliders and thinking limits show "From the base skill" until changed, then a **Reset to base skill** link. It edits a draft and saves with `save_setup_item` (kind `aiOpponent`) only on **Save**; leaving with unsaved changes asks first, and closing the window warns. Before saving, `tidy` (in `ui/src/opponents/model.ts`) drops empty handicap entries and rule-goal changes left at their default.
- The **How it plays** panel calls `preview_ai_opponent(name, data)` shortly after each change. The core (`engine::ai::preview`) returns the plan in words (the same lines as `AiSeat.study`, starting with the base skill and ending with the handicap), the goals it reads from the rules with the keys a `ruleGoals` entry names, and warnings: a rule-goal change whose goal is gone, playing for its own goals with none, avoiding the win, every rule goal turned off, no readable win condition, a staged checkpoint or goal outside a resource's range, and a missing always-played or suggested deck.
- Opponent pickers (`OpponentPicker` in `ui/src/table/computer.tsx`) store a seat's choice as `""` (a person), `"easy"`, `"normal"`, or `"opp:<id>"`. A match start sends built-in levels as `seats[i].ai` and opponents as `opponents[i]`; the engine copies the opponent in (its name, handicap and always-played deck). Game Studio lists only opponents that are not hidden; the test bench lists all of them.
