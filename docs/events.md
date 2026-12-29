# Events, login gifts, reward tracks, bonus codes and Unlock Packs

What brings players back to a published game. Everything here is optional and
off until a game uses it: a project that does not is saved exactly as before.
It all works offline and goes by the player's own clock.

Set up on the **Events** screen (`ui/src/routes/Events.tsx`), stored in the game
rules as `rules.live` (`crates/cardforge-core/src/setup/live.rs`), and published
with the game. A shop's own extras (banners, daily deals, bundles, limits) are in
[campaigns.md](campaigns.md#shops).

## Days

`dates: { from, until, yearly }` (`setup/dates.rs`, `ui/src/shop/dates.tsx`).
Days are written `2026-12-31`, both count, and either may be missing. With
`yearly` the days come back every year; an event over New Year works too.

## Events

| Field | What |
| --- | --- |
| `name`, `description`, `dates` | Written once |
| `announce` | Players are told this many days ahead (0 to 60) |
| `banner`, `shops` | Title, text, picture and color; stands at the top of those shops while the event is on, with a countdown |
| `currencies`, `items`, `packs`, `decks`, `campaigns`, `tracks` | What comes and goes with it, by id. An item is `shop id/item id` |
| `quests` | Goals as in [rewards.md](rewards.md), open for the whole event, each done once. They start over when a yearly event comes back |
| `leftover` | What becomes of its currency on the last day: `expire`, `keep`, or `convert` with `into: { to, per, gives }` |

An event does not switch anything itself. Whenever rules are saved, `stamp`
gives everything it lists the event's days, so shops, packs and campaigns only
ever look at their own `dates`. One thing can belong to one event only.
Anything deleted from the game leaves its events by itself, and deleting an
event keeps what it had, without the days.

A closed campaign leaves the list and refuses battles; the player's place in it
is kept. A currency can only turn into one that stays.

Leftovers are settled the next time the game is opened, whenever that is. An
exchange rounds down: with 10 for 1, 39 turn into 3 and the other 9 are gone. An
event without a last day never ends, so nothing is lost or exchanged.

## Daily login gifts

`login: { enabled, name, days, again, inARow }`: up to 62 days of rewards. The
player takes one gift a day; without `inARow` a missed day costs nothing. With
`again` the calendar starts over after the last gift; without it the calendar is
over then, also with `inARow`. Setting the clock back brings no second gift.
Neither a gift nor a step of a track can give a
[campaign only](card-packs.md) pack. Creators can design the page:
[front-end.md](front-end.md#the-daily-gifts-page).

## Reward tracks

Up to 20 `tracks`, each with points for a win, a loss, every finished match and
every quest done, and up to 100 `steps` of `{ points, rewards }`. Prizes are
given as soon as the points are reached, each once. With `dates`, or as part of
an event, a track is a season: points count only then and start at 0 the next
time. Without days it never ends.

## Bonus codes

Up to 500 `codes`: `{ id, code, message, dates, off, rewards }`. A player types the
code under **Enter a code** and gets its rewards, once (`progress.codes` keeps the
code's id, so changing the word gives nobody a second go). A code is 3 to 40
letters and digits; capitals, spaces and dashes make no difference
(`plain_code`). `Library::redeem_code` (`crates/cardforge-core/src/codes.rs`)
answers it.

A published game holds no words: each code is replaced by its `digest`, a SHA-256
fingerprint of the code's id and its plain text. The game works offline, so it
can't count how many players use a code, and a short word can be found by trying
many. **Make one up** writes a code of 12 random characters.

## Unlock Packs

Up to 100 `unlockPacks`: packs of rewards rather than cards, torn open the same
way. Each has a `name`, `description` and `look` (as a [card pack](card-packs.md)),
the `rewards` that are always in it, and `draws` things picked from `chances`
(`{ weight, reward }`, up to 100). One pack never holds the same chance twice, and
decks, looks and titles the player has already are not drawn. A pack that would
give nothing stays closed. A pack can't hold another Unlock Pack.

Anything that gives [rewards](rewards.md#rewards) can give one, and shops can sell
one: the pack's editor puts it into a shop at a price. Packs wait in
`progress.unlocks` until the player opens them (`Library::open_unlock_pack`).
Players see what can be inside, with the odds for someone who has none of it yet,
before they buy and before they open.

## What players see

An **Events** page (events with countdown, quests and buttons to their shops and
campaigns; tracks; the calendar), the day's gift when they open the game, and
news in the corner. The front end has buttons for events, daily gifts,
reward tracks, and codes and Unlock Packs; the Events screen offers to add one that is missing.

The [Realms](front-end.md#realms) front end has all of this on its Events tab, with a shortcut
to the first track, the gift and the quests on Home. The banners on Home are
[pop-ups](front-end.md#pop-ups).

Where a player is stands in `progress` of `collections/<game id>.json`, by id, so
it survives updates and renames (`crates/cardforge-core/src/live.rs`).

## Playing as a new or a rich player, on any day

**Try as a player** opens the saved game in Homebrew Player, in a window of its
own: as a new player, or with 100,000 of every currency, on the day you pick.
A bar on top moves the day and changes the player.

- `publish_trial` builds the game with a key made for this one time and records
  nothing: version, history and publisher key stay as they are.
- The game and its player live in `homebrew-preview` in the system's temporary
  folder, never among installed games. They are deleted when the preview is
  closed or Homebrew quits; leftovers of a crash go the next time.
- The Player reads `CARDFORGE_PREVIEW` (`{"persona":"new","day":"2026-12-24"}`).
  Only then does it move its day (`dates::pretend`) and answer `preview_set`.

## Themes

**Themes** (`ui/src/routes/Themes.tsx`) gives the whole game one look:
`restyle` in `ui/src/frontend/gameTheme.ts` changes the front end's theme, which
menus, shops, campaign maps and pack opening follow, and the table's colors. A
color that is not one of a look's own counts as chosen by hand and stays, unless
the creator asks to change those too. Pictures, layouts and texts always stay.

## Tests

- `crates/cardforge-core/tests/live.rs`, and the tests in `src/live.rs`,
  `src/deals.rs` and `src/setup/dates.rs`
- `crates/cardforge-core/tests/unlocks.rs` and `ui/src/unlocks.test.tsx` (codes and
  Unlock Packs)
- `ui/src/live.test.tsx`
- `e2e/specs/events.e2e.js` and `e2e/specs/player/preview.e2e.js` (a game made by
  `publish_demo --rewards --live`)
