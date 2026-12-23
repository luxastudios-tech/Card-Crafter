# Mechanics: abilities, effects and element costs

Status: **Phase 5 complete** (milestone 5: effect test bench). Abilities are built in the app with the visual editor (below) and played out on the Test bench ([engine.md](engine.md#the-test-bench)). Custom Lua effects run as ability steps, custom requirements and conditions, and custom element payments; see [scripting.md](scripting.md).

Code: `crates/cardforge-core/src/setup/ability.rs` (the data), `src/effects/` (the built-in effect catalog and validation), `src/engine/{abilities,effects,conditions,values,payment}.rs` (running them). Tests: `crates/cardforge-core/tests/mechanics.rs`.

## Abilities

An ability is structured data, never text. It lives on a card (a field of the new **Abilities** kind) or on a keyword (its **behavior**).

```json
{
  "id": "zap",
  "name": "Zap",
  "trigger": {"event": "played"},
  "condition": {"type": "cardCount", "zone": "field", "owner": "opponent", "cardTypeId": "<unit type id>", "count": 1},
  "targets": [{"key": "victim", "filter": {"owner": "opponent", "cardTypeId": "<unit type id>"}}],
  "steps": [{"do": "effect", "effect": "cardforge.damage", "params": {"amount": 3, "field": "health"}, "target": "victim"}]
}
```

This is the example from the project instructions: when this card is played, if the opponent controls a Unit, deal 3 damage to one enemy Unit.

| Part | What it does |
| --- | --- |
| `trigger` | Activated abilities also have a **speed** (`normal`, or `response` for "quick effects" usable in response) and `fromFaceDown` (a trap: usable while face down, which turns the card face up); see [Responding](engine.md#responding). When it happens: `played`, `entersZone`, `leavesZone`, `drawn`, `destroyed` (Play zone to Discard zone), `turnedFaceUp`, `flipped` (a double-sided card flips), `turnStarts`, `turnEnds`, `phaseStarts`, `valueChanged`, `counterChanged`, `dealsDamage`, `damaged`, `attacks`, `blocks`, `blocked`, `resourceChanged`, `activated` (a player uses it, optionally once per turn, with a cost) or `ongoing` (always applies while the card is in a zone). Card events take a `source` filter: this card (default), my cards, opponents' cards or any card, optionally by type, element, keyword or `tag` (a word in one of the card's tag fields, such as a subtype "Treasure"; case-insensitive). A token made by "Create a token" sets off its own `played` abilities (so "this enters tapped" works on tokens) and every matching `entersZone` ability; other cards' `played` abilities do not fire for it, since making a token is not playing a card. See [Where abilities work](#where-abilities-work) for `worksIn`. |
| `condition` | Checked when it triggers or is activated. Every summoning condition works here, plus: a card's value compared to a number, has a keyword, has a tag (`hasTag`, such as a subtype; case-insensitive), has an element, is in a zone, whose turn it is, which phase it is, a card is tapped or face down (`cardState`), an element pool has at least an amount, and an element relation between two cards ("Fire is *strong* against that card", every pair of elements by default or only the first element). |
| `cost` | Activated abilities only: resources, elements and `tap` (tap this card; it must be untapped). Elements are paid the card type's way (see below). |
| `targets` | Named groups of cards or players: a filter (zone, whose, type, element, keyword, a specific card, a tag, a value test, tapped or untapped, face down or up, not this card, and an optional **only if** condition, see [below](#only-if-comparing-a-target-with-this-card)), how many (`min` to `max`) and who picks: the controller, an opponent, at random (seeded) or all that match. |
| `steps` | `effect` (run an effect on a target), `if` (a condition with `then` and `else` steps), `forEach` (run steps once per target, which the steps call `each`), `coinFlip` (`heads` or `tails` steps, decided at resolution with the match's seeded random generator and logged), `may` ("you may", optionally with a cost) and `chooseOne` (a player picks one of 2 to 6 labelled options). See [Decisions](#decisions-you-may-and-choose-one). `rollDice`, `randomTable`, `repeat`, `later` and `remember` are [described below](#dice-random-tables-repeats-later-and-remembered-choices). |

Names a step can use as its target (`candidate` only exists inside a filter's "only if"): a target group's key, `this` (the ability's card), `controller`, `opponent` (every opponent still playing), `trigger` (the card the event was about), `triggerPlayer` and `each`. Without a target, card effects act on `this` and player effects on `controller`.

Parameter values can be numbers or text, `{"$param": "amount"}` (a keyword's value on this card) or `{"$field": "power", "of": "this"}` (a card's current value).

Validation runs when a card or keyword is saved: unknown effects, wrong parameter types, unknown target names, missing references and limits (20 abilities per card, 50 steps, 6 levels of nesting, 6 target groups, at most 20 targets per group) are refused with a message. Ongoing abilities may only use effects that make lasting changes and cannot ask for choices.

## The visual editor

Abilities are built in the card editor (any field of the **Abilities** kind) and in **Game setup > Keywords > Behavior**. Code: `ui/src/effects/`.

Each ability has four blocks:

| Block | What it sets |
| --- | --- |
| **When** | The trigger: played, enters or leaves a zone, drawn, destroyed, start or end of a turn, start of a phase, a value or resource changes, activated (with a cost and "once per turn"), or ongoing. Card triggers pick which card: this card, one of yours, one of your opponent's, or any, narrowed by type, element, keyword and **tag or subtype**. Triggers that are not about this card also have **Works while this card is in** (default: any play zone). |
| **If** | An optional condition, built with the same condition editor as summoning requirements. Conditions about a card can name this card, the card that triggered the ability, a target group, or "each" inside a for-each. |
| **Choose** | Target groups: cards matching a filter (zone, whose, type, element, keyword, a value comparison, not this card, and **Add "only if"**) or players, with a count range and who picks (you, your opponent, random, all that match). |
| **Do** | Steps: an effect, an if/otherwise branch, or a for-each over a target group. Each effect's settings form is generated from its parameters (numbers with limits, choices, card values, zones, resources, elements, keywords, card types, project cards, durations, card references). Numbers and text can also come from **the keyword's value** (`$param`) or **a card's value** (`$field`). |

Under the builder, a **plain-language preview** reads the ability as a sentence, for example *"When this card is played, if your opponent controls a Unit: deal 3 damage to one enemy Unit."* **Use the preview as text** copies it into the ability's card text, which the creator can then reword. Closed abilities show their text or preview.

The editor offers only what fits: ongoing abilities get built-in modifier effects and "all that match" targets, condition places get condition effects, and an effect that is missing, broken or of the wrong kind is shown with a warning instead of disappearing. The core validates every ability again when the card or keyword is saved and names the problem.

The **Effects** screen lists every effect the editor offers (built-in and Lua, with their settings), effects that cannot be used and why, the custom effects this project uses with their warnings, and buttons to reload effects, accept a new version and copy an installed effect into the project.

## Where abilities work

A triggered ability about its own card ("when this card is played") works wherever the card is. Every other triggered ability (about other cards, turns, phases or resources) works only while its card is in a play zone, unless the ability names another zone with `worksIn` (**Works while this card is in** in the editor). That is how a leader in a Leader zone, or a card in the discard pile, reacts to the game:

```json
{
  "trigger": {"event": "played", "source": {"who": "mine", "tag": "Treasure"}},
  "worksIn": "command",
  "targets": [{"key": "spell", "filter": {"zone": "spellbook", "owner": "self", "cardTypeId": "<Spell>"}, "chooser": "random"}],
  "steps": [{"do": "may", "key": "cast", "steps": [{"do": "effect", "effect": "cardforge.play-card", "target": "spell"}]}]
}
```

"When you play a Treasure, you may cast one spell from your spell book at random" (the spell book being a secondary deck's zone). With `worksIn` set the ability works only in that zone, not in play. Activated and ongoing abilities name their zone in the trigger instead (`zone`), so `worksIn` is refused on them.

## "Only if": comparing a target with this card

A card target group's filter can carry a `condition`: any ability condition, with `all`/`any`/`not` groups, that every card must also meet to be offered. Inside it, **`candidate`** ("the card being chosen" in the editor) names the card being looked at, and `this`, `trigger` and target groups chosen earlier keep their usual meaning. So a filter can compare the possible target with the card using the ability, which the plain filter fields cannot.

```json
{"key": "defender",
 "filter": {"zone": "field", "owner": "opponent", "cardTypeId": "<unit type id>",
   "condition": {"type": "any", "conditions": [
     {"type": "not", "condition": {"type": "hasKeyword", "subject": "candidate", "keywordId": "<flying id>"}},
     {"type": "hasKeyword", "subject": "this", "keywordId": "<flying id>"},
     {"type": "hasKeyword", "subject": "this", "keywordId": "<ranged id>"}]}}}
```

This is **Flying** in the demo: an enemy Unit with Flying can only be picked by an attacker with Flying or Ranged. The block choice uses the mirror image (`this` is the attacker, `candidate` the possible blocker). The rule lives in the targets of the Unit type's attack and block abilities, so every Unit follows it, and the Flying keyword itself needs no behavior. The same pattern gives "can only be blocked by Units with more Attack" (`valueCompare` on `candidate`), "can't be targeted by Shadow cards" (`hasElement` on `this` inside `not`), or "only Units that share an element with the first target".

- The game only offers cards that pass, both in the table's actions and when the ability is used; an attack with no allowed target cannot be activated. Chosen targets are checked again when the ability resolves, like every other filter part.
- A custom Lua condition inside "only if" receives the candidate as its target (`ctx.targets[1]`).
- Not allowed there: "pay a resource", "place on a card", `each`, the group's own name and later groups. `candidate` is reserved, so no target group or decision can use that name.
- The preview reads it as "one enemy Unit (only if not (it has Flying) or this card has Flying or this card has Ranged)".

## Keywords with values

A keyword can declare **parameters**: number, text, choice, element, resource or card type, each with an optional default, minimum and maximum. Its behavior uses them through `{"$param": key}`. A card gives the values in two ways:

- in a keyword field, as `{"id": "<keyword id>", "values": {"amount": 2}}` (a plain id uses the defaults), or
- in its text, after the keyword's name: `{Cheaper 2}`. Values are read in the order of the parameters.

So "Cheaper" can be an ongoing ability in the hand that lowers the card's Mana cost by `amount`: one card with `{Cheaper 1}` costs 1 less, another with `{Cheaper 2}` costs 2 less.

## X values

X is a value worked out when a card is played, for "pay X", "deal X damage" and "a Unit with X Attack and X Health".

- **Where X can go:** any number field (Attack, Health) and any amount of a cost or element cost can be `"X"`. Before the card is played, numbers read 0 and the card shows a circled X; once it is played, its X is fixed (`CardInstance.x`) and its X fields read as that number until it changes zone. `[icon=X]` in card text draws the circled X.
- **How X is worked out:** a field of the **X value** kind on the card (`{"source": "choose" | "count" | "resource" | "pool", "min", "max", "filter", "resourceId", "elementId"}`):
  - *choose* (default, also when the card has no X value field): the player picks X when playing (`PlayCard { x }`), from `min` (default 0) to `max` (default 99) and no more than they can pay. The actions list gives the range that can be paid now (`play[].x = {min, max}`); the table's card panel has an X box, and a card dragged onto the table uses the most X it can pay. The computer opponent pays the most X it can.
  - *count*: the number of cards matching a filter (whose: relative to the player) when it is played, such as "X is the number of Fire cards in your discard pile".
  - *resource* / *pool*: the player's amount of a resource or of an element pool.
- **Costs with X:** X is added to the cost before summoning requirements and the element cost are checked, so "X Fire" or "X Energy" is paid like any other amount, and cost changes apply after it.
- **Abilities read X:** a number setting can be `{"$x": "this"}` (or another card name: that card's X), or `{"$x": "ability"}` (the X paid for this ability, else its card's X). In the editor: **From: X**.
- **Pay X for an activated ability:** `cost.x = {"resourceId" | "elementId", "min", "max"}` adds X of a resource or an element (or "any") to the ability's cost; the player picks X when using it (`Activate { x }`) and the steps read it as `{"$x": "ability"}`. The actions list gives the range (`activate[].x`).
- **Counting cards:** a number setting can also be `{"$count": <card filter>}`, the number of matching cards (whose: relative to the ability's controller) when the step runs. In the editor: **From: A number of cards**. Ongoing abilities recount after every action: first the ones that change who controls cards, then the ones that give or remove keywords, then the rest, so the result never depends on the order cards came into the match in.

## Changing costs

`cardforge.modify-cost` makes cards cost less or more: one resource, one element, **all elements** (`"element": "all"`, every element of the cost, "Any" included) or, with neither, every resource cost. Its amount can be a counted value, so "for each Pirate you control, this card costs 1 less Water" is an ongoing ability in the hand with amount `{"$count": {"owner": "self", "tag": "Pirate"}}`.

Aimed at **players** instead of cards, it changes what their next cards cost (`PlayerState.costChanges`): "the next card you play costs 2 less Earth". **Cards it applies to** (`uses`, default 1; 0 for every card until the duration ends) counts down each time it lowers or raises a played card's cost, and **Only cards of this type** limits it to one card type. Durations work as for card changes.

A cost field also reads as a number: the card's whole cost (resources and elements, with its cost changes), so filters, "a card's value" and value conditions can compare and use a card's cost.

## Decisions: "you may" and "choose one"

Two steps let a player decide what an ability does. Both are answered while the ability is being prepared, after its targets are chosen and before it goes on the stack, the same moment targets are chosen.

```json
{"do": "may", "key": "pay", "prompt": "Pay 2 to draw a card?",
 "cost": {"resources": {"<mana id>": 2}},
 "steps": [{"do": "effect", "effect": "cardforge.draw"}],
 "else":  [{"do": "effect", "effect": "cardforge.counter", "params": {"name": "declined", "amount": 1}}]}

{"do": "chooseOne", "key": "mode", "chooser": "controller",
 "options": [{"label": "Deal 2 damage", "steps": [...]}, {"label": "Draw a card", "steps": [...]}]}
```

- **`may`**: the controller answers yes or no. With a `cost` (resources and elements, like an activated ability's), yes pays it at once; when the cost cannot be paid the answer is no without asking, and the log says why. Element costs are paid the card type's way without choosing cards, so payment methods that need picked cards (sacrifice) count as unpayable here. `else` runs on no.
- **`chooseOne`**: `chooser` is `controller` (default), `opponent` or `random` (seeded, logged). Only the chosen option's steps run. An option may have no steps ("do nothing").
- `key` names the decision (a-z, 0-9, _). It must be unique in the ability and differ from target names; the editor fills it in.
- Decisions at the top level of an ability, and inside each other (a "you may" inside an option is asked only if that option is chosen), are answered before the ability goes on the stack. Ongoing abilities cannot ask.
- Decisions inside `if`, `forEach` or a coin flip are asked **while the ability resolves**, when the step is reached ("deal 1 damage; if the target survived, you may draw a card"). Inside `forEach` each target gets its own answer, and the question names the target. Such a "you may" cannot have a cost. How it works: the match goes back to just before the ability resolved, the player answers, and the ability resolves again with the answer; the engine is deterministic, so everything up to the question happens the same way, once. A "choose one" chosen at random is picked on the spot.
- In the match, a decision is a choice like a target choice (`Choose { options: [index] }`): for "you may", 0 is yes and 1 is no; for "choose one", the option's index. The chooser's view lists the options as labels.
- Answers are stored on the stack entry, so replays and the state hash include them.

## Dice, random tables, repeats, later and remembered choices

Five more steps. All need a normal (not ongoing) ability, all are decided by the engine with the match's seeded generator, and all are logged.

```json
{"do": "rollDice", "key": "roll", "count": 2, "sides": 6, "plus": 1, "keep": "highest"}
{"do": "randomTable", "key": "row", "rows": [
  {"label": "Gold", "weight": 3, "steps": [...]}, {"label": "Trap", "weight": 1, "steps": [...]}]}
{"do": "repeat", "key": "time", "times": 3, "steps": [...]}
{"do": "repeat", "until": {"type": "result", "key": "roll", "comparison": "atLeast", "value": 6}, "max": 20, "steps": [...]}
{"do": "later", "when": {"event": "turnStarts", "whose": "self"}, "steps": [...]}
{"do": "remember", "key": "color", "what": {"kind": "element"}}
```

- **`rollDice`**: 1 to 50 dice of 2 to 1000 sides. `keep`: `all` (added up, the default), `highest` or `lowest`; `plus` is added after that.
- **`randomTable`**: up to 20 rows; `weight` (1 to 1000) is the row's share of the chance. With a `key`, the number of the row drawn (1 for the first) is a result.
- **`repeat`**: `times`, `until` (a condition, checked after each time, and before the first with `checkFirst`) or `ask` (the controller may go again after each time). `max` (20 unless set, never over 100) stops the last two. With a `key`, the number of the current time is a result. Repeats inside repeats share a limit of 2000 rounds for one resolution, and the log says when it is reached.
- **Results.** `{"$result": "roll"}` works wherever a number does in the same ability, and the condition `result` compares one. The checker refuses a name no step makes. A result that was not made yet is 0.
- **`later`**: `event` is `turnStarts`, `turnEnds` or `phaseStarts` (with `phase`), `whose` is relative to the ability's controller, `skip` lets that many moments pass first and `times` makes it happen on several in a row. The steps then go on the stack as an ability of their own and still know the targets, results and X from when they were scheduled. A target that moved zones is no longer there, except for a card the same ability moved, so "remove it, then return it at the start of your next turn" works. They wait in `MatchState.scheduled`, happen even when the card that made them is gone, and are dropped when their controller is knocked out. `MatchView.later` lists them; the card's name is left out for a player who may not see it.
- **`remember`**: the ability's card keeps something under a name: `targets` (a target group, a card or a player), an `element` or `cardType` (from `options`, or any), a `number` (`min` to `max`), a `value` worked out now, or `nothing` to forget it. For a picked one, `chooser` is `controller`, `opponent` or `random`. Any ability of that card can then use it:
  - as a target, `memory:<name>`;
  - as a value, `{"$memory": "<name>"}` (a number, element or card type);
  - in a filter or a trigger's source, `"memory": {"key": "<name>", "sameName": false}`; `sameName` makes every copy of a remembered card match;
  - in the conditions `remembers` and `matchesMemory`.

  Memory is kept while the card stays in play and when it leaves, and cleared when the card comes into play again. A remembered card that changed zone is no longer matched as a target. `CardView.memory` shows it in words, for cards the viewer may see.

## Bids and votes

```json
{"do": "bid", "key": "bid", "resource": "<id>", "who": "any", "secret": true, "min": 1, "allPay": false,
 "tie": "random", "then": [...], "else": [...]}
{"do": "vote", "key": "vote", "who": "any", "secret": false, "tie": "controller",
 "options": [{"label": "Peace", "steps": [...]}, {"label": "War", "steps": [...]}]}
```

- Players are asked in turn order, starting with the ability's controller. Each question is a decision of the resolving ability (see [Resolution](#resolution)), so a match replays the same.
- **`bid`**: no player bids more than they have, and passing is always allowed. The highest bid wins; `tie` is `random`, `controller` (the first of them in the order they were asked, so the ability's controller goes first) or `nobody`. The winner pays; with `allPay` everybody pays their own bid. In `then`, the target `<key>` is the winner, `<key>_others` the other bidders and `{"$result": "<key>"}` the winning bid. `else` runs when nobody wins.
- **`vote`**: the option with most votes runs. In its steps, the target `<key>` is the players who voted for it and `{"$result": "<key>"}` how many.
- **Secret answers** are never in another player's view, the log or the computer opponent's knowledge until all are in. The engine marks them in `StackEntry.secrets`, and the AI plans with random guesses in their place.

### Secret picks

`secretPick` asks every player in `who` for an answer nobody else learns until all have answered. `pick.kind` is:

- `option` with `options`: the steps of an option run once for every player who picked it, with that player as `each`. `{"$result": "<key>"}` is how many different options were picked.
- `number` with `min`, `max` (at most 50 apart) and `lowest`: `each` runs once per player with that player as `each` and their number as the result. In `then` the result is the sum, `<key>` is whoever picked the highest (or lowest, with `lowest`) and `<key>_others` the rest.
- `card` with `filter` and `optional`: the player's own cards in the filter's zone, or their hand. `each` runs once per card with the card as `each`. In `then`, `<key>` is every picked card and the result how many.

## Secret phase

A phase with `secret: {cards, order, lowest}` lets every player place cards at the same time (`MatchState.secret`). While players are picking, `playCard` places a card instead of playing it, `takeBack` takes one back and `pass` means the player is ready. A card can only be placed when it could be played after the player's other placed cards. The cards stay in their owner's hand, and other players' views only carry how many there are. When nobody is picking, the cards are played one at a time through the normal play command, each after everything the last one set off has resolved. The order is one card per player in turn order, or by the number field `order`, highest first unless `lowest` is set. A card that can no longer be played stays where it is.

## Teams

`rules.teams` holds `seats` (the team of each player), `names`, `turns` (`alternate` or `together`), `shared` (resources a team has one amount of) and `seeHands`. The owners `ally` and `team` and the step targets `yourAllies` and `yourTeam` name teammates, and `opponent` is everyone on another team. In a shared turn `activePlayer` is the teammate acting now, and the command `handOver` lets another one act. A change of a shared amount is told once in the log, for one member, and counts as a change of each member's own amount (`GameDef::owners_of`). The turn moves on when every teammate has ended the phase or the turn.

## Match-wide states

`rules.states` lists them. Each has values or is a number (`min`, `max`), a `start`, an optional `advance` (`every` turn or round, `by`), `abilities` that always work, and abilities for each value that work only while the state has it. These abilities have no card of their own; "you" is the player an event is about, or else the active player.

- Step: `{"do": "setState", "state": "weather", "change": {"kind": "value", "value": "rain"}}`. The change can also be the next value, a random one, a number, or an amount to add.
- Trigger: `{"event": "stateChanged", "state": "weather", "value": "rain"}` (or `reaches` for a number).
- Condition: `matchState`. Value: `{"$state": "threat"}`.

`MatchView.states` has them for every player. Projects without states are unchanged.

## Markets

`rules.markets` lists them (see [Markets](user-guide.md#markets)). A market's row and deck are two shared zones. Its cards are marked `common`: owner and controller mean nothing, "mine" and "opponent's" filters do not match them, and they cannot be used, discarded or sacrificed. `Command::Buy` checks the phase, the limit and the price, pays, and moves the card to the buyer, who then owns it. An effect that puts a common card into a player's zone gives it to that player. Buying is logged as `cardBought` and sets off `{"event": "bought"}` abilities.

## Shared abilities

`rules.sharedAbilities` holds them. A card, card type or keyword that uses one has its own full copy with `"link": "<shared id>"`, so the engine, exports and published games need nothing new. Saving a shared ability rewrites every linked copy in one transaction. An import or an old version of a card brings a copy that may differ; the shared ability wins the next time it is saved.

## Innate abilities of card types

A card type can have abilities of its own (`abilities` on the card type, edited under **Innate abilities**). Every card of that type has them, after its own abilities and before its keywords' behaviors; on the stack they come from the card type (`AbilityOrigin::CardType`). They use the same editor, triggers, costs, targets and steps as card abilities, and cannot use keyword values. A face-down card keeps only the innate activated abilities marked "can be used while face down".

- `abilitiesTap: true` makes every activated ability of a card of this type tap the card (as if each had "tap this card" in its cost).
- `restrictions.maxPlaysPerTurn` limits how many cards of the type each player may play per turn (`PlayerState.playsThisTurn`, cleared when a turn starts). Effects that summon or move cards do not count.
- A type's own abilities may name the type itself (Units attacking Units) without stopping the type from being deleted.

**One of this card's elements.** An element setting can be `{"$element": "this"}` (or another card name: `trigger`, a target key). It becomes that card's element when the ability resolves. When the card has several elements, its controller picks one before the ability goes on the stack (the choice is stored as the decision `$element:<card name>`). A land is a card type with the innate ability "Tap: change an element pool, add 1 of this card's element to you".

**Select element.** An element setting can instead offer a list: `{"$chooseElement": ["<element id>", ...]}`. In the ability editor, pick **Select element** in the element list and tick a checkbox for each element to offer (in a pool setting, the colorless pool can be ticked too, stored as `any`). The list does not depend on the card's own elements, so a Light card can say "add 1 Fire, Water or Earth". The controller picks one before the ability goes on the stack (no question when only one element is ticked); every setting in the ability that offers the same list uses the same pick (the decision `$chooseElement:<ids>`). Tapping automatically to pay a cost counts such a card as able to make any of its listed elements. At least one element must be ticked, and deleting a listed element shows up in its "where used".

## Attacks and blockers

Combat is made of ordinary abilities, so a game decides what an attack does. Two markers let the game rules switch attacks and blocking on or off without editing every ability:

- An activated ability's **Combat** setting (`"combat": "attackCard"` or `"attackPlayer"`) marks it as an attack on a card or on a player. When Rules > **Combat** forbids that kind of attack, the ability is not offered, cannot be used, and the computer does not consider it (`GameDef::combat_allows`, applied in `usable_abilities`).
- A card target's **The chosen card blocks an attack** (`"block": true`) marks it as a blocker. When Rules > Combat turns blocking off, the target has no candidates, so nothing is chosen and the ability's steps run as if no blocker was picked (give the target an "at least" of 0). A blocker target with an "at least" above 0 makes the ability unusable while blocking is off.

The demo's Unit type marks "Attack a Unit", "Attack the player" and its blocker target this way.

**Attack and block triggers.** When an attack ability (one with a Combat setting) goes on the stack, after its targets are chosen, the log says "Ember Scout attacks." (with the attacked card or player when the ability targets one) and then "Pebble Golem blocks Ember Scout." for each card chosen in a blocker target. Abilities they trigger go on the stack above the attack, so they resolve first.

- **Trigger** `attacks`: a card (this card by default, or yours, an opponent's, any) attacks. `trigger` is the attacked card, when the attack targets a card.
- **Trigger** `blocks`: a card is chosen to block. `trigger` is the attacking card.
- **Trigger** `blocked`: a card's attack is blocked, once for each blocker. `trigger` is the blocking card.

A blocker target with a "Up to" above 1 lets several cards block one attack; each is a separate `blocked` and `blocks` event, and the ability's steps decide how the damage is shared.

**Can't attack, can't block.** `cardforge.restrict` (`what`: `attack` or `block`, with a duration, or always in an ongoing ability) stops target cards from using their attack abilities (they are not offered and cannot be used) or from being offered in blocker targets. A keyword such as "Defender" is a keyword whose behavior is an ongoing `restrict` on this card. With `what: "beBlocked"` the card can't be blocked when it attacks: its attack's blocker targets offer nothing, or, with **Can't be blocked: except by cards with this keyword** (`unlessKeyword`), only cards with that keyword. With several of these, a blocker has to satisfy every one. A Flying keyword is an ongoing `restrict` with `beBlocked` and its own keyword as the exception.

## Tapped and face-down cards

Every card in a match can be **tapped** (turned sideways, such as after attacking or using an ability) and **face down**. Both are cleared when the card changes zone.

- `cardforge.tap` (tap or untap) and `cardforge.turn-face` (down or up) change them; the developer command `SetCardState` does too. Each change is logged.
- An activated ability's cost can include `"tap": true` (and a "you may" cost too): it can only be used while the card is untapped, and using it taps the card.
- Any ability can instead have `"tapAfter": true` ("Then tap this card" under **Do**): once it has resolved, its card is tapped if it is still in a Play zone. This is not a cost, so it also works on triggered abilities and on cards that are already tapped.
- A card type with "Using an ability taps the card" adds the tap cost to all of its cards' activated abilities.
- Rules: `turn.untapEachTurn` (default on) untaps the active player's cards when their turn starts.
- Filters (`tapped`, `faceDown`), the `cardState` condition and the `turnedFaceUp` trigger let abilities react to them.
- A card can be **played face down** (`PlayCard { faceDown: true }`). The engine hides a face-down card's identity from every player except its controller: their view shows a card with only its number, state and counters (`hidden: true`), and log lines, stack entries and choices do not name it. Scripts see the same. The developer view sees everything.
- A face-down card's abilities do not work (they do not trigger, apply or appear as activated) until it is turned face up; turning it face up sets off `turnedFaceUp` abilities, including its own.

## Flipping double-sided cards

A card whose back side is **Its other side** (see [cards.md](cards.md#back-sides-double-sided-cards)) can flip in a match. While flipped it *is* its back side: the match builds the back as a card of its own, `<card id>#back`, and the flipped instance's `cardId` names it, so its name, card type, values, keywords and abilities all come from the back. Damage, counters, modifiers, tapped, attachments and controller stay, exactly as with Become a copy.

- **Flip a card** (`cardforge.flip`, `side`: `other` (default), `back` or `front`) flips target cards. Cards without an other side ("more information" backs and single-sided cards) are left as they are, with a note. "Pay 2 Water: flip this card" is an activated ability with that cost and this step.
- The **When a double-sided card flips** trigger (`flipped`, optional `toBack: true | false`, the usual `source` filter) fires once the new side is up, so the new side's own "when this flips" abilities run.
- Target filters have `flipped` (front up or back side up), and the "card state" condition has `flipped`.
- Cards are always played front up and leaders start the match front up. A card that changes zone turns front up again, unless its back side has **Stays flipped when it moves**.
- A copy of a flipped card copies the side that is up. A face-down card that flips stays face down and hidden.
- The log says "Water Elemental flipped to its back side, Typhoon Elemental." The test bench's developer tools have **Flip to the back side / to the front** for any double-sided card. `CardView` carries `flipped` and `canFlip` for visible cards only.

## Built-in effects

Thirty-six official effects, each described by the same kind of manifest a custom effect has (id, name, description, version, parameters, targets). Ids are stable (`cardforge.*`), so a later release can add more without breaking cards.

| Effect | Does |
| --- | --- |
| `cardforge.damage`, `cardforge.heal` | Lower or raise a card's number field (healing stops at the printed value unless `cap` is off) or a player's resource. Damage options: see [Damage source and excess damage](#damage-source-and-excess-damage) |
| `cardforge.modify-value`, `cardforge.set-value` | Add to or set a card's number for a duration |
| `cardforge.modify-cost` | Make cards cheaper or more expensive: one resource, one element, every element, or every resource cost; aimed at players, their next cards (see [Changing costs](#changing-costs)) |
| `cardforge.draw`, `cardforge.discard` | Players draw; cards are discarded, or players discard at random |
| `cardforge.move`, `cardforge.destroy`, `cardforge.sacrifice` | Move cards to a zone (top, bottom or random; owner's, controller's or yours: a card put into your zone, such as your hand, is yours to play), to the discard zone, or sacrifice your own |
| `cardforge.attach`, `cardforge.detach` | Attach cards to another card (they move with it) or take them off. Nothing attaches to a card in a hand, a deck or a discard zone, or to a card already attached under it; a card that moves on its own is detached |
| `cardforge.summon` | Put cards into play without playing them, optionally checking and paying their summoning requirements |
| `cardforge.play-card` | Play cards from wherever they are (such as a card taken from an opponent's hand), as if a player played them: **Played by** you (default), your opponent or the card's owner. That player controls the card, and its "when played" abilities trigger for them; a spell then goes to its owner's discard. Free by default; with **Pay its costs** on, the player must meet its summoning requirements and pay, or it is not played (a note says why) |
| `cardforge.create-token` | Create copies of a project card that come from no deck |
| `cardforge.add-keyword`, `cardforge.remove-keyword` | Give or take a keyword (with values) for a duration |
| `cardforge.modify-resource`, `cardforge.modify-pool` | Add to, subtract from or set a resource or an element pool |
| `cardforge.shuffle`, `cardforge.counter` | Shuffle a zone; add or remove named counters on cards |
| `cardforge.tap`, `cardforge.turn-face` | Tap or untap cards; turn cards face down or face up |
| `cardforge.negate` | Cancel the ability this one responds to (needs responding on, see [engine.md](engine.md#responding)): only an opponent's or anyone's, optionally only from one card type, optionally moving its card to a zone |
| `cardforge.flip` | Flip double-sided cards to their other side, to their back side or to their front (see [Flipping](#flipping-double-sided-cards)) |
| `cardforge.become-copy`, `cardforge.copy-ability` | Make cards copies of another card until they change zone; copy the ability this one responds to (see [Copying](#copying)) |
| `cardforge.replace` | "Instead": when cards would be destroyed, leave play or be discarded, they go to another zone or stay in play (see [Instead](#instead-replacement)) |
| `cardforge.replace-player` | Player-wide "instead": draws, or a player's cards going to a discard zone (see [Player-wide instead](#player-wide-instead)) |
| `cardforge.gain-control` | Gain control of cards for a duration or for good (see [Gaining control](#gaining-control)) |
| `cardforge.playable` | Let cards be played from the zone they are in, for a duration or always (ongoing), optionally sending them to another zone once played (see [Playing from other zones](#playing-from-other-zones)) |
| `cardforge.mill`, `cardforge.reveal` | Move the top cards of a zone (default: deck) of target players to another zone (default: discard), one at a time; show target cards to every player (see [Looking at and searching zones](#looking-at-and-searching-zones)) |
| `cardforge.restrict` | Target cards can't attack, can't block or can't be blocked (optionally except by cards with a keyword), for a duration (see [Attacks and blockers](#attacks-and-blockers)) |
| `cardforge.trample` | While it lasts, damage target cards deal past lethal to a card also hits that card's controller's resource (see [Damage source and excess damage](#damage-source-and-excess-damage)) |
| `cardforge.protect` | Protect cards for a duration: can't be targeted, can't be destroyed, or take less damage (see [Protection](#protection)) |
| `cardforge.go-to-phase` | Once everything waiting to resolve has resolved, move the current turn forward to a later phase (the phases between are skipped: they do not start, draw or generate resources), or with no phase end the turn. A phase that is not ahead, or a turn that is already ending, leaves a note and does nothing |
| `cardforge.extra-turn` | Target players take an extra turn (or `count` turns) after this one. Extra turns are taken in the order they were given, before turns pass on as usual; a player who has left the match is skipped |
| `cardforge.extra-phase` | After the current phase, the turn has an extra copy of a `phase` (`count` times), such as a second combat or main phase, and then goes on from where it was. The extra phase starts like the phase itself (its "phase starts" abilities, draws, resource generation and response window). "Go to a phase" and the end of the turn drop extra phases still waiting |

**Durations** for lasting changes: permanent, until end of turn, until end of phase, a number of turns, or while the ability's card stays in its zone. Any change to a card ends when the card changes zone.

## Copying

- **Become a copy** (`cardforge.become-copy`): target cards become copies of another card, named by a target (`of`) or chosen from the project (`card`). They take its name, values, keywords, abilities and template, and keep what happened to them: damage, counters, tapped, attachments, controller. They turn back into themselves when they change zone (`CardInstance.copiedFrom` remembers what they were). A card that is already a copy becomes a copy of the new card and still turns back into the original.
- **Copy an ability** (`cardforge.copy-ability`): with responding on, puts a copy of the ability this one responds to on the stack, above everything, controlled by the copier, with the same targets, decisions and card. "Opponent" and "you" in the copy mean the copier's opponent and the copier. The internal "after it is played" entry of a one-time card can't be copied.

## Statuses

A status (asleep, poisoned, stunned, burning...) is a keyword an effect gives a card: *Give a keyword* with a duration ("until end of turn", "for 2 turns") or permanently, and its behavior does what the status does (an ongoing "can't attack", a "start of your turn: take 1 damage", a coin flip to wake up that removes it). Three things make keywords work as statuses:

- **Status group** (on the keyword): keywords in the same group replace each other. When an effect gives a card "Confused", any "Asleep" another effect gave it is removed first (and the log says it lost Asleep). Printed keywords and ones from ongoing abilities are not removed.
- Every status ends when the card changes zone, like every other change, so moving a card to the bench or the hand clears it.
- Conditions ("has keyword"), filters and the "has keyword" checks of other abilities see statuses like any keyword.

## Weakness and resistance

Element interactions are labels per pair of elements ("Water is *strong* against Fire"). **Rules > Element interactions in damage** (`rules.elementDamage`) says what a label does to damage:

| Change | Example |
| --- | --- |
| `multiply` by a percent (rounded down) | "strong": 200 (double), "resisted": 50 (half) |
| `add` / `subtract` an amount | "weak": +2, "tough": -1 |
| `prevent` | "immune": no damage |

When a card's ability deals damage to a card (`cardforge.damage` on a card field), the labels from any of the ability card's elements to any of the damaged card's elements are collected, and each matching rule applies once: multiplying first, then adding and subtracting, then preventing. The result is never below 0, and damage protection (`cardforge.protect`) applies after it. The log says "Tide Spirit is "strong" against Ember Imp: 3 damage became 6." Damage to players and damage from abilities without a card (Lua scripts acting alone) are not changed. A game without rules here works exactly as before.

## Use limits

Any activated or triggered ability can have a **use limit** (`limit`, under **When** in the editor):

```json
"limit": {"per": "turn", "count": 1, "byName": true}
```

- **per**: `turn` (counts start over when any turn starts) or `game` (the whole match).
- **count**: how many times (1 to 99).
- **byName**: shared by every copy of the card its controller has ("you can only use this once per turn" across all copies); otherwise each copy counts on its own.

An activated ability over its limit is refused with the reason, and the player's actions leave it out. A triggered ability over its limit simply does not trigger. Uses are counted per player in `PlayerState.uses`. Ongoing abilities can't have a limit. Cards that pay for other cards by being tapped automatically are never ones with a use limit; tap them by hand. The older "once per turn" box on activated abilities still works as before.

## Counters

`cardforge.counter` puts named counters on cards or removes them. Three more pieces make counters part of the game rather than just marks:

- **Counters as a number**: any number setting can be `{"$counters": "growth", "of": "this"}` (the editor's **From: Counters on a card**), the number of those counters on that card. An ongoing *modify a value* of Power by the counters on this card makes each "growth" counter a +1 Power counter, and it follows the counters as they come and go. A card type's innate ability does this for every card of the type.
- **Condition** `counters`: a card has at least / at most / exactly N counters of a name.
- **Trigger** `counterChanged`: counters of a name (or any) are put on or removed from a card (this card, yours, an opponent's, any; by type, element, keyword).

**Damage triggers.** "Deal damage" logs a `Damaged` event for each card or player it hits (after weakness, resistance and prevention; nothing when all of it was prevented), naming the card that dealt it.

- **Trigger** `dealsDamage`: a card (this card by default, or yours, an opponent's, any) deals damage, to a card, a player or either (`to`). `trigger` is the damaged card.
- **Trigger** `damaged`: a card is dealt damage. `trigger` is the card that dealt it (when a card did), so "deal 1 damage to `trigger`" strikes back.

Example: "When the third growth counter is put on this card, draw a card" is the trigger *counters put on, growth*, with the condition *this card has at least 3 growth counters*. Counters are removed when a card changes zone, like every other change.

## Instead (replacement)

`cardforge.replace` changes a move before it happens, rather than reacting after it ("when this is destroyed" triggers still need the card to be destroyed). It watches for one kind of move:

| When it would be | The move |
| --- | --- |
| `destroyed` (default) | From a Play zone to a Discard zone, whatever caused it: "destroy", a state check, sacrifice, an effect moving it |
| `leavesPlay` | From a Play zone to any zone that is not a Play zone |
| `discarded` | From the hand to a Discard zone |

**Instead go to** a zone (the card owner's copy): it goes there instead, so "If this would be destroyed, banish it instead". With no zone, the card **stays in play**, its damage removed (number values back to printed) and tapped: regeneration. **Only once** uses it up after one time; ongoing replacements always apply.

- Playing a card is never replaced. The redirected move is not checked again, so two replacements can't loop.
- When several replacements on one card fit, the card's controller **chooses** which one happens ("Several \"instead\" effects apply to X"). From a step of a resolving ability (destroy, discard, move) the ability stops and asks, then resolves again with the answer; from a state check the match waits for the choice before moving the card. Other moves (a developer move, a card paid as a cost) use the first one (abilities before keywords, in card order).
- "Destroyed" triggers do not fire for a replaced move; "leaves a zone" and "enters a zone" triggers follow where the card actually went.
- Log: "X went to Banished instead." or "X was saved and stays in play."

### Player-wide instead

`cardforge.replace-player` (**Instead (player-wide)**) works on players instead of cards, for a duration, or always in an ongoing ability:

| When | Instead |
| --- | --- |
| `draw`: the player would draw a card | The top card of their deck goes to **Instead go to** (their copy), such as their discard pile; with no zone they draw nothing |
| `toDiscard`: a card the player owns would go to a Discard zone, from anywhere (destroyed, discarded, milled, a spent spell) | It goes to **Instead go to** (its owner's copy), such as a banished zone |

**Only once** uses it up after one time. Developer moves and setup are never replaced. Log: "Player 2 drew nothing instead.", "X went to Banished instead."

### Tokens ceasing to exist

Rules > Card states and checks > **Tokens** has "Tokens cease to exist when they leave play" (`tokensVanish`, off by default). On, a token that leaves play (for a hand, a deck, a discard zone) is removed from the match, with the log note "Name (a token) ceased to exist." Its "leaves zone" and "destroyed" abilities still resolve first. A token made straight into a hand or another zone stays there until it has been in play and leaves it. Off, tokens stay in their new zone as cards.

## Gaining control

`cardforge.gain-control` (**Gain control**): target cards are controlled by you (or, with **Who gets control**: your opponent) for a duration or for good. A card in a Play zone moves to the same zone on its new controller's side with everything attached to it (attached cards keep their own controller), without leaving play (no "leaves" or "enters" triggers, its changes stay). When the duration ends it goes back to the player who controlled it before, the same way. A card that leaves play loses the change and goes back to its owner like any card. Log: "Player 1 gained control of X.", "X went back to Player 2." Lua: `cardforge.gainControl(cards, options)`.

## Playing from other zones

Cards are normally played from the hand (and a leader from its starting zone). `cardforge.playable` lets a card's controller play it from the zone it is in, such as a discard pile, with every usual rule: timing, plays per turn, summoning requirements and costs.

- **Always, from one zone**: an ongoing ability that works in that zone, acting on this card. A keyword "Echo" whose behavior is *ongoing, works in Discard: this card can be played from where it is* lets every card with Echo be played again from the discard pile. As an innate ability of a card type, it applies to every card of the type.
- **For a while**: a triggered or activated ability with a duration: "Choose a Unit in your discard pile; you may play it this turn."
- **Then move it to** (`afterPlay`): once played this way, the card moves to that zone after its "when played" abilities resolve, instead of where its card type sends it, such as a banished zone so it can't be used a third time. This works like a card type's *after play*, so it suits one-time cards; a Unit with it leaves play right after it arrives.

Cards an opponent controls can't be played this way (see the player's actions). Cards in a Play zone or attached to another card are never "played" again. The table and the test bench offer Play for every card in the player's actions, wherever it is.

## Looking at and searching zones

Three target settings let abilities work with decks and other hidden zones. They combine with every other filter part.

- **Only the top N** (`filter.top`): only the top N cards of the zone match (index 0 is the top). "The top card of your deck" is `{"zone": "deck", "owner": "self", "top": 1}`.
- **The player choosing sees the cards** (`see` on the target group): the chooser's view names the offered cards even in a zone they may not see, such as their deck. Nobody else sees them, and face-down cards another player controls stay hidden. Only for groups a player chooses (not random or "all that match").
- **Leave out cards chosen for** (`filter.exclude`, earlier group keys): "the rest". "All that match" groups are looked up again when the ability resolves, before any step runs, so the rest is still known when the chosen card moves.

Examples:

| Card text | Built as |
| --- | --- |
| Search your deck for a Unit, put it in your hand, then shuffle | group `found` (deck, yours, Unit, **sees**) → move `found` to hand, shuffle deck |
| Look at the top 3 cards of your deck; put one in your hand and the rest on the bottom | group `pick` (deck, yours, **top 3**, sees, 1) and group `rest` (all that match, deck, yours, top 3, **leave out `pick`**) → move `pick` to hand, move `rest` to deck bottom |
| Each opponent puts the top 2 cards of their deck into their discard pile | `cardforge.mill` with count 2 on `opponent` |
| Reveal the top card of your deck; if it is a Spell, draw it | group `top` (all that match, top 1) → reveal `top`, then an "if" on `top` |

`cardforge.reveal` writes "Player N revealed X, Y." into every player's log (the `cardsRevealed` event is never hidden). The cards stay where they are. Like every choice, searching happens while the ability is prepared, before it goes on the stack; a card that leaves the top before it resolves is dropped like any target that no longer qualifies. **Order** (`order`: `chooser`) on *Move cards* lets the ability's controller put several cards in order as they go, top to bottom ("Put the cards in order: choose card 1 from the top"), such as looking at the top 3 cards and putting them back in any order. Without it, they keep their order.

## Protection

`cardforge.protect` gives target cards one protection for a duration, or always while it is used in an ongoing ability (a keyword such as "Warded" or "Unbreakable" is a keyword whose behavior is an ongoing `protect` on this card). **Against** is `opponents` (default: only effects controlled by an opponent of the card's controller) or `anyone`.

| Protection | What it stops |
| --- | --- |
| `untargetable` | The card can't be chosen as a target, whether a player chooses or the pick is random. "All that match" groups are not targeting, so they still reach it. Attacking and blocking are not targeting either: the targets of abilities marked as attacks, and blocker targets, still offer it, unless Rules > Combat turns on **"Can't be targeted" also stops being attacked and blocking** (`combat.untargetableStopsAttacks`). A chosen target that becomes protected before the ability resolves is dropped, like any target that no longer qualifies. |
| `indestructible` | `cardforge.destroy` and state checks that move cards to a Discard zone leave it where it is (the log says "X can't be destroyed."). Damage still stays on it. Sacrificing, moving and discarding still work. With "opponents", only an opponent's destroy is stopped. State checks always respect it, whatever **Against** says, so a card with "can't be destroyed" survives lethal damage. With **stat changes still destroy it** (`statLethal`), a state check still moves it when its value is lethal with its damage taken away (for example an effect lowered its Health to 0). |
| `preventDamage` | Each time `cardforge.damage` hits the card, the damage is lowered by **amount** (0: all of it). With **shield** on, it instead stops the next *amount* damage in total and is then used up; ongoing protection is never a shield, because ongoing changes are rebuilt after every action. |

**Keywords given by ongoing abilities.** "Your other Units have Hexproof" is an ongoing *Give a keyword*. The keyword's own ongoing behavior (an ongoing `protect`) runs too: ongoing abilities are looked for again after each pass, up to four passes, so keywords that give keywords work as well.

Several protections add up: two "1 less damage" abilities make each hit 2 lower. Protected damage is logged as "N damage to X was prevented." Face-down cards and cards in hidden zones are not named in these lines.

## Damage source and excess damage

- **Dealt by** (`dealtBy`, a target name such as `defender`, `trigger` or `each`): the card the damage comes from, instead of the ability's card. It decides which card "deals damage" (the `dealsDamage` and `damaged` triggers), element strengths, and whose protection "Against opponents" applies to. The demo's Units strike back this way, so a keyword such as Deathtouch ("whenever this deals damage to a card, destroy it") works for the defender too.
- **Excess damage**: the damage past lethal (what is left after bringing the card's field to the highest "at or below" of the state checks on that field, 0 without one). With **Damage past lethal hits its controller** (`excessToController`, trample) the step's **player resource** takes it from the damaged card's controller. A later step can use it as a number: **From: The excess damage** (`{"$excess": true}`, the excess of the latest Deal damage step).

- **Excess damage goes through** (`cardforge.trample`, a Trample keyword's ongoing behavior): every hit the card deals is treated as if it had "Damage past lethal hits its controller", on the effect's resource (or, when the hit names none, such as combat damage to a card's Health, on the resource the effect names). Lua: `cardforge.trample(cards, options)`.
- **The damage dealt** (`{"$damage": true}`): in an ability set off by "deals damage" or "is dealt damage", the amount of that damage (after weakness, resistance and prevention). A Lifelink keyword heals its controller by it.

## The combat system

`rules.combat.system` (`setup/combat.rs`) turns on combat run by the engine (`engine/fight.rs`). Without it nothing changes. With it, `GameDef::combat_allows` refuses attack abilities.

| Setting | Meaning |
| --- | --- |
| `phase` | The phase to attack in (missing: any) |
| `cardTypes` | Card types that fight (missing: every card with the attack number) |
| `attack`, `defense`, `health`, `resource` | The number dealt, the number dealt when blocking or hitting back (missing: `attack`), the number damage lowers, what a player loses |
| `taps`, `atOnce`, `fightBack`, `once`, `excess`, `maxBlockers` | See the user guide |
| `reach` | `anywhere`, `lane`, or `within` a number of `spaces` |

The attack in progress is `MatchState.fight`. Its steps are `attackers`, `attacked` (responses), `blockers` (each attacked player in turn), `defended` (responses), `split`, `first` and `damage`. The commands are `attack` (without a target: stay home), `block`, `splitDamage` and `fightOn`. While the engine waits for one of them, other commands are refused. The view's `combat` lists what the viewer can do and `fight` shows the attack. A card that leaves play or changes controller drops out; an attacker whose blockers are all gone stays blocked and deals no damage unless it has excess damage.

Damage goes through `cardforge.damage`, so damage triggers, protection, prevention, elements, trample and lifelink apply. The `attacks`, `blocks` and `blocked` triggers happen as with attack abilities, and `cardforge.restrict` limits who can attack, block and be blocked. `cardforge.combat-trait` gives `firstStrike`, `doubleStrike`, `attacksAtOnce` or `staysUntapped`.

## The board

`rules.board` (`setup/board.rs`, `engine/spaces.rs`) gives one Play zone spaces. A card's `place` is `{ column, row, side }`, counted from 0. In lanes, `row` counts a player's own spaces from the front and `side` is that player. A grid has no `side`; row 0 is at the top, Player 2's edge.

- After every action the engine drops places of cards that left the zone and gives cards without one the first free space, so a board can never hold two cards on one space.
- Distance counts steps between touching spaces (with `diagonals`, corners too). Across a lane, the two front spaces are one step apart.
- `playCard` takes a `space`; the `play` list of the view's `actions` has the `spaces` a card can go to. Each new space is a `cardPlaced` event; moving after that sets off the `movedOnBoard` trigger.
- Filters have `near` (`how`: `sameLane`, `sameRow`, `opposite`, `nextTo`, `within`; `of`: a card, `this` by default; `spaces`) and `lane` (from 1). `opposite` is the first card across the lane, or the space straight ahead on a grid.
- The step `moveOnBoard` has `target`, `spaces`, `chooser`, `swap` and `optional`. An activated ability that could move nothing is not offered.

## Common keywords

Game Setup > Keywords > **Start from a common keyword** adds a ready-made keyword whose behavior is built from the built-in effects, so it works in matches right away and stays editable like any other keyword:

| Keyword | Behavior |
| --- | --- |
| Hexproof | Ongoing `protect`: can't be targeted, against opponents |
| Indestructible | Ongoing `protect`: can't be destroyed, against anyone |
| Deathtouch | When this deals damage to a card: destroy that card (`trigger`) |
| Trample | Ongoing `trample` on the resource named like life or health (else the first resource) |
| Lifelink | When this deals damage: its controller heals by `$damage` on that resource |
| Defender | Ongoing `restrict`: can't attack |
| Flying | Ongoing `restrict`: can't be blocked except by cards with Flying (the keyword names itself once saved) |
| Unblockable | Ongoing `restrict`: can't be blocked |
| First strike, Double strike, Haste, Vigilance | Ongoing `combat-trait`, for games with the combat system |

A name that is already taken gets a number ("Trample 2"). With attack abilities, which side deals damage first is decided by the order of those abilities' steps.

## Resolution

After every action the engine repeats, until nothing is left:

1. Recompute ongoing abilities (their changes are rebuilt from scratch, so they always match the board).
2. Remove changes whose card left its zone.
3. Run state checks.
4. Look at new log entries for triggered abilities. All triggered abilities of one action are queued with the active player's first.
5. Check win conditions.
6. Then one step: choose the next target group of the ability being prepared, put the next queued ability on the **stack**, or resolve the top of the stack (last in, first out). Because the active player's abilities go on first, the other players' resolve first.

When a player must choose targets, the match waits: only `Choose { options }` (indexes into the offered options) and `Concede` are accepted. `TimeOut` answers for a chooser who ran out of time: a "you may" is declined, a mulligan kept, an optional pick (minimum 0) left empty, and anything else (a required target, "choose one", a trigger order) answered with random valid options from the match's random stream. The log notes "Player N ran out of time on \"<prompt>\": …". The time limit is `turn.decisionSeconds` (Rules > Turns, default 5, 0: none, at most 300); the screen counts it down and sends `TimeOut`, and the test bench and the table can switch the timer off for a match. Only the chooser's view lists the options; cards the chooser may not see are offered by number only.

When an ability resolves, chosen targets that no longer qualify are dropped; if all of them are gone, the ability does nothing ("fizzles"). "All matching" targets are looked up again at resolution.

**Loop protection:** at most 200 abilities resolve because of one command. Then the rest are removed and the log says so.

A card type can set **after play**: a zone the card moves to once its "when played" abilities have resolved, for one-time cards such as spells.

The turn passes only after "end of turn" abilities resolved. If an ability in the middle of **End turn** needs a choice, the turn stops in that phase; send End turn again after choosing.

## Element pools and paying element costs

Every player has a pool per element. An element's settings say how much the pool starts with, its maximum, and a phase at which the active player's pool empties (for "use it this turn" systems). Effects fill and drain pools (`cardforge.modify-pool`): a land that adds 1 Fire when played, a spell that adds Water, a sacrifice that fuels the pool.

**Colorless pool.** In a game with elements, every player also has a **colorless pool** (key `any`, shown as "Colorless", or the game's own word under Rules > Your game's words, `terms.colorless`). It holds points of no element, which pay only the "any element" part of a cost; when that part is paid automatically, colorless points are spent first, then the element pools in display order, and a chosen split (`poolPayment`) may name `any`. Effects fill it with `cardforge.modify-pool` and the element `any` (the effect editor shows "Colorless (no element)"), and "this card's element" on a card with no element means colorless for that effect, so a colorless land with the usual "tap for this card's element" ability makes colorless points. "Tap automatically" taps colorless sources first for "any element". Its starting amount, maximum and emptying phase are set in Rules > Element costs (`rules.colorlessPool`). The "pool has at least" condition and the developer − and + buttons work on it too.

An element can instead be **backed by a resource**: its cost is paid with that resource (the original "resource-backed" idea).

How an element cost is paid is set per card type, with a default for the whole game in the rules:

| Method | How it pays | Example systems |
| --- | --- | --- |
| Pool (default) | Spend from the player's pools; "any element" is taken from pools in display order, or split as the player chooses (`poolPayment`) | Lands and mana |
| Sacrifice | The player picks cards in a zone (`payment`) with the element; each gives 1 point or its number field (such as Level). Every picked card must be needed | Tributes, levels |
| Attached | Cards with the element attached to the card (abilities) or to the card it is placed on (playing); optionally used up and moved away | Energy |
| Count only | Have that many cards with the element in a zone, without spending them | Devotion, thresholds |
| Custom | Described in words; checked by a condition effect when one is named (`effectId`, with optional `params`), otherwise only described | Anything else |

**Materials:** a summoning requirement can say "give up cards as materials": a count and a filter (default: cards in play; a zone such as the hand works too), and where they go (default: the discard zone). This covers tributes (give up 2 Units), fusions (a Fire Unit and a Water Unit, as two conditions in an "all of" group), and rituals (a card from your hand plus a cost). The player picks the cards (`materials` on the play command; "Materials" in the card details at the table); with no pick, the first matching cards are used. Several material conditions never share a card. The computer player lets the match pick.

**Evolution:** a summoning requirement can say "place on a card" (with a filter, such as a specific card). The player names the card with `onto`; the new card takes its place, the old one goes under it, and what was attached to the old card moves to the new one. Attached cards do not count as cards in their zone and move with their card; when it leaves play they come off.

**Ordering triggers:** with "players pick the order of their triggers" (Rules > Turns, `turn.orderTriggers`), when several of one player's abilities trigger at once and are not all the same, that player picks the one that resolves last of them (it goes on the stack first), then the next, until one is left. Off (the default), they go on the stack in card order, and each player's in turn order starting with the active player.

## Hidden information

The match view adds the stack and the pending choice. Log entries about abilities, counters, keywords, attachments and tokens lose the card's number and identity for players who may not see that card. A test checks that a card drawn into a hand and setting off a "when drawn" ability is not revealed to the opponent.
