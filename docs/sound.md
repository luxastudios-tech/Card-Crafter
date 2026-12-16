# Sound effects and music

A game can play a sound when something happens in a match or in its front end, and loop music behind its menus and its matches. Sounds are only for show: they never change what happens in a match, and turning them off changes nothing about the game.

## Where they are set

**Game setup → Rules → Sound and music.** Every row has a sound picker, a ▶ button that plays the chosen sound, and a volume slider (0 to 100%).

The picker lists the project's sound files. Its first entry, **Upload sound…**, imports an MP3, OGG, WAV or FLAC file into `assets/sounds/` (the same import as **Game files → Assets**) and picks it.

### Music

| Row | When it plays |
| --- | --- |
| **Menu music** | Loops on the game's own screens (its front end) in CardForge Player. The Front End tab's preview stays silent. |
| **Battle music** | Loops while a match is running: on the test bench, in Game Studio and in CardForge Player. When the match screen closes, the menu music comes back. |

Tracks fade into each other over about half a second.

### Sound effects

| Event | Plays when |
| --- | --- |
| Match starts | a match begins |
| Turn starts | a player's turn begins |
| Cards drawn | cards are drawn (once per draw, however many cards) |
| Card played | a card is played |
| Ability used | an ability is used or triggers (not when the same update has an attack or block: that sound is used instead) |
| Attack | a card attacks |
| Block | a card blocks |
| Damage | a card or a player takes damage |
| Card destroyed | a card leaves a play zone for a zone that is not a play zone, the same rule as the "destroyed" visual effect (a spell going to the discard pile after it is played does not count) |
| Card discarded | a card is discarded |
| Shuffle | a deck or other zone is shuffled |
| Token created | a token is created |
| Match won / Match lost | the match ends. The player at the device hears won or lost; when testing both sides, the bench plays won |
| Pack opened | a card pack is torn open (in CardForge Player, and in Card packs → Try opening) |
| Front end button | a button on the game's own screens is pressed |

Events with no sound are silent. Several events of the same kind in one update play their sound once, and different sounds in one update play a little apart, in order.

The events are the engine's own events, the same for every game, so no game's rules are built into CardForge.

## The player's volume

Each sound plays at its own volume times the player's settings, which are saved on the computer:

- **CardForge:** **Settings → Sound**: a switch for all sound, and Master, Sound effects and Music volumes.
- **CardForge Player:** the game's **Settings** screen shows the same controls when the game has any sound.
- The table bar on the test bench and in Game Studio has a **Sound** checkbox next to **Animations**.

The ▶ buttons in the editor ignore these settings, so a creator always hears what they pick.

## How it works

- The settings are `sound` in the game rules: `events` (event name → `{ assetId, volume }`), `menuMusic` and `battleMusic`. `volume` is left out at 100. A game without sounds has no `sound` at all. Unknown event names and volumes over 100 are refused when the rules are saved. Code: `crates/cardforge-core/src/setup/sound.rs`.
- Sound files are assets of the `sounds` kind (migration 11 adds it to the `assets` table). Their type is found from the first bytes like every other asset: MP3 (an ID3 tag or an MPEG audio frame), OGG, WAV and FLAC.
- Every sound the rules use is a reference like any other asset reference, so a sound in use can't be removed by mistake, and rule sets, addons (`assets/sounds/` in the package) and published games carry the files with them.
- In the window, sounds play through `<audio>` elements pointed at the asset (`cfasset`) URL; the window's content security policy allows media from there. If Windows blocks audio before the first click, the music starts on the first click or key press.
- Match sounds are worked out from the same match log events as the animations (`ui/src/audio/useGameSounds.ts`), so a player only hears what their view of the match shows. Music uses claims: the front end claims the menu music, a running match claims the battle music, and the newest claim plays (`ui/src/audio/player.ts`).

## Not yet

- Sounds per card type or per card (a card's own "played" sound). Events are game-wide for now.
- Sounds for the turn timer, choices and hand-over screens.
