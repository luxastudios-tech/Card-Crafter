# Sealed and draft

Sealed and draft are events where a player builds a deck only from packs
opened for that event, then plays computer rivals who did the same. They are
made from the game's card packs ([card-packs.md](card-packs.md)) and work
whether or not packs unlock cards: the cards of an event are only for that
event, they never join the player's collection, and the player's collection
does not limit an event's deck.

The core code is in [`crates/cardforge-core/src/limited.rs`](../crates/cardforge-core/src/limited.rs).

## Settings

The settings are part of the pack rules (`rules.packs.limited`), so they need
no migration and travel with rule set files, addons and published games like
the packs themselves (card ids are mapped to keys on export like the rest of
the rules). Untouched, no `limited` key is written.

```jsonc
"packs": {
  "packs": [ /* the game's packs */ ],
  "limited": {
    "sealed": { "enabled": true, "packs": [{ "packId": "<pack id>", "count": 6 }] },  // 1 to 30 packs in all
    "draft":  { "enabled": true, "seats": 8, "rounds": ["<pack id>", "<pack id>", "<pack id>"] }, // 2 to 8 seats, 1 to 6 rounds
    "deck": {
      "minCards": 40,                 // missing: the game's deck size
      "maxCards": 60,                 // missing: no limit (missing both: the game's)
      "freeCards": ["<card id>"],     // added as often as wanted, like basic lands
      "keepCopyLimits": false         // missing/false: a deck may use every copy it has
    }
  }
}
```

Saving refuses a sealed event with no packs, a draft with no rounds, a pack
that is not in the game, and sizes outside 1 to 500. Deleting a pack on the
Card packs tab also takes it out of sealed and draft.

## Sealed

`limited::start(state, Sealed, seed)` opens the sealed packs for the player
and for three computer rivals (`SEALED_RIVALS`), each from its own part of
the seed, with the same pack code as everything else (`packs::pull`: rarity
weights, duplicates, sets).

## Draft

The player sits at seat 0 and `seats - 1` computer drafters at the others.
Every seat opens the round's pack. The player takes one card
(`limited::pick`); then every computer drafter takes one from its pack and
the packs move on: to the left (seat 0 to seat 1) in odd rounds, to the right
in even rounds. When the packs are empty the next round opens. A pack that
came out short (a pack without duplicates whose pool is smaller than its
size) can leave the player with nothing to pick while others still have
cards; the computers then finish those picks on their own.

The player sees only the pack in front of them (`LimitedView.draft.pack`),
never another seat's pack or a rival's picks. Rivals' leanings (their main
elements) are shown once the draft is over.

### How a computer drafter picks

Each card gets a score, and the drafter takes the best:

- **Rarity**: rarer cards (a lower weight in the packs they come from) score
  up to 2 more than the commonest.
- **Worth**: the computer opponent's own sense of a card's strength (its total
  cost and its abilities, `AiProfile::card_worth`), lightly weighted.
- **Elements**: after its first three picks it starts to prefer cards of the
  two elements it has taken most of (one, if the game allows only one per
  deck), fully by its eighth pick, and to avoid cards of other elements.
  Cards with no element are welcome in any deck.
- **Chance**: a small random amount from the event's seed, so drafters
  differ. The same seed and the same picks give the same draft.

## Deck building

A deck is checked by `limited::check_deck`: the game's deck rules (elements,
leader, custom rules, secondary-deck rules) with the event's size, without
copy limits unless `keepCopyLimits` is on, and every card at most as many
times as it is in the pool. Free cards are not limited. A card that is not in
the pool, or more copies than the pool has, is a `pool` problem. A leader (in
games with a leader rule) comes from the pool or the free cards and counts as
one copy.

The deck is kept with the event as it is built (it may break the rules while
it is being built), so it survives closing the screen.

**Build it for me** (`limited::auto_deck`) builds a deck the way a computer
rival does: in games with a leader rule, it picks the leader whose elements
let the most of the pool in; otherwise the pool's two strongest elements
(within the game's allowed elements). It takes the best cards of those
elements, about 57% of the deck when there are free cards of those elements
and the rest free cards, and leaves out any card the deck rules still object
to. A pool too narrow for the rules still gives a full deck from the rest of
the pool; it may then break an element rule, which the player can fix.

## Playing rivals

`limited::match_setup(state, event, rival, level, name)` builds a normal
match (no developer tools, hidden information enforced): the player's deck as
Player 1, and the rival's own deck (built by `auto_deck` from its pool) as
Player 2, played by the built-in computer at Easy or Normal. It refuses while
the player's deck breaks the rules. The decks come from the event in the
core, never from the screen.

## CardForge Player

Games with sealed or draft on get **Sealed & draft** next to Play and Decks
(and a "Sealed and draft" action for front end buttons). One event at a time:
starting a new one replaces it, and **End event** forgets it.

The event is stored in `limited/<game id>.json`, by card key, so it survives
updates of the game (cards that are gone are dropped). Commands:

| Command | Does |
| --- | --- |
| `limited_event` | The current event, or `null` |
| `limited_start { mode }` | A new event (`sealed` or `draft`) with a fresh random seed |
| `limited_pick { cardId }` | Take a card from the pack in front of the player |
| `limited_save_deck { cards, leaderId, auto }` | Keep the deck; `auto`: build one |
| `limited_end` | Forget the event |
| `start_limited_match { rival, level, playerName }` | A match against a rival, at the table |

A match against a rival is an ordinary match, so it earns packs in games that
earn packs, like any other.

## In CardForge

- **Card packs, Sealed and draft**: the settings above, saved with the other
  pack settings.
- **Sealed & draft test** (its own tab): the Player's screen
  (`limited/LimitedScreen.tsx`, shared with the Player) on a pretend event.
  The engine does everything, as in the Player; the screen keeps the event
  (in local storage, by project id) and sends it with each command. Nothing
  is written to the project. Matches open in Game Studio. Commands:
  `test_limited_start { mode }`, `test_limited_view { event }`,
  `test_limited_pick { event, cardId }`,
  `test_limited_save_deck { event, cards, leaderId, auto }`,
  `start_limited_test_match { event, rival, level, playerName }`.

## Not yet

- Rivals do not play each other, and there is no event record (wins and
  losses, rounds); each match is a stand-alone match against a chosen rival.
- Drafting against other people waits for online play (Phase 8).
- Limited decks have no secondary deck; a game that requires one cannot start
  a sealed or draft match.

## Tests

- `crates/cardforge-core/tests/limited.rs`: validation; sealed pools for
  everyone, repeatable by seed; a full draft (passing direction, every card
  taken, the same seed and picks giving the same draft); computer drafters
  keeping to their elements; deck checks against the pool, free cards and
  copy limits; rival decks with and without a leader rule and matches
  starting; dropping cards that are gone; and a published game's event in
  CardForge Player, stored by key.
- `ui/src/limited.test.tsx`: the settings on the Card packs tab, the studio
  test screen (drafting, building, playing a rival), and the shared screen.
- `ui/src/playerLimited.test.tsx`: the Player's Sealed & draft section.
