# Chain Lightning (example custom effect)

A complete custom effect you can copy, install and change. It deals damage to
the chosen card, then jumps to other random cards on the same side of the
same zone, dealing one less damage with each jump.

## Install it

1. In CardForge, open **Settings, Folders** and click **Show** next to the
   custom effects folder (by default `Documents\CardForge\CustomEffects`).
2. Copy this whole `chain-lightning` folder into it.
3. Open the **Effects** screen and click **Reload**. "Chain Lightning" is
   listed under Custom effects with its three settings.

## Use it

1. Open a card with an Abilities field (for example a Spell) and add an
   ability: **When this card is played**, target **one enemy Unit**.
2. Add a step, pick **Chain Lightning** in the effect list, and fill in the
   generated form (Damage, Jumps, Card field to damage).
3. Open the **Test bench**, give a player that card, put a few Units on the
   other side, and play it. The log shows which cards were hit.

## Change it

- `effect.json` describes the effect: its id, settings and permissions. See
  `docs/extensions.md`.
- `main.lua` is the script. It can read the board as its player sees it and
  queue actions; see `docs/scripting.md` for the full API.
- After editing, click **Reload** on the Effects screen. If the script has a
  syntax error, the effect is listed as invalid with the reason. If it fails
  while running, the match log says so and the effect changes nothing.

The id `example.chain-lightning` is permanent: cards store it. To make your
own effect from this one, give it a new id such as `yourname.my-effect`.
