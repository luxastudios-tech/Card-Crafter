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
- **New project from a starter kit**: `dress` adds every part with "Set up a whole
  game around it" (kits with `wholeGame`), and the front end alone without it.
- **Empty new project**: `dress` adds the front end alone. Such a project still
  counts as one without game rules (`rules_to_play`) until something is changed,
  so the demo, an addon or a rule set file can bring theirs; its screens stay
  unless the rules come with a front end (`keep_screens`).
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

## The front end it makes

New games get **Realms** (`hub.enabled`, see [front-end.md](front-end.md)) in the
style that goes with their elements (`hub.style: "auto"`; the demo keeps the first
look, which its paintings are made for) with
three pop-ups filled from the game: its first pack with five of its rarest cards,
the tutorial, and the campaign. A game without packs has one that welcomes players;
as long as nobody changed it, it makes room when parts are added later. The demo game has paintings of its own for them, its events and
its packs (`art/demo/`); other games get the plain scenes in `art/scenes/`.
`art/demo/SOURCES.md` says how the characters were painted. A project keeps its own copy of the pictures it was made with.
`Game::scene(demo, plain)` picks between the two. The campaign map, the runs' screen and the demo's
table use scenes as well. The demo's campaign, run, cup and fair each bring a
table background of their own.

A demo card without a painting of its own shows the scenery of its element
(`SCENERY` in `addons/demo.rs`). 98 of the 119 demo cards do.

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
