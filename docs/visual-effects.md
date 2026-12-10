# Visual effects (animations)

Visual effects are the animations the test bench, Game Studio and CardForge Player show when a card is played, when an ability does something, and when a card is destroyed. A fireball can fly from the card that cast it to the card it hits, a heal can glow on its target, and a destroyed unit can shatter.

They are only for show. They never change what happens in a match, and turning them off changes nothing about the game.

## Where they are set

There are three places, from the most general to the most specific:

1. **Game setup → Visual effects** holds the effects themselves (see [Making an effect](#making-an-effect)). This is the eighth setup kind. It is stored like the others, in the `visual_effects` table (migration 8), and it is included in rule sets, addons and published games.
2. **Game setup → Card types → Visual effects** sets defaults for every card of a type:
   - **When a card is played**
   - **When a card is destroyed** (it leaves a play zone for a zone that is not a play zone, such as the discard pile)
   - **When an ability runs any other action**: the fallback for any action that has no row of its own
   - **When an ability uses {action}**: one row per card action (Deal damage, Heal, Draw cards, a custom Lua effect and so on), added with **Add a card action**
3. **Cards → (a card) → Effects tab** overrides these for one card:
   - **This card**: played and destroyed
   - **Its abilities**: one row per ability on the card ("When Fireball is used")
   - **Its actions**: per action, like the card type rows

Each row picks a visual effect, **Default** (use the next level down), or **No effect** (play nothing, even if the card type has one). **Options** on a row changes the color, size (×0.25 to ×4) and speed (×0.25 to ×4) for that one use, so one Fireball effect can be blue on an ice card. The small play button previews the row.

### Which one plays

- **Played:** the card's own setting, then its type's setting.
- **Destroyed:** the card's own setting, then its type's setting. A card moved away by its type's "after play" zone (a spell going to the discard pile) does not count as destroyed. Neither do cards attached to it that fall off with it.
- **An ability does something:** the card's setting for that ability is used first. It plays once for the whole ability, from the card to all of its targets. If the ability has no setting, each action looks in this order: the card's setting for that action, the type's setting for that action, then the type's "any other action".

## Making an effect

**Game setup → Visual effects → New** opens the editor. **Start from a preset** fills it from Fireball, Lightning, Ice shard, Heal, Summon, Shatter, Slash or Buff, and **Preview** plays it on two sample cards.

An effect is a list of **layers** that play together. Each layer has:

| Setting | What it does |
| --- | --- |
| Kind | **Projectile** (flies from the source to each target), **Beam** (a line from source to target), **Burst** (an expanding flash), **Ring** (a shockwave), **Particles** (sparks flying out), **Glow** (the card glows), **Shake** (the card shakes), **Flash** (the card flashes), **Text** (a word or number floats up) |
| Plays at | The target, or the source (the card using the ability) |
| Colors | A main color and an optional second color for gradients and trails |
| Glyph or image | A symbol or emoji (🔥, ❄, ✦), or an image from the asset library, for projectiles, particles and text |
| Size | 0.1 to 10 |
| Delay and duration | In milliseconds (duration 50 to 10,000, delay up to 10,000), so layers can follow each other (the burst starts when the fireball arrives) |
| Easing | Ease out, ease in, linear or bounce |
| Count | How many particles (up to 100) |
| Trail, arc, spin | A fading trail and a curved path for projectiles; a spinning glyph |
| Opacity | 0 to 1 |

An effect holds at most 12 layers. Images are checked like any other asset reference, so a visual effect that uses an image can't lose it.

## Drawing cards

A card drawn into a hand can slide there from the zone it came from, turn over on the way or fade in, and a visual effect can play where it lands. This is set per source zone under **Game setup → Rules → Table → Cards drawn from here** (see [game setup](game-setup.md#table)). The opponent's draws fly a card back to their hand. Code: `ui/src/vfx/draw.ts`.

## Turning them off

The table bar on the test bench and in Game Studio has an **Animations** checkbox. The choice is saved on this computer. Animations also stay off when the system asks for reduced motion.

## How it works

- Card settings are stored in the card's values under the reserved key `$visuals`. Field ids are UUIDs, so this key can't collide with one. The key moves with the card through type changes (it is never parked), rule sets, addons, publishing, and JSON and CSV export. In a CSV it is one JSON column that names effects by name.
- Card type defaults are `visuals` in the card type's data.
- The engine adds an `effectApplied` event each time a resolving ability runs an action: source card, ability, action and targets. It is filtered by the same hidden-information rules as every other event: a viewer who can't see the card can't see which card or ability it was, and only gets targets they can see. The UI uses these events, along with `cardPlayed` and `cardMoved`, to pick what to play. They don't appear in the match log people read.
- Animations are drawn with the Web Animations API in an overlay above the table, using the same positions the cards had on screen. A card that has just moved (a destroyed target) is drawn where it was.

Code: `crates/cardforge-core/src/setup/visuals.rs` (data and validation), `ui/src/vfx/` (player, editor, resolution order and table hook).
