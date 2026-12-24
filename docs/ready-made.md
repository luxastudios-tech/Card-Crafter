# The ready-made game

`crates/cardforge-core/src/setup/ready.rs` sets up everything around the
matches (front end, card packs, shop, rewards, campaign, runs and tournaments,
events) from whatever cards and decks a project has. Everything it writes is
ordinary data in the game rules; nothing in the engine knows about it.

## Where it is used

- **First launch**: `first_launch_game` makes the project "Shattered Realms"
  when the configuration was created fresh and the projects folder is empty.
  It is listed under Recent projects, not opened.
- **New project**: `create_demo_game`, when both "Include demo content" and
  "Set up a whole game around it" are ticked. The dialog remembers the second
  choice.
- **Any project**: the panel on Current project (`ui/src/ready/ReadyPanel.tsx`)
  adds missing parts with `ready_add`.

## Rules

- A part is added only where the project has nothing of its kind
  (`Part::there`), so `add` never replaces anything. An existing front end is
  not given new buttons; `Added.no_button` says which parts lack one.
- The shop brings card packs with it, and is not added while the project has
  packs that are turned off: every player owns every card then.
- A project is offered `VERSION` once. The answer is the studio document
  `ready_game`. New projects are marked as answered when they are made. Raise
  `VERSION` when parts are added that older projects should hear about.
- `ready_add` writes a safety backup first and is one step for Undo.

## When content goes away

Decks and cards are named by id and are not checked references, so deleting
one leaves its place. `status` lists those places (`spots`), and `fill` puts
the project's own decks and cards there: the same new one wherever the same
old one was. The demo keeps its ids, so adding it again brings its places back.

Computer opponents used by campaigns, runs, tournaments and play buttons are
soft references: deleting one leaves a plain opponent (`forget_opponent`).
Scenarios and card sets in use still cannot be deleted.

Removing the demo content takes the demo's rules back but keeps the parts
(`after_demo`), as long as the rules were not edited since; edited rules are
the creator's and stay as they are. Adding the demo again puts its rules
around the parts (`with_demo_rules`).

Publishing still refuses a campaign battle without a deck, and says which.

## Tests

- `crates/cardforge-core/tests/ready.rs`
- `ui/src/readyMade.test.tsx`
- `e2e/specs/ready.e2e.js`
