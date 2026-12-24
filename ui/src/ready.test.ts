import { describe, expect, it } from "vitest";
import { newStop, problemsOf } from "./campaigns/model";
import { SHAPES, packStop, readyCampaign, tidyMap } from "./campaigns/ready";
import type { Stop } from "./campaigns/types";
import { actionsOf, startScreen, withButton } from "./frontend/model";
import { LAYOUTS, LOOKS, fromTemplate, unreachable, withLook } from "./frontend/templates";
import { pulled, rest } from "./frontend/snapping";
import { forCampaign, itemsOf, readyShop, withoutTab } from "./shop/model";
import { packsToday, payments, shopPacks } from "./packs/pay";
import { addDays, isOn, timeLeft, whenText } from "./shop/dates";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import type { CardPack, Deck, PackStatus, SetupSnapshot } from "./api/types";

const cards = demoCards();
const decks = ["d1", "d2"].map((id) => ({ id, name: id, cards: [] }) as unknown as Deck);
const pack = (id: string, more: Partial<CardPack> = {}): CardPack => ({ id, name: id, cardsPerPack: 5, cards: cards.map((c) => c.id), ...more }) as CardPack;
const game = (rich: boolean): SetupSnapshot => {
  const snap = demoSnapshot();
  if (!rich) return snap;
  const currency = { name: "Gold", icon: "", starting: 0, perWin: 5, perLoss: 0, perMatch: 0, minTurns: 0 };
  return { ...snap, rules: { ...snap.rules, packs: { enabled: true, packs: [pack("open"), pack("deep", { campaignOnly: true })], shop: { enabled: true, currency } } } };
};

describe("ready-made campaigns", () => {
  for (const s of SHAPES)
    it(`${s.name} can be played from start to end`, () => {
      const { campaign, shops } = readyCampaign(s.id, "meadow", "Test", { snap: game(true), cards, decks });
      expect(problemsOf(campaign, { list: [campaign], shops }, new Set(["d1", "d2"])).size).toBe(0);
      expect(shops).toHaveLength(1);
      expect(shops[0].campaign).toBe(campaign.id);
      for (const x of campaign.stops!) for (const v of [x.x, x.y]) expect(v > 2 && v < 98).toBe(true);
    });

  it("works for a game without packs, money or decks", () => {
    const { campaign, shops } = readyCampaign("grand", "plain", "Test", { snap: game(false), cards, decks: [] });
    expect(shops).toEqual([]);
    expect(campaign.stops!.some((s) => s.does.type === "shop")).toBe(false);
    const missing = new Set([...problemsOf(campaign, { list: [campaign] }, new Set()).values()].flat());
    expect([...missing]).toEqual(["Choose the opponent's deck."]);
  });

  it("makes a card pack stop, with a campaign-only pack if there is one", () => {
    expect(packStop(game(false))).toBeNull();
    expect(packStop(game(true))).toMatchObject({ name: "deep", does: { type: "reward" }, rewards: [{ reward: { type: "packs", packId: "deep", count: 1 } }] });
  });

  it("tidies a map in the order stops open, whatever the shape", () => {
    const { campaign } = readyCampaign("grand", "plain", "Test", { snap: game(true), cards, decks });
    const out = tidyMap(campaign.stops!.map((s) => ({ ...s, x: 50, y: 50 })));
    for (const s of out) for (const v of [s.x, s.y]) expect(v >= 2 && v <= 98).toBe(true);
    expect(new Set(out.map((s) => `${s.x},${s.y}`)).size).toBe(out.length);
    // Only places change, and a circle (from a hand-made file) does not hang it.
    expect(out.map((s) => s.after)).toEqual(campaign.stops!.map((s) => s.after));
    const [a, b]: Stop[] = [newStop("reward"), newStop("reward")];
    expect(tidyMap([{ ...a, after: [{ stop: b.id }] }, { ...b, after: [{ stop: a.id }] }])).toHaveLength(2);
  });
});

describe("dragging on a screen", () => {
  const box = { x: 20, y: 20, w: 20, h: 10 };
  it("lines up with other blocks and the middle, else rests on the grid", () => {
    const other = { x: 60.3, y: 70, w: 20, h: 10 };
    const near = rest({ ...box, x: 60.7 }, "move", [other], 1);
    expect(near.box.x).toBeCloseTo(60.3);
    expect(near.guides.x).toEqual([60.3]);
    expect(rest({ ...box, x: 40.4 }, "move", [], 1).box.x).toBeCloseTo(40);
    expect(rest({ ...box, x: 23.4, y: 23.4 }, "move", [], 1)).toMatchObject({ box: { x: 23, y: 23 }, guides: { x: [], y: [] } });
    expect(rest({ ...box, x: 60.7 }, "move", [other], 1, true).box.x).toBe(60.7);
  });
  it("pulls one side or corner and leaves the opposite one", () => {
    expect(pulled(box, "nw", 5, 2)).toEqual({ x: 25, y: 22, w: 15, h: 8 });
    expect(pulled(box, "se", 10, 0, true)).toEqual({ x: 20, y: 20, w: 30, h: 15 });
    const shut = rest(pulled(box, "w", 40, 0), "w", [], 0).box;
    expect(shut.x + shut.w).toBeCloseTo(40);
    expect(shut.w).toBeGreaterThan(0);
  });
});

describe("front end templates", () => {
  it("build a home screen for every layout and look, leading to every part of the game", () => {
    const { rules } = game(true);
    for (const l of LAYOUTS)
      for (const k of LOOKS) {
        const front = withLook(fromTemplate(l.id, {}, rules, cards.map((c) => c.id)), k);
        const start = startScreen(front)!;
        expect(new Set(start.blocks!.map((b) => b.id)).size).toBe(start.blocks!.length);
        expect(front.theme?.accentColor).toBe(k.theme.accentColor);
        expect(unreachable(front, rules)).toEqual([]);
        // The core refuses any other way to write a color.
        for (const c of JSON.stringify(front).match(/#[^"]*/g)!) expect(c).toMatch(/^#[0-9a-f]{6}$/i);
      }
  });
  it("offers a button for a part added later, and puts it before Settings", () => {
    const { rules } = game(false);
    const front = fromTemplate("classic", {}, rules, []);
    const later = game(true).rules;
    const [packs] = unreachable(front, later);
    expect(packs.action.type).toBe("packs");
    const next = withButton(front, packs.label, packs.action);
    expect(unreachable(next, later)).toEqual([]);
    const kinds = actionsOf(next).map((a) => a.type);
    if (kinds.includes("settings")) expect(kinds.indexOf("packs")).toBeLessThan(kinds.indexOf("settings"));
  });
});

describe("shops with tabs", () => {
  it("keeps every item on a shelf when tabs go", () => {
    const shop = readyShop();
    const shelf = shop.tabs!.find((t) => t.shows.type === "items")!;
    const full = { ...shop, items: [{ id: "i", sells: { type: "title" as const, title: "Rich" }, price: { amount: 1 }, tab: shelf.id }] };
    expect(itemsOf(full, shelf)).toHaveLength(1);
    expect(withoutTab(full, shelf.id).items![0].tab).toBeUndefined();
    expect(forCampaign(full, "c").tabs).toHaveLength(1);
  });
  it("never offers campaign-only packs", () => {
    const { packs } = game(true).rules;
    expect(shopPacks(packs).map((p) => p.id)).toEqual(["open"]);
    expect(shopPacks(packs, ["deep"]).map((p) => p.id)).toEqual([]);
  });
});

describe("limited time", () => {
  it("counts both days, and says what is left", () => {
    const d = { from: "2026-12-24", until: "2026-12-31" };
    expect(["2026-12-23", "2026-12-24", "2026-12-31", "2027-01-01"].map((x) => isOn(d, x))).toEqual([false, true, true, false]);
    expect(isOn(undefined)).toBe(true);
    expect(isOn({ until: "2026-12-31" }, "2020-01-01")).toBe(true);
    expect(timeLeft(d, "2026-12-31")).toBe("Last day");
    expect(timeLeft(d, "2026-12-30")).toBe("2 days left");
    expect(timeLeft(d, "2026-12-24")).toMatch(/^Until /);
    expect(whenText(d, "2026-12-01")).toMatch(/^Starts /);
    expect(whenText(d, "2027-01-02")).toMatch(/^Ended /);
    expect(addDays("2026-12-30", 3)).toBe("2027-01-02");
  });

  it("takes packs off the shelf outside their days, but not those a player was given", () => {
    const over = pack("over", { dates: { until: "2020-01-01" } });
    const status = { granted: {} } as PackStatus;
    expect(packsToday([pack("open"), over], status).map((p) => p.id)).toEqual(["open"]);
    const given = { ...status, granted: { over: 1 } };
    expect(packsToday([over], given)).toHaveLength(1);
    const pay = payments({ enabled: true, packs: [over] }, given);
    expect([pay.free(over), pay.most(over), pay.granted(over)]).toEqual([false, 1, 1]);
  });
});
