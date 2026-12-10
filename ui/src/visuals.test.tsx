// Visual effects on the table: which effects play for which match events,
// using the real demo content (its effects, card type defaults and the
// Fireball card's own choice).
import { describe, expect, it } from "vitest";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { Card, MatchLogLine, MatchView } from "./api/types";
import { planVisuals, shownInLog } from "./vfx/useTableVisuals";
import { effectDuration } from "./vfx/play";
import { pickAction, pickPlayed } from "./vfx/resolve";

const snap = demoSnapshot();
const cards = demoCards();
const byName = (n: string) => cards.find((c) => c.name === n)!;
const map = new Map(cards.map((c) => [c.id, c]));
const fx = (n: string) => snap.visualEffects.find((v) => v.name === n)!;

const view = {
  zones: [
    { zone: "hand", role: "hand" },
    { zone: "field", role: "play" },
    { zone: "discard", role: "discard" },
  ],
} as unknown as MatchView;

let seq = 0;
const line = (event: Record<string, unknown>): MatchLogLine => ({ seq: ++seq, turn: 1, text: "", event: event as MatchLogLine["event"] });
const zone = (z: string) => ({ zone: z, owner: 0 });

describe("visual effects on the table", () => {
  it("plays the Fireball card's own effect once, from the card to its target", () => {
    const fireball = byName("Fireball");
    const ability = (fireball.values.abilities as { id: string }[])[0].id;
    const plan = planVisuals(
      [
        line({ type: "cardPlayed", instance: 7, cardId: fireball.id, player: 0, to: zone("field") }),
        line({ type: "effectApplied", source: 7, cardId: fireball.id, controller: 0, ability, effect: "cardforge.damage", targets: [{ type: "card", instance: 12 }] }),
        line({ type: "abilityResolved", source: 7, cardId: fireball.id, controller: 0, ability: "Fireball" }),
        // The spell then moves to the discard pile: that is not "destroyed".
        line({ type: "cardMoved", instance: 7, cardId: fireball.id, from: zone("field"), to: zone("discard"), cause: "effect" }),
      ],
      view,
      snap,
      map,
    );
    expect(plan).toHaveLength(1);
    expect(plan[0].picked.name).toBe("Fireball");
    expect(plan[0].from).toBe(7);
    expect(plan[0].to).toEqual([12]);
  });

  it("uses the card type's defaults: Units summon, strike and shatter", () => {
    const scout = byName("Ember Scout");
    const plan = planVisuals(
      [
        line({ type: "cardPlayed", instance: 3, cardId: scout.id, player: 0, to: zone("field") }),
        line({ type: "effectApplied", source: 3, cardId: scout.id, controller: 0, ability: "attack", effect: "cardforge.damage", targets: [{ type: "player", player: 1 }] }),
        line({ type: "abilityResolved", source: 3, cardId: scout.id, controller: 0, ability: "Attack" }),
        line({ type: "cardMoved", instance: 3, cardId: scout.id, from: zone("field"), to: zone("discard"), cause: "stateCheck" }),
      ],
      view,
      snap,
      map,
    );
    expect(plan.map((p) => p.picked.name)).toEqual(["Summon", "Strike", "Shatter"]);
    expect(plan[1].to).toEqual([{ player: 1 }]);
  });

  it("lets a card turn effects off or replace an action", () => {
    const scout = byName("Ember Scout");
    const quiet: Card = { ...scout, values: { ...scout.values, $visuals: { played: { off: true }, actions: { "cardforge.damage": { effect: fx("Fireball").id, speed: 2 } } } } };
    expect(pickPlayed(snap, quiet)).toBeNull();
    const p = pickAction(snap, quiet, "cardforge.damage")!;
    expect(p.name).toBe("Fireball");
    expect(effectDuration(p.effect, p.slot)).toBe(Math.round(effectDuration(p.effect) / 2));
    // An action the type sets nothing for plays nothing.
    expect(pickAction(snap, quiet, "cardforge.draw")).toBeNull();
  });

  it("an ability set to no effect plays nothing for its actions", () => {
    const fireball = byName("Fireball");
    const ability = (fireball.values.abilities as { id: string }[])[0].id;
    const muted: Card = { ...fireball, values: { ...fireball.values, $visuals: { abilities: { [ability]: { off: true } } } } };
    const plan = planVisuals(
      [line({ type: "effectApplied", source: 7, cardId: fireball.id, controller: 0, ability, effect: "cardforge.damage", targets: [{ type: "card", instance: 12 }] })],
      view,
      snap,
      new Map([[fireball.id, muted]]),
    );
    expect(plan).toEqual([]);
  });

  it("keeps action reports out of the log people read", () => {
    expect(shownInLog(line({ type: "effectApplied" }))).toBe(false);
    expect(shownInLog(line({ type: "cardPlayed" }))).toBe(true);
  });
});
