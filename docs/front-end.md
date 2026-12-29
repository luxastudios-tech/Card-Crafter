# The game's front end

The **Front End** tab (`/front-end`, first in the sidebar's Front end group)
designs what players see around the match in Homebrew Player: the home
screen, menus, extra pages, the look, the collection, player profiles,
settings and extra table looks. A game without a front end, or with it
turned off, keeps the Player's plain screens.

The front end is presentation only. The engine, match records, hidden
information and the future online server never read it, so turning it on
changes no rules and no rules version.

## Two ways to make one

- **Realms**, the default for new games: seven screens (Home, Play, Shop,
  Decks, Packs, Events, Profile) that Homebrew draws from what the game has.
  The creator picks a [style](#styles), backgrounds, which tabs show, the logo, the fonts and the
  [pop-ups](#pop-ups), and may add screens of their own next to them.
- **Screens to design yourself**: the templates Classic, Arcade, Minimal,
  Adventure and Showcase, or an empty screen.

**Use another template** switches between them. The designed screens stay in the
file while Realms is on, and the other way around.

## Where it is stored

Everything lives in the game rules as `rules.frontEnd`, beside `rules.table`
(`setup::frontend`, types in `ui/src/api/types.ts`). An untouched front end
is left out of the rules file, so older projects are unchanged and no
migration is needed. Rule set export, addon export, publishing and installing
carry it with the rules; ids inside it (cards, images, opponents) are mapped
like every other id in the rules.

| Part | What it holds |
| --- | --- |
| `enabled` | Homebrew Player shows the front end (needs at least one screen, or `hub`) |
| `hub` | The ready-drawn screens ("Realms"): `enabled`, `style`, `backgrounds` by tab, `hidden` tabs. See [Realms](#realms) |
| `gifts` | The creator's own daily gifts page, a screen with gift parts. Missing: Homebrew draws it. See [The daily gifts page](#the-daily-gifts-page) |
| `loading` | What shows while the game connects to its creator's web address. See [The loading screen](#the-loading-screen) |
| `popups` | The banners on the Realms Home: `seconds` each one stays (missing: 7) and a `list` of up to 5. See [Pop-ups](#pop-ups) |
| `theme` | Background color or image, text, highlight and panel colors, font files (body and heading) or an installed font's name, logo, and the button look |
| `screens` | Each screen: id, name, background, whether it shows the menu bar, and its blocks in drawing order |
| `startScreen` | The screen the game opens on (default: the first) |
| `menu` | The menu bar: items, position (top, bottom, left), color, and whether it also shows on the built-in screens |
| `collection` | How cards the player does not have look (faded, card back, hidden), copy counts, completion, card size, and `binder` (below) |
| `profile` | Profiles on or off, avatars offered, whether an owned card can be an avatar, titles, favorite card |
| `settings` | Which settings players get: animations, enlarging cards, table look |
| `tableLooks` | Extra designs of the game table players can pick (each a full `rules.table`) |

Positions are percent of a 16:9 screen that scales to the window, the same
as the table designer, so a design looks the same on any screen size.

## Realms

The core stores only the few choices above (`setup/hub.rs`). The screens
are in `ui/src/hub/`:

| File | What it is |
| --- | --- |
| `HubShell.tsx` | The frame: tabs, money, player icon, backgrounds, and the pages that open over them |
| `Home.tsx`, `Play.tsx`, `Shop.tsx`, `Decks.tsx`, `Packs.tsx`, `Events.tsx`, `Profile.tsx` | One tab each |
| `HubPage.tsx` | A page over the tabs: title, way back, scenery, and a creator's map in a gold frame with a panel beside it |
| `CampaignSide.tsx`, `RunSide.tsx`, `Cups.tsx`, `Statistics.tsx` | What Realms adds to a campaign's map, a run, the tournaments and the player's record |
| `driver.ts` | What the screens need from the program around them (`HubDriver`): the data, buying, opening packs, saving decks, the table |
| `player/hubDriver.tsx`, `studioHub.tsx` | The two drivers: the real one in Homebrew Player, and one for **Preview as player** that shows everything and changes nothing |
| `styles.ts`, `Styled.tsx` | The [styles](#styles), and what they draw where the creator has no picture yet |
| `goods.ts`, `ways.ts`, `model.ts` | What is for sale, who can be fought, which pop-ups are of today. No React |

Nothing here knows a certain game: every word, card, price and picture comes
from the rules. A tab the game has nothing for (no packs, no shop, no events)
stays away by itself. Home, Play and Decks are always there unless Decks is
hidden.

- **Home**: the pop-ups, up to three things that are on at the right, today's gift
  and quests, the first reward track, and Play.
- **Play**: Campaign, Play online, Against the computer, Split screen. Play
  online hosts and joins matches ([online.md](online.md)); the preview in
  Homebrew only says so and connects to nobody. Against
  the computer lists the opponents marked for free play
  ([ai-opponents.md](ai-opponents.md)) and the two built-in levels. An opponent
  that always plays its own deck brings it; for any other the player picks one.
- **Events**: everything that is on, each with its quests and its own shop, then
  the reward tracks, the daily gifts, and the box for bonus codes with the Unlock
  Packs to open.
- **Shop**: Featured, Events, Decks, Packs, Cards and Cosmetics, filled from every
  shop that is open. A look sold by a shop at its own price is listed once.
- **Campaign maps, runs, tournaments and statistics** open over the tabs, drawn
  the same way. The components are the ones every front end uses
  (`CampaignPlay`, `RunPlay`, `PlayerTournaments`, `PlayerStatsScreen`); inside
  Realms (`useHubMaybe()`) they draw themselves on a `HubPage`. The creator's map,
  stops and buttons stay as designed, 16 to 9; only parts without a look of their
  own take the one of Realms (`styles/hub-pages.css`).
- The creator's own screens, sealed and draft, puzzles, tutorials, replays and the
  match open in a plain frame. Back leads to the tab they were opened from.

The screens are drawn at a height of 1080 and scaled to the window. They use the
theme's logo and fonts; the theme's colors, background and buttons are for
designed screens. The pictures Homebrew brings are in `art/`, drawn for it.
The shimmer of foil packs is left out on these screens: with it a whole pack
vanished when the screen was scaled in WebKit.

## The loading screen

A game with [live updates](live-updates.md) says that it connects when it
opens. `loading` (`setup/loading.rs`) says how that looks; the **Loading
screen** tab designs it beside a preview drawn by the same component
(`ui/src/frontend/LoadingScreen.tsx`). Every field is optional:

| Field | Meaning | Missing |
|---|---|---|
| `text` | One line, at most 80 characters | "Connecting to server…" |
| `backgroundAssetId`, `backgroundFit` | The creator's own picture | The theme's picture; with Realms screens the picture of their home page, in their style |
| `scene` | One of Homebrew's pictures by name | |
| `backgroundColor` | Behind or instead of a picture | The theme's |
| `logoAssetId` | | The theme's logo, else the game's cover and name |
| `textColor`, `accentColor` | Words, and what moves | The theme's |
| `sign` | `bar`, `ring`, `dots` or `none` | `bar` |
| `place` | `center` or `bottom` | `center` |
| `tips` | Up to 30 lines that take turns | None |
| `backdrop` | Movement, as in [the theme](#movement) | The theme's |

The question whether the game may look online and the offer of a new version
stand on the same background, in the theme's panel colors. Nothing moves for
players who turned movement off.

## The daily gifts page

The **Daily gifts** tab designs the page where players take their gift
(`ui/src/live/GiftsDesigner.tsx`), stored as a `Screen` in `rules.frontEnd.gifts`.
Its designs to start from are in `ui/src/live/giftsDesign.ts`. What each day gives,
and the heading, stay with the calendar in `rules.live.login` ([events.md](events.md)).

Its blocks are those of any screen, but for the player badge and the collection,
and four `gifts` blocks:

| `part` | What it draws | Its own fields |
| --- | --- | --- |
| `name` | The calendar's heading | |
| `days` | A box for each day; more than fit scroll, with today in sight | `label` (each day's heading, `#` is its number) and `days: { columns, gap, radius, fill, border, readyFill, readyBorder, imageAssetId, noWords }` |
| `note` | Today's gift, or the next one and when it comes | |
| `take` | The button that takes the gift | `label`, `style` |

Players see it (`ui/src/live/GiftsScreen.tsx`) under Events in Realms, as the whole
page in a designed front end, and in the window that offers the gift when a game
opens. In that window buttons that lead elsewhere stay away. Saving refuses a page
without a visible `take`, and a page without a way back gets a Back button. While
the front end is off, players get Homebrew's own page.

### Styles

`hub.style` names one of seven styles (`HUB_STYLES` in `hub/styles.ts`): Gilded,
Emberforge, Wildwood, Frostbound, Moonveil, Signal and Sunny. A style is colors,
the letters of headings, a button shape, an emblem, usual backgrounds and two
pairs of pack colors.

- **`auto`** is what new games have: the style that goes with the element most
  cards have (`autoStyle`), so it follows the game while it is being made. A name
  this version does not know falls back to the same.
- **Missing** is the first look of these screens. Games from before the styles,
  and the demo game, have none and look exactly as they did: nothing about a
  style is drawn or set for them.

The colors of all Realms style sheets are variables in `styles/hub-colors.css`, in
three families: night (panels), metal (frames and small words) and fire (buttons).
A style turns the hue and the strength of a family in OKLCH and leaves the
lightness, so words are as readable in every style. `styleVars` puts the result
on whatever holds the screens; new CSS for Realms should use these variables, not
colors of its own.

Inside `StyledGame` a missing picture is drawn instead of left out: card packs get
a painted wrapper, card backs an emblem, and cards without art a painting in the
light of their element (one of the scenes or the demo's spells, always the same
for a card). They are only drawn, never saved: a picture the creator adds takes
their place, and pack colors other than the ones packs start with stay. The
studio's lists, editors and card export do not draw them, so a missing picture is
plain to see there. The match table is part of it (`InStyle` around the Realms
table), in Homebrew's Game Studio too.

A new style needs an entry in `HUB_STYLES`; `hubStyles.test.ts` checks that its
pictures exist and its words can be read.

## Pop-ups

Up to five banners that take turns on Home, edited on the **Pop-ups** page under
Events (`/popups`, `ui/src/routes/Popups.tsx`).

| Field | What it is |
| --- | --- |
| `kind` | `set`, `video`, `campaign`, `event` or `custom`: what a new one is filled with, nothing more |
| `label`, `title`, `text`, `button` | The words. Only the title is needed |
| `go` or `link` | What the button does: an action of the game, or a web page (`https` only) |
| `background` | `{ scene }`, one of the pictures Homebrew brings, or `{ imageAssetId }` |
| `shows` | `cards` (with `cards`, five places, and `pack`), `picture` (with `pictureAssetId`), or `nothing` |
| `off`, `dates` | Kept without being shown, or shown only on some days |

A web page never opens by itself: the player sees the address and is asked,
and then their own browser opens it. The Player is only told the pop-up's id and reads the
address from the installed game, so a page cannot open anything else.
Saving refuses a sixth pop-up, a missing title, and a link that is not a whole
`https` address. Cards, packs and pictures of a pop-up are references like any
other in the rules: importing and publishing map them.

## Blocks

| Block | What it does |
| --- | --- |
| Image | An image, filling the box, shown whole, or repeated |
| Text | Text with the card text formatting (`**bold**`, `[color=…]`, `~icon.png~`, fonts), size, color, alignment, heading font |
| Shape or panel | A rectangle or ellipse with fill, outline and rounding |
| Button | A label and an action, with its own look or the theme's |
| Menu | Buttons in a column or a row |
| Game title | The logo from the theme, or the game's name in the heading font |
| Card showcase | Up to 20 cards drawn with the card renderer, optionally fanned |
| Player badge | The player's avatar, name and title; opens the profile |
| Daily gifts part | Only on the [daily gifts page](#the-daily-gifts-page) |
| Collection | The player's collection, with search and filters, inside the box |

A screen's background is a color, an image of the game (`backgroundAssetId`), or one
of the pictures Homebrew brings (`scene`); the image goes first.

Every block has a box, rotation, opacity, a name and can be hidden.

## Movement

Everything here is optional (`setup/motion.rs`, drawn by
`ui/src/frontend/motion.tsx` and `ui/src/styles/motion.css`); a front end
without it is stored and drawn as before.

| Where | Field | What it does |
| --- | --- | --- |
| Front end, or one screen | `transition: { kind, ms }` | How screens change: `fade`, `slide`, `slideUp`, `zoom`, `wipe` (50 to 3000 ms). Going back plays it in reverse. A screen with `none` opens at once |
| Theme, or one screen | `backdrop: { motion, seconds, particles }` | The background picture zooms, pans, rises, or runs by without end; particles in the air: `snow`, `rain`, `embers`, `leaves`, `petals`, `fireflies`, `bubbles`, `stars` (up to 200, with size, speed, color, or a picture of their own) |
| Any block | `motion: { enter, enterDelay, enterMs, loop, loopSeconds, loopAmount, anchor }` | How it appears (fade, from any side, zoom, pop, flip) and keeps moving (`sway`, `float`, `drift`, `pulse`, `spin`, `flicker`, `shake`), around its middle or a side |
| Button look | `hoverMotion`, `pressMotion` | Grow, lift, glow, wiggle, pulse or shine when pointed at; shrink, sink, bounce or flash when pressed. A block without its own uses the theme's |
| Image block | `sheet: { columns, rows, frames, fps }` | The picture is a sprite sheet, played left to right, then down |
| Image block | `scatter: { count, width, vary, anywhere, mirror }` | Up to 100 copies over the box; with a `loop`, each moves at its own moment |
| Animated scenery block | `scene`, `color`, `color2`, `amount`, `speed` | Grass, trees, clouds, water, fire or fog drawn as shapes: no picture needed |

Nothing moves for players who turn **Animations** off in Settings, or whose
system asks for less motion: blocks stand in their final place and particles
are not drawn. Positions of copies and particles come from a fixed spread, so
a screen looks the same each time. During a screen change the old page is
drawn on top of the new one, cannot be clicked and is hidden from screen
readers, then removed.

## Actions

Buttons and menu items do one of a fixed list of actions, so a button can
never do something Homebrew Player does not know:

| Action | In Homebrew Player |
| --- | --- |
| Open a screen | Shows that screen (a screen a button opens cannot be deleted while it is used: saving refuses) |
| Go back | The screen before |
| Play a match | The match setup. "The computer" preselects the built-in Normal opponent or a creator-made one (and its deck); "a second player" preselects hotseat |
| Decks | The player's decks |
| Open packs | The game's card packs, or only the ones in `packs` (hidden in games without packs). Packs marked campaign only never show here |
| Sealed and draft | The game's sealed and draft events (hidden in games without them; see [limited.md](limited.md)) |
| Puzzles | The game's puzzles, in order (hidden in games without them) |
| Tutorial | The game's tutorials, to play again at any time (hidden in games without them) |
| Replays | The player's last matches, to watch again (hidden unless the battle settings turn it on) |
| Collection, Profile, Settings | The built-in screens below, in the game's theme |
| Statistics | The player's record: matches won and lost, by deck and opponent, and the cards they play most (see [player.md](player.md)) |
| Achievements and quests, Looks | What players can reach, unlock and wear (hidden in games without them; see [rewards.md](rewards.md)) |
| Events, Daily gifts, Reward tracks | What is on, the login calendar, and the way to the next prize (hidden in games without them; see [events.md](events.md)) |
| Codes and Unlock Packs | The box for bonus codes, and the Unlock Packs a player can open (hidden in games without them; see [events.md](events.md#bonus-codes)) |
| Tournaments | The game's tournaments (hidden in games without them; see [tournaments.md](tournaments.md)) |
| Campaigns, one campaign, a shop | The game's campaigns, or a shop that belongs to none (see [campaigns.md](campaigns.md)) |
| Runs, one run | The game's runs (hidden in games without them; see [runs.md](runs.md)) |
| What's new | What the last updates added and changed (see [player.md](player.md)) |
| Credits | Everyone credited in the project's Assets panel (see [assets.md](assets.md)) |
| Quit the game | Closes Homebrew Player |

## Built-in screens

Play, Decks, Open packs, Collection, Profile, Settings and Credits are drawn by
Homebrew in the game's theme, with a Back button and, if chosen, the menu
bar.

- **Binders** (`collection.binder`): the collection starts as a shelf with a
  binder for each set, and one for cards without a set. Pages turn with the
  arrows, the arrow keys or a swipe, and a missing card leaves an empty,
  numbered pocket. `columns` and `rows` are the pockets on a page, `order`
  sorts them, `versions` gives every card version a pocket of its own,
  `names` says which card is missing, and `coverColor` (missing: the set's
  color), `coverAssetId` and `pageColor` are the look. Missing: only the list
  of cards. `ui/src/packs/binder.ts` works out the pockets. The Packs screen
  shows the same binders.
- **Collection**: every card; in games with card packs, cards not pulled yet
  are locked and shown as the creator chose. Search, card type, element and
  rarity filters, "only cards I have", copy counts and completion. Clicking a
  card enlarges it.
- **Profile**: display name, an avatar (an image the game offers or a card
  the player has), an outline around it ([rewards.md](rewards.md)), a title from the game's list, and a favorite card. Saved
  by the Player in `profile.json` (see [player.md](player.md)); the name is
  also used as Player 1's name at the table.
- **Credits**: artists by name, the cards showing their pictures, other files
  of theirs, licenses and sources. A game without a designed front end shows
  a Credits section by itself when it credits anyone.
- **Settings**: animations, enlarging cards, and the table look, if the
  creator offers them. Kept on the player's computer.

## Table looks

`rules.table` is the main table. Extra looks are listed under Front End >
Table looks and edited in the table designer (`/table-designer?look=<id>`),
which then saves into that look instead of the main table. A player picks a
look in Settings; the game table draws with it (`frontend/model.ts`
`tableLookFor`). Looks are checked like the main table and their images are
in use like any other.

The table itself gained (for the main table and every look):

- turn bar, button and button text colors, a button image, a player info
  color, and a hand backdrop color or image (`rules.table.theme`);
- a frame image per zone, stretched or nine-sliced (`frame.imageAssetId`,
  `frame.imageSlice`: percent of each edge kept as the border).

## Designing and previewing

The designer canvas is the real renderer (`ui/src/frontend/ScreenRenderer.tsx`)
with handles on top.

- **Pieces** sit in a strip above the canvas: drag one onto the screen, or
  click it (`usePalette.ts`, which the campaign map uses too).
- **Moving and resizing**: drag a block, or pull any side or corner (Shift at
  a corner keeps the shape). A block lines up with the screen's edges and
  middle and with the other blocks, with guides that say so, else it rests on
  the grid; Alt turns both off (`snapping.ts`). Arrow keys nudge, Delete
  removes, Ctrl+D duplicates, Escape lets go.
- **The picked block** has its own toolbar: duplicate, bring forward, send
  backward, center, delete. A double-click on a text or button types in place.
- **Templates** (`templates.ts`, `TemplateGallery.tsx`): layouts (Classic,
  Arcade, Minimal, Adventure, Showcase) times looks (colors, buttons, moving
  background), shown as small real screens (`ScreenThumb.tsx`). A template
  replaces the home and play screens, keeps the others, and only offers what
  the game has. `unreachable` names the parts of the game no button leads to,
  and `withButton` adds one.
- Undo and redo (Ctrl+Z, Ctrl+Y), copy and paste (Ctrl+C, Ctrl+V).

Save reads the latest rules and replaces only `rules.frontEnd`.

**Preview as player** runs the front end in Homebrew with a test profile
(kept in local storage by project) and the Pack test collection. Play, Decks
and Open packs say what they open in the Player and link to Game Studio, the
Deck Builder and Pack test.

## Code

```
ui/src/frontend/model.ts          presets, new screens and blocks, collection counts, table looks
ui/src/frontend/templates.ts      layouts and looks, and what no button leads to
ui/src/frontend/ScreenDesigner.tsx  the canvas, pieces, layers and properties (also for campaign screens)
ui/src/frontend/snapping.ts       where a dragged or stretched block comes to rest
ui/src/frontend/ScreenRenderer.tsx  one screen and its blocks (designer, preview, Player)
ui/src/frontend/FrontEndShell.tsx   navigation and the built-in screens
ui/src/frontend/CollectionView.tsx  the collection grid
ui/src/frontend/controls.tsx        action, button look, menu item, font and card pickers
ui/src/routes/FrontEndStudio.tsx    the Front End tab
crates/cardforge-core/src/setup/frontend.rs  the format and its checks
crates/cardforge-core/src/player.rs          profiles (profile.json)
```

## Tests

- `crates/cardforge-core/tests/frontend.rs`: round trip, every refusal,
  images and opponents in use, profile checks.
- `crates/cardforge-core/tests/player.rs`
  (`a_front_end_travels_with_the_game_and_the_profile_survives_an_update`):
  publish, install with ids mapped, save a profile, update, profile kept.
- `ui/src/frontend.test.tsx`: presets, collection counts, table looks, the tab
  (preset, save, add a button, undo), the preview, the shell.
- `ui/src/ready.test.ts`: lining up and resizing, every template with every look.
- `ui/src/playerFrontEnd.test.tsx`: the Player opens on the home screen,
  plays against the computer, saves the profile, goes back to the library,
  and keeps the plain screens when the front end is off.

## Later

Online profiles are not part of this. They can build on the same format.
