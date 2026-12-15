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
| `trigger` | Activated abilities also have a **speed** (`normal`, or `response` for "quick effects" usable in response) and `fromFaceDown` (a trap: usable while face down, which turns the card face up); see [Responding](engine.md#responding). When it happens: `played`, `entersZone`, `leavesZone`, `drawn`, `destroyed` (Play zone to Discard zone), `turnedFaceUp`, `turnStarts`, `turnEnds`, `phaseStarts`, `valueChanged`, `resourceChanged`, `activated` (a player uses it, optionally once per turn, with a cost) or `ongoing` (always applies while the card is in a zone). Card events take a `source` filter: this card (default), my cards, opponents' cards or any card, optionally by type, element or keyword. |
| `condition` | Checked when it triggers or is activated. Every summoning condition works here, plus: a card's value compared to a number, has a keyword, has an element, is in a zone, whose turn it is, which phase it is, a card is tapped or face down (`cardState`), an element pool has at least an amount, and an element relation between two cards ("Fire is *strong* against that card", every pair of elements by default or only the first element). |
| `cost` | Activated abilities only: resources, elements and `tap` (tap this card; it must be untapped). Elements are paid the card type's way (see below). |
| `targets` | Named groups of cards or players: a filter (zone, whose, type, element, keyword, a specific card, a tag, a value test, tapped or untapped, face down or up, not this card, and an optional **only if** condition, see [below](#only-if-comparing-a-target-with-this-card)), how many (`min` to `max`) and who picks: the controller, an opponent, at random (seeded) or all that match. |
| `steps` | `effect` (run an effect on a target), `if` (a condition with `then` and `else` steps), `forEach` (run steps once per target, which the steps call `each`), `coinFlip` (`heads` or `tails` steps, decided at resolution with the match's seeded random generator and logged), `may` ("you may", optionally with a cost) and `chooseOne` (a player picks one of 2 to 6 labelled options). See [Decisions](#decisions-you-may-and-choose-one). |

Names a step can use as its target (`candidate` only exists inside a filter's "only if"): a target group's key, `this` (the ability's card), `controller`, `opponent` (every opponent still playing), `trigger` (the card the event was about), `triggerPlayer` and `each`. Without a target, card effects act on `this` and player effects on `controller`.

Parameter values can be numbers or text, `{"$param": "amount"}` (a keyword's value on this card) or `{"$field": "power", "of": "this"}` (a card's current value).

Validation runs when a card or keyword is saved: unknown effects, wrong parameter types, unknown target names, missing references and limits (20 abilities per card, 50 steps, 6 levels of nesting, 6 target groups, at most 20 targets per group) are refused with a message. Ongoing abilities may only use effects that make lasting changes and cannot ask for choices.

## The visual editor

Abilities are built in the card editor (any field of the **Abilities** kind) and in **Game setup > Keywords > Behavior**. Code: `ui/src/effects/`.

Each ability has four blocks:

| Block | What it sets |
| --- | --- |
| **When** | The trigger: played, enters or leaves a zone, drawn, destroyed, start or end of a turn, start of a phase, a value or resource changes, activated (with a cost and "once per turn"), or ongoing. Card triggers pick which card: this card, one of yours, one of your opponent's, or any, narrowed by type, element and keyword. |
| **If** | An optional condition, built with the same condition editor as summoning requirements. Conditions about a card can name this card, the card that triggered the ability, a target group, or "each" inside a for-each. |
| **Choose** | Target groups: cards matching a filter (zone, whose, type, element, keyword, a value comparison, not this card, and **Add "only if"**) or players, with a count range and who picks (you, your opponent, random, all that match). |
| **Do** | Steps: an effect, an if/otherwise branch, or a for-each over a target group. Each effect's settings form is generated from its parameters (numbers with limits, choices, card values, zones, resources, elements, keywords, card types, project cards, durations, card references). Numbers and text can also come from **the keyword's value** (`$param`) or **a card's value** (`$field`). |

Under the builder, a **plain-language preview** reads the ability as a sentence, for example *"When this card is played, if your opponent controls a Unit: deal 3 damage to one enemy Unit."* **Use the preview as text** copies it into the ability's card text, which the creator can then reword. Closed abilities show their text or preview.

The editor offers only what fits: ongoing abilities get built-in modifier effects and "all that match" targets, condition places get condition effects, and an effect that is missing, broken or of the wrong kind is shown with a warning instead of disappearing. The core validates every ability again when the card or keyword is saved and names the problem.

The **Effects** screen lists every effect the editor offers (built-in and Lua, with their settings), effects that cannot be used and why, the custom effects this project uses with their warnings, and buttons to reload effects, accept a new version and copy an installed effect into the project.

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
- **Counting cards:** a number setting can also be `{"$count": <card filter>}`, the number of matching cards (whose: relative to the ability's controller) when the step runs. In the editor: **From: A number of cards**. Ongoing abilities recount after every action.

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
- Decisions can be nested inside each other (a "you may" inside an option is asked only if that option is chosen), but not inside `if` or `forEach`, because they are answered before the ability resolves. Put the `if` inside the decision instead. Ongoing abilities cannot ask.
- In the match, a decision is a choice like a target choice (`Choose { options: [index] }`): for "you may", 0 is yes and 1 is no; for "choose one", the option's index. The chooser's view lists the options as labels.
- Answers are stored on the stack entry, so replays and the state hash include them.

## Innate abilities of card types

A card type can have abilities of its own (`abilities` on the card type, edited under **Innate abilities**). Every card of that type has them, after its own abilities and before its keywords' behaviors; on the stack they come from the card type (`AbilityOrigin::CardType`). They use the same editor, triggers, costs, targets and steps as card abilities, and cannot use keyword values. A face-down card keeps only the innate activated abilities marked "can be used while face down".

- `abilitiesTap: true` makes every activated ability of a card of this type tap the card (as if each had "tap this card" in its cost).
- `restrictions.maxPlaysPerTurn` limits how many cards of the type each player may play per turn (`PlayerState.playsThisTurn`, cleared when a turn starts). Effects that summon or move cards do not count.
- A type's own abilities may name the type itself (Units attacking Units) without stopping the type from being deleted.

**One of this card's elements.** An element setting can be `{"$element": "this"}` (or another card name: `trigger`, a target key). It becomes that card's element when the ability resolves. When the card has several elements, its controller picks one before the ability goes on the stack (the choice is stored as the decision `$element:<card name>`). A land is a card type with the innate ability "Tap: change an element pool, add 1 of this card's element to you".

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

## Built-in effects

Twenty-four official effects, each described by the same kind of manifest a custom effect has (id, name, description, version, parameters, targets). Ids are stable (`cardforge.*`), so a later release can add more without breaking cards.

| Effect | Does |
| --- | --- |
| `cardforge.damage`, `cardforge.heal` | Lower or raise a card's number field (healing stops at the printed value unless `cap` is off) or a player's resource |
| `cardforge.modify-value`, `cardforge.set-value` | Add to or set a card's number for a duration |
| `cardforge.modify-cost` | Make cards cheaper or more expensive: one resource, one element, every element, or every resource cost; aimed at players, their next cards (see [Changing costs](#changing-costs)) |
| `cardforge.draw`, `cardforge.discard` | Players draw; cards are discarded, or players discard at random |
| `cardforge.move`, `cardforge.destroy`, `cardforge.sacrifice` | Move cards to a zone (top, bottom or random; owner's or controller's side), to the discard zone, or sacrifice your own |
| `cardforge.attach`, `cardforge.detach` | Attach cards to another card (they move with it) or take them off |
| `cardforge.summon` | Put cards into play without playing them, optionally checking and paying their summoning requirements |
| `cardforge.create-token` | Create copies of a project card that come from no deck |
| `cardforge.add-keyword`, `cardforge.remove-keyword` | Give or take a keyword (with values) for a duration |
| `cardforge.modify-resource`, `cardforge.modify-pool` | Add to, subtract from or set a resource or an element pool |
| `cardforge.shuffle`, `cardforge.counter` | Shuffle a zone; add or remove named counters on cards |
| `cardforge.tap`, `cardforge.turn-face` | Tap or untap cards; turn cards face down or face up |
| `cardforge.negate` | Cancel the ability this one responds to (needs responding on, see [engine.md](engine.md#responding)): only an opponent's or anyone's, optionally only from one card type, optionally moving its card to a zone |
| `cardforge.go-to-phase` | Once everything waiting to resolve has resolved, move the current turn forward to a later phase (the phases between are skipped: they do not start, draw or generate resources), or with no phase end the turn. A phase that is not ahead, or a turn that is already ending, leaves a note and does nothing |

**Durations** for lasting changes: permanent, until end of turn, until end of phase, a number of turns, or while the ability's card stays in its zone. Any change to a card ends when the card changes zone.

## Resolution

After every action the engine repeats, until nothing is left:

1. Recompute ongoing abilities (their changes are rebuilt from scratch, so they always match the board).
2. Remove changes whose card left its zone.
3. Run state checks.
4. Look at new log entries for triggered abilities. All triggered abilities of one action are queued with the active player's first.
5. Check win conditions.
6. Then one step: choose the next target group of the ability being prepared, put the next queued ability on the **stack**, or resolve the top of the stack (last in, first out). Because the active player's abilities go on first, the other players' resolve first.

When a player must choose targets, the match waits: only `Choose { options }` (indexes into the offered options) and `Concede` are accepted. Only the chooser's view lists the options; cards the chooser may not see are offered by number only.

When an ability resolves, chosen targets that no longer qualify are dropped; if all of them are gone, the ability does nothing ("fizzles"). "All matching" targets are looked up again at resolution.

**Loop protection:** at most 200 abilities resolve because of one command. Then the rest are removed and the log says so.

A card type can set **after play**: a zone the card moves to once its "when played" abilities have resolved, for one-time cards such as spells.

The turn passes only after "end of turn" abilities resolved. If an ability in the middle of **End turn** needs a choice, the turn stops in that phase; send End turn again after choosing.

## Element pools and paying element costs

Every player has a pool per element. An element's settings say how much the pool starts with, its maximum, and a phase at which the active player's pool empties (for "use it this turn" systems). Effects fill and drain pools (`cardforge.modify-pool`): a land that adds 1 Fire when played, a spell that adds Water, a sacrifice that fuels the pool.

An element can instead be **backed by a resource**: its cost is paid with that resource (the original "resource-backed" idea).

How an element cost is paid is set per card type, with a default for the whole game in the rules:

| Method | How it pays | Example systems |
| --- | --- | --- |
| Pool (default) | Spend from the player's pools; "any element" is taken from pools in display order, or split as the player chooses (`poolPayment`) | Lands and mana |
| Sacrifice | The player picks cards in a zone (`payment`) with the element; each gives 1 point or its number field (such as Level). Every picked card must be needed | Tributes, levels |
| Attached | Cards with the element attached to the card (abilities) or to the card it is placed on (playing); optionally used up and moved away | Energy |
| Count only | Have that many cards with the element in a zone, without spending them | Devotion, thresholds |
| Custom | Described in words; checked by a condition effect when one is named (`effectId`, with optional `params`), otherwise only described | Anything else |

**Evolution:** a summoning requirement can say "place on a card" (with a filter, such as a specific card). The player names the card with `onto`; the new card takes its place, the old one goes under it, and what was attached to the old card moves to the new one. Attached cards do not count as cards in their zone and move with their card; when it leaves play they come off.

## Hidden information

The match view adds the stack and the pending choice. Log entries about abilities, counters, keywords, attachments and tokens lose the card's number and identity for players who may not see that card. A test checks that a card drawn into a hand and setting off a "when drawn" ability is not revealed to the opponent.
