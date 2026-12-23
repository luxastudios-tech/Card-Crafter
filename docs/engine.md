# Game engine

The engine runs a match of the game a creator defined in Game setup. It lives in `crates/cardforge-core/src/engine/` and has no dependency on the interface, the card renderer or Tauri, so the same code will drive the test bench, the game table and later a multiplayer server.

Status: **Phase 7, milestone 1** (responding). The engine is headless; the Test bench (below) runs it, and the game table follows in Phase 7 milestone 2. Abilities, keyword behaviors, the stack, target choices and element costs are described in [mechanics.md](mechanics.md). Custom Lua effects, requirements and payments run since milestone 3 ([scripting.md](scripting.md), [Phase 5 plan](https://claude.ai/artifact/GKiyRVC3L2fKS5GNgZNgqx)).

## Model

```
GameDef  (read-only copy of rules, card types, cards, resources, elements, requirements)
   │
Game::new(def, MatchSetup { seed, decks, first_player, developer_mode })
   │
   ├─ apply(player, Command) ─► Vec<Event>    (all or nothing; accepted commands are recorded)
   ├─ view(Viewer)           ─► MatchView      (what one player may see)
   ├─ check_play(...)        ─► PlayPlan       (could this card be played, and what would it cost)
   └─ record() / replay()    ─► MatchRecord    (setup + commands; replays to the same state)
```

- **Card instances.** Each copy of a card in a match is an instance with its own number. Instances keep the card's printed values, in-match changes (`overrides`, such as damage), changes from effects (`modifiers`, each with a duration), counters, the card it is attached to, and owner and controller. A card that changes zone starts fresh.
- **Zones** come from the rules: one per player, or one shared zone. Index 0 is the top of a zone.
- **Resources** start at their starting value and are kept between their minimum and maximum. **Element pools** exist for every element and start at the element's starting amount (default 0), plus a colorless pool (key `any`) set in the rules; see [mechanics.md](mechanics.md).
- **Determinism.** Every shuffle and random choice uses the match's seeded generator, stored in the state. The same game definition, setup and commands always produce the same state; `state_hash()` (SHA-256 of the state) proves it in tests.
- **Atomic commands.** A command runs on a copy of the state. If anything fails, nothing changes and the command is not recorded.

### Formats

`GameRules.formats` lists other ways to play the game. A format has an id (which decks and matches name it by), a name, a description, and its own version of any of four parts of the rules: `deck`, `setup`, `turn` and `winConditions`. A part left out follows the game's rules. `GameRules::use_format(id)` turns the rules into a format's, before the `GameDef` is built, so the engine itself knows nothing about formats. `MatchSetup.format` records which one was played, so a restart, a replay and a saved match use the same rules. Every format is validated as a whole set of rules, and what its parts name (a resource, an element, a zone) counts as used by the rules.

## Turn flow

1. **Start of match:** each deck is shuffled, instances are numbered after shuffling (so numbers reveal nothing), starting resources are set, the first player is chosen (the setup's choice, else random, else player 1 when the rules say the players choose), and every player draws their starting hand (plus `setup.laterPlayerCards` for every player who does not go first).
   - **Mulligans** (`setup.mulligan`): before the first turn, each player in turn order (first player first) gets a "Keep / Mulligan (draw N)" decision (`PendingChoice` with the key `__mulligan`, answered with `Choose`). A mulligan shuffles the hand into the deck and draws again, `fewerEachTime` cards fewer per mulligan (the first one is free with `freeFirst`), up to `max` mulligans. With the **bottom** style (`style: "bottom"`) each mulligan shuffles the hand in and draws a full hand, and on keeping, the player picks one card at a time to put on the bottom of the deck, one per mulligan taken (fewer with `freeFirst`). `MatchState.mulligan` holds who is deciding; the view says so as `mulligan` (a player index). The turn counter stays at 0 until everyone has kept.
   - **Opening deals** (`setup.openingDeals`): after the hands are settled, `count` cards move from the top of each player's deck to their copy of `zone`, face down when `faceDown` is set (hidden from other players by the engine, like any face-down card). The deck and hand cannot be dealt to.
   - **Bonus for going later** (`setup.laterPlayerResources`): every player who does not go first adds these amounts to their starting resources.
   - Then the first turn starts.
2. **Turn start:** the turn counter goes up (it counts every player's turns) and the first phase begins.
3. **Entering a phase:** resources whose generation phase is this phase (or the first phase, when none is set) generate for the active player; a resource that loses unspent amounts first drops to its minimum. If this is the draw phase (`turn.drawPhase`, default the first phase), the active player draws, except on the match's first turn when `setup.firstTurnDraw` is off. See [Drawing](#drawing) for manual draws.
4. **Next phase** moves on; leaving a phase ends "until end of phase" changes. After the last phase the turn ends ("this turn" changes end, once-per-turn abilities reset, "end of turn" abilities resolve) and passes to the next player who has not lost. **End turn** runs through the remaining phases (so their generation, draws and abilities happen) and passes.
5. **Maximum hand size:** ending the turn is refused while the hand is over the maximum. **Discard** is allowed only then.

A game without phases has one unnamed phase called "Turn".

**Phases skipped on the first turn.** A phase with `skipFirstTurn: "firstPlayer"` is skipped on the match's first turn; with `"everyPlayer"`, on each player's first turn (turns 1 to the number of players). The log says so. The last phase of a turn is never skipped, and at least one phase must happen on the first turn.

## Drawing

`turn.drawPerTurn` is the **draw limit**: how many cards a player draws for their turn. Cards drawn by effects (`cardforge.draw`, Lua) never count against it.

- **Automatic** (`turn.drawMode` missing or `"automatic"`, the default): the cards are drawn when the draw phase starts, as before. Players cannot draw more themselves.
- **Manual** (`"manual"`): nothing is drawn on its own. The active player sends `DrawCard` during their draw phase, one card at a time, up to the limit (0 on the first turn when the first player does not draw). `MatchState.turnDraws` counts them and starts over each turn. When the draw phase ends (Next phase, End turn or "go to phase"), the cards not drawn yet are drawn for them, or skipped when `turn.drawRequired` is `false`.
- The view carries `draw: { mode, limit, left }`, and a player's actions say whether `draw` works now. The table shows a **Draw (N left)** button on the deck and in the turn bar, and clicking the deck draws. In developer matches the old free draw is still there as **Draw extra** (the developer `Draw` command, which ignores the limit).

## Face-down cards

- Each card type has `playFace`: `up` (default), `down` (traps) or `choice` (the player picks). A keyword with `playFace` overrides the card type for every card that has it, also when an effect grants the keyword; several keywords: face down wins, then choice, then face up. `values::play_face` decides.
- `PlayCard` with `faceDown: true` is refused for a card that must be played face up ("Unit cards are played face up"); a card that must go face down goes face down whatever the command says.
- `rules.faceDown.enabled: false` turns face-down play off: every card is played face up. Effects can still turn cards face down.
- **Revealing:** with `rules.faceDown.reveal` (default on), a player may send `Reveal { instance }` on their own turn, when nothing is waiting, for a face-down card they control in a Play zone. It turns face up (setting off "turned face up" abilities) and the log names it. Off: only abilities turn cards face up (for example one with "Can be used while face down").
- Views give each visible card its `playFace`, the actions list each playable card's `face` and the cards the player may `reveal`, and the view says whether revealing is allowed. The card details show Play, Play face down, or both, and **Reveal** for your own face-down cards. Your own face-down cards are drawn dimmed on the table.

**Words for card states.** `rules.terms` (`tapped`, `untapped`, `faceDown`, `faceUp`, each up to 24 characters) are the game's own names for the states. The log then says "Fireball is now Exhausted." instead of "Fireball was tapped.", the view carries `terms`, and the test bench and table use the words on card badges. Empty words keep the defaults.

## Double-sided cards

`GameDef` adds the back side of every card whose back is an other side as a card of its own (`<id>#back`, built by `setup::back::back_card`), and `stays_flipped` lists the cards whose back side stays flipped on zone changes. Flipping (`CardStateKind::Flipped`, through `cardforge.flip` or `SetCardState`) swaps the instance's `card_id` between the two and emits `CardStateChanged { state: flipped, value: to_back }` with the side it flipped from. Moving zones turns it front up after `copied_from` is restored. The views give hidden cards no back data, and the table never draws a back side in a hidden zone. No rule changed for existing games, so `ENGINE_RULES_VERSION` stays as it was. See [mechanics.md](mechanics.md#flipping-double-sided-cards).

## Responding

With **Rules > Responding** on (`turn.responses.enabled`), players can answer each other's actions. Off is the default, and then nothing below happens: the stack resolves on its own, exactly as before. Code: `engine/priority.rs`; tests: `tests/responses.rs`.

- **Speed.** A card type has a speed (`speed`: `normal` or `response`), and so does every activated ability (`trigger.speed`). Normal: on your own turn while nothing is waiting. Response: also whenever you hold priority.
- **Windows.** When something is on top of the stack that nobody has answered yet, the next player after its controller gets **priority**. They may play a Response-speed card, use a Response-speed ability, or `Pass`. Responding puts the new item on top and the passing starts over; priority then goes to the player after the responder. When every player still in the match has passed in a row, the window closes.
- **Resolving** (`turn.responses.resolve`): `oneAtATime` (default) resolves the top item, and the next item gets its own window; `wholeChain` resolves everything that was waiting once.
- **End of a phase.** A phase with `responseWindow: true` opens a window, starting with the player after the active one, before it ends (from Next phase or End turn). After the window, the turn carries on by itself, and End turn keeps going through the remaining phases. A response played there resolves first; the phase then ends without another window. If someone responds in that window, the window opens again once the stack is empty, so the last response can still be answered before the phase ends.
- **Auto-pass** (`turn.responses.autoPass`, default on) passes for a player who has nothing they could use: no Response-speed card in hand that could be played, no Response-speed ability that could be used. It is checked on a copy of the match, so nothing changes. It reveals that the player has nothing, and it does not try every choice of payment cards (a card that can only be paid by picking cards is not seen). Turn it off to always ask.
- While a window is open only `Pass`, the priority holder's responses, `Choose`, `Concede` and developer commands are accepted; anything else is refused with "waiting for Player N to respond or pass".
- **Traps.** An activated ability with `fromFaceDown: true` can be used while its card is face down; using it turns the card face up first (which sets off "turned face up" abilities). Combine it with Response speed and a card played face down.
- **Negate.** `cardforge.negate` cancels the stack entry this ability responds to (each entry records `respondsTo`, the entry under it when it went on the stack, skipping internal "after it is played" entries). Options: only an opponent's (default) or anyone's, only from one card type, and a zone to move its card to. A negated ability shows in the log as "<ability> did nothing: it was negated."
- The view adds `responses`, `priority` (holder and who has passed) and, per stack entry, `respondsTo` and `answered`. A player's view never lists what the other player could respond with.
- Everything stays deterministic: Pass is a recorded command, and replays reproduce response matches.

## Playing a card

`PlayCard { instance, zone, onto, payment, poolPayment, x }` checks, in order (`x` is the X the player picks for a card that uses one; see [X values](mechanics.md#x-values)):

1. The acting player controls the card, it is in their hand zone, and it is their turn (developer matches skip the turn check). With responding on, while a window is open only the priority holder may play, and only Response-speed cards (see [Responding](#responding)).
2. Plays per turn: a card type with `maxPlaysPerTurn` refuses another card of that type once the player has played that many this turn ("you can play 1 Land card per turn, and you already did this turn").
3. The target zone is allowed: the card type's play zones, or any zone with the Play role when the type sets none. The default is the first allowed zone. A full zone (its card limit reached) refuses, unless the card is placed on another (`onto`, evolution).
4. **Summoning requirements**, from the card type and the card's own Summoning requirements field:
   - *Pay a resource*: a fixed amount or the card's own cost (summed over its cost fields, with cost changes from effects). Several payments of one resource add up, and the resource may not go below its minimum.
   - *Have at least*: checked before paying.
   - *Count cards in a zone*: yours, an opponent's or anyone's, filtered by card type and element (any of the card's elements). In a shared zone, a card belongs to its controller.
   - *All / Any / Not*: an *Any* group pays for the first branch that succeeds.
   - *Place on a card*: the card named by `onto` matches a filter (evolution).
   - *Give up cards as materials*: the player controls `count` cards matching a filter (default: in play), other than the card itself. They are the cards named in `materials` on the play command, or the first matching ones when it names none; named cards that no requirement uses refuse the play. When the card is played they move to the condition's zone (default: the owner's discard zone) before the card moves.
   - *Custom*: not checked yet; the play goes ahead and the log says so.
5. The **element cost**, paid the card type's way: pools, sacrifice, attached cards, count only or custom (see [mechanics.md](mechanics.md)).

When something fails, the error lists every unmet condition in words, for example `Pay the Energy cost: needs 3 Energy to pay (has 2)` or `Control a Unit: needs at least 1 Unit card in your Field (there are 0)`. Otherwise the costs are paid, the card moves to the zone and a `CardPlayed` event follows. Its "when played" abilities then trigger, and a card type with *after play* moves the card on once they resolved.

## After every action

Abilities, the stack and choices run here too; the full order is in [mechanics.md](mechanics.md#resolution).

1. **State checks** (`stateChecks` in the rules): a card in a Play zone whose number field is at or below a value moves to a zone, for example "health at or below 0 moves to the discard pile". Checks repeat until nothing moves, at most 100 rounds.
2. **Win conditions:** a resource at or below a value loses, at or above wins. A **condition** win rule (`{ type: "condition", condition, result: "win" | "lose", description }`) is checked for each player with that player as "you" (the condition editor's "match" mode: resource amounts, card counts, pools, whose turn, the phase, custom Lua conditions; nothing is paid and no card is "this"); the description, or the condition in words, is the reason. Condition rules are not checked before the first turn. Drawing from an empty deck loses when the rules have that condition (checked at the draw). A **turn limit** (`{ type: "turnLimit", turns, resourceId }`) is checked when a turn ends: once `turns` turns have ended, the match ends and the player with the most of the resource wins (nobody on a tie or without a resource). Custom win conditions described in words are not checked (see known issues).
3. **End of match:** when a player has won, when only one player is left in a game of two or more, or when no player is left.

## Developer test matches

`developer_mode: true` is the hotseat testing mode from the project instructions. It allows either player to act at any time, the all-seeing `Viewer::Developer`, and these commands (also while a response window is open): `Draw`, `MoveCard`, `Shuffle`, `AdjustResource`, `AdjustPool` and `SetValue` (a `null` value restores the printed value). Outside developer mode these commands and the developer view are refused.

## The test bench

The **Test bench** screen runs one developer match on the open project (`engine::bench`). Pick a saved deck for each player (made in the Deck Builder, see [decks.md](decks.md)), optionally a seed and who goes first, and start. Decks that break the deck rules are refused unless "Allow decks that break the rules (testing)" is ticked. The choices are remembered per project on this computer. The app keeps one bench match per open project; closing the project ends it.

- **Acting as** picks the player whose commands the buttons send; **Switch side** flips it, and **Follow the turn** moves it to the active player (or the player who must choose) after each command.
- **See everything** uses the developer view; **See as Player N** uses that player's own view, so hidden information can be checked exactly as a player would see it.
- Both players' zones are drawn with the project's own templates and in-match values. Clicking a card shows it larger with its keywords, changed values and counters, and offers Play (with zone, "on top of" and pay-with-cards options), Discard, its activated abilities, and developer tools (move to any zone, set a value).
- Resources and element pools have − and + buttons; decks have Draw and Shuffle.
- A pending choice appears above the table: tick options in the list or click the cards themselves, then Confirm.
- With responding on, a Respond panel says who may respond and to what, with a Pass button. **Follow the turn** also follows priority. Response-speed abilities are marked "(response)", and the stack shows what each entry responds to.
- "Waiting to resolve" lists the stack (top first) and the log lists every event, newest first.
- A refused command is shown as a message and changes nothing (`BenchView.error`).
- **Restart** replays the same cards and seed on the project as it is now, so edited cards and effects are picked up. **New match** returns to the setup.
- Abilities that use a custom effect that cannot run are listed at the top, from the same report as the Effects screen.

### Undo, history and replays

The bench's views carry `tools` (`BenchTools`; the game table's views leave it out): the `history` of accepted commands (each with its player, its command type and `logEnd`, the log's length after it, so the screen can name a step by its log lines), `startLog`, `redo` (how many undone commands can be played again) and, when looking back, `step`.

- **Undo** (`Bench::undo(steps)`) rebuilds the match from its setup with all but the last `steps` commands, on the same game definition the match is using (not the project as it is now), so the result is exactly the earlier state. Matches are deterministic, so this is exact; it costs one replay of the match. The removed commands go on a redo stack.
- **Redo** applies the next undone command again. Any other accepted command, a restart or opening a replay clears the stack.
- **Looking back** (`Bench::view_at(step, viewer)`) builds a separate copy of the match after `step` commands and returns its view; the match itself does not change. The copy is kept, so stepping forward applies one command at a time and only stepping backwards replays from the start. A player's view of an earlier step hides what that player could not see then. "Continue from here" in the screen is an undo of the steps after it.
- **Replays** are `matches/replays/<timestamp>.json` in the project (`ReplayFile`: format, name, saved time and the `MatchRecord`). Opening one replays it on the project as it is now; if a command is refused because the game changed, the match stops before it and the view's `error` says which step and why. File names other than plain `name.json` are refused.

App commands: `start_test_match`, `test_match_view`, `test_match_command`, `test_match_ai_step`, `restart_test_match`, `end_test_match`, `demo_decks`, `test_match_undo`, `test_match_redo`, `test_match_view_at`, `save_test_replay`, `list_test_replays`, `delete_test_replay`, `open_test_replay`.

The **replay theater** (`engine/theater.rs`) opens any match record on a copy of its own: `Theater::open` replays it once for its length, the step each turn starts at, and whether it ends as recorded; `Theater::view(step, viewer)` is `view_at` with nothing left to press and the talk lines heard so far. Commands (Homebrew and Player): `open_theater`, `theater_view`, `close_theater`.

## The game table

**Game Studio** (`/game`, `routes/GameTable.tsx`) is where a game is played. It runs one match per open project, separate from the test bench match (`AppState.table`), on the same engine and `Bench` wrapper. `BenchSetup.developer` picks the mode; it defaults to `true`, so older callers still get a developer match.

- **Two players, one device** (`developer: false`): a normal match. The engine refuses the developer view and developer commands, so each player only ever receives their own view. `BenchView.toAct` names who must act now (the player choosing, else the player who may respond, else the active player). When it is not the player at the device, the table shows only a "Pass the device to Player N" screen; nothing private is on screen until that player presses "I'm Player N, show my cards". Opening the screen on a running match also starts at that screen.
- **Developer testing** (`developer: true`): the hotseat testing mode with every tool of the test bench (acting player, follow the turn, see both hands, draw, adjust resources, move cards, set values), plus a seed and decks that break the rules.
- The player at the device sits at the bottom; the other players' sides are mirrored at the top, and shared zones and the stack are in the middle. Each side has a playmat with play zones in the middle, piles in a side column, and the hand at the player's edge. Zones show as a pile (top card or card back, and a count), a row, or a fan. All of this comes from the game rules' table settings (see [game-setup.md](game-setup.md#table)); zones are placed by role when nothing is set.
- With a designed layout (`rules.table.mode: "free"`), the table is a 16:9 surface with zones, layers and player info where the creator placed them in the table designer; the viewer's zones use their boxes and the first other player's zones the mirror of them (or their own boxes). With more than one opponent, each opponent gets a seat across the top: their side of the design is shrunk into a slot of its own, side by side, with their player info. The Play screen and the designer canvas draw through the same `table/TableRenderer.tsx`.
- A card dragged from a hand can be dropped on a zone it may be played to (the type's play zones, else play-role zones). The drop sends the same `playCard` command as the Play button; payment cards and "on top of" are still picked in the card details. Dragging uses pointer events, not HTML5 drag and drop (`table/TableRenderer.tsx`): a press that moves 6 pixels starts a drag, the zone under the pointer is found with `elementFromPoint` and told with a `cf-card-drop` DOM event, and Escape cancels. It works the same with a mouse, a pen and a touch screen, in WebView2 and WebKitGTK, and does not depend on Tauri's file drop (which stays off).
- **Paying from pools automatically**: the pool payment method has `autoTap` (`{"method": "pool", "autoTap": true}`). When the pools cannot pay an element cost, `payment::plan_auto_taps` looks for the player's untapped cards with an activated ability whose only cost is tapping, with no condition and no targets, and whose single step is `cardforge.modify-pool` adding a fixed amount (a number or a keyword value) of a fixed element or `{"$element": "this"}` to the controller. Single-element cards are used first, specific elements before "any". The plan taps them (marking "once per turn" abilities used), adds what they make to the pools, and pays; the log notes each card. The actions list uses the same check, so such plays are offered and can be dragged. Nothing is tapped when the pools already pay, or when the player chose how to split an "any" cost.
- The turn bar lists the phases with the current one highlighted, with Next phase and End turn (only for the active player, and not while a choice or a response is pending), Concede, Restart and New match. Choices, the Respond panel, card details and the log sit beside the table, reusing the test bench pieces.

App commands: `start_table_match`, `table_match_view`, `table_match_command`, `table_ai_step`, `restart_table_match`, `end_table_match`, `saved_table_match`, `resume_table_match`, `discard_saved_table_match`.

## Ready for online play

The table is built so online play (Phase 8) can be added without changing it:

- **Actions**: a player's own view carries `actions` (what they may do now: playable cards with their zones, usable abilities, Pass, Next phase, End turn, choose, concede). Each entry is checked by running the real command on a copy of the match (`engine::actions`). In hotseat, the table's buttons and drag targets come only from this list.
- **Versions**: every view has `version` (accepted commands so far). The table sends it back with each command; `Game::apply_at` refuses a command chosen on an older view (`EngineError::Stale`) and changes nothing.
- **Spectators**: `Viewer::Spectator` sees public zones only, no face-down cards, no choice options.
- **Seats** are separate from decks (`MatchSetup.seats`: a name now, a player key online). Names show on the table; a seat with no name is "Player N".
- **Looks**: `seats[i].prints` (and `secondaryPrints`) say how many copies of a card are which foil or version ([cards.md](cards.md#versions)). When a match starts, the engine picks which copies by chance, from a random stream of its own, so the match is the same with or without them and nothing tells where in the deck a copy is. `CardView.print` is only sent with a card its viewer can see. No rule reads it.
- **Computer seats**: `seats[i].ai` (`easy`, `medium`, `hard`) seats the computer opponent. The engine ignores it; `Bench` runs the AI, which sends ordinary commands (`table_ai_step`, `test_match_ai_step`). See [ai.md](ai.md).
- **Records** carry `rulesVersion` (`ENGINE_RULES_VERSION`, bumped when old records would replay differently) and, for published games, `packageHash`.
- **Leaders**: `MatchSetup.leaders` names each player's leader card (games with a leader rule; see [decks.md](decks.md)). It is placed in the leader rule's starting zone (else the hand) before the decks are shuffled, and `MatchState.leaders` remembers which instance it is. With "can be played from there" on, the leader can be played from that zone while it is in it; the player's playable cards include it. Views mark it with `leader: true`. Matches without leaders replay exactly as before. When the leader rule's "Leaders can set player stats" is on, a leader card's own stats (see [decks.md](decks.md#leader-stats)) set that player's starting resources, per-turn gains and maximums, starting hand, draws per turn and extra deck cards; `GameDef.leader_stats` holds them by card id, and nothing changes for games with the switch off.
- **Always ask**: `MatchSetup.always_ask` turns auto-pass off for one match, so every player is asked at every response window (an online table can force this so a pause never reveals an empty hand).
- **Saved matches**: the table's match record is written to `matches/table.json` after every accepted command; Game Studio offers to resume it.
- **One connection**: the UI talks to a match only through `MatchConnection` (`ui/src/table/connection.ts`: start, view, send, restart, end). The table and the test bench each have one; online play adds a third. The hotseat hand-over screen is the same `WaitingScreen` that will show "Waiting for Player N" online.
- **Determinism**: Lua run by the engine has no wall-clock limit, only the instruction budget and memory cap.

## Hidden information

Players only receive a `MatchView`, built by `engine::view`:

- A zone's cards are listed only if the viewer may see them: public zones to everyone, owner-only zones to their owner, hidden zones to nobody. Otherwise only the count is given.
- Log events about a card the viewer may not see lose the card's number and identity ("Player 2 drew a card.").
- The random generator's state is never in a view, so future shuffles cannot be predicted.
- The stack and a pending choice are shown with the same rules; only the chooser sees a choice's options.

A test checks that no instance number or card identity from the opponent's hand or deck appears anywhere in a player's view.

## Commands and events

Commands and events are tagged JSON (`{"type": "playCard", "instance": 12, "zone": null}`), so records can be saved and sent over a network. The full lists are in `engine/types.rs`. Every event has a sentence in the log (`engine::view::describe`).

`effectApplied` is sent each time a resolving ability runs an action (source card, ability, action, targets). It lets the table play [visual effects](visual-effects.md). It is redacted like other events, and it is hidden from the log people read.

## Tests

`crates/cardforge-core/tests/mechanics.rs` covers abilities (see [mechanics.md](mechanics.md)). `tests/responses.rs` covers responding: games with responses off are unchanged, an Instant negates a Spell, passing lets it resolve, normal-speed cards and abilities are refused in response, a quick ability answers damage, a trap springs from face down, both resolving styles, end-of-phase windows with and without auto-pass, "negate" options, replays and hidden information. `crates/cardforge-core/tests/engine.rs` runs matches on the demo game: setup, phases, generation and draws, the draw phase setting, paying costs, every requirement kind with readable failures, zone limits, state checks and their validation, resource and empty-deck win conditions, hand size, conceding, developer-only commands, hidden information, visibility after playing, replays (including through JSON), match setup errors, and a game with no phases or resources and a shared play zone. It also covers the bench (refused commands, restarts), the demo decks (complete, one legendary each, playable) and the demo combat (Units tap to attack and arrive tapped unless Swift, Pyra, Stone Brute's and Nerissa's subtype auras). Most of these tests turn the demo back into an Energy game (`Fixture::new`); the demo as it ships (`Fixture::demo`) is tested with lands that pay for cards, one land a turn, a dual land, and blocking. `tests/lands.rs` covers card type innate abilities, plays per turn, "tap after it resolves", "using an ability taps the card" and "one of this card's elements".
