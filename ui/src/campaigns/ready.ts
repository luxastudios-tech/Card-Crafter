// Ready-made campaigns: a shape of map, filled with the game's own decks,
// opponents, money and packs, so a creator starts from something playable.
// Also the tidy layout for a map. No React here, so it is easy to test.
import type { Card, Deck, SetupSnapshot } from "../api/types";
import { currencies, newId } from "../progression/goals";
import type { Reward } from "../progression/goalTypes";
import { newKind, newMap, newStop, type ScreenPreset } from "./model";
import type { After, Campaign, Shop, Stop, StopType } from "./types";

export type ShapeId = "road" | "fork" | "tower" | "grand";
export const SHAPES: { id: ShapeId; name: string; about: string }[] = [
  { id: "road", name: "The road", about: "One way from a welcome to a boss, with a chest and a shop on it." },
  { id: "fork", name: "Fork in the road", about: "The player picks one of two ways, which meet again before the boss." },
  { id: "tower", name: "The tower", about: "Fight after fight, climbing to the boss at the top." },
  { id: "grand", name: "Grand journey", about: "Two regions with bosses, a choice, side ways and a secret chest." },
];

export interface GameParts {
  snap: SetupSnapshot;
  cards: Card[];
  decks: Deck[];
}

type Plan = { key: string; type: StopType; name: string; x: number; y: number; after?: (string | [string, number])[]; boss?: boolean; secret?: boolean; size?: number };

const PLANS: Record<ShapeId, Plan[]> = {
  road: [
    { key: "a", type: "conversation", name: "Welcome", x: 9, y: 66 },
    { key: "b", type: "battle", name: "First fight", x: 23, y: 48, after: ["a"] },
    { key: "c", type: "reward", name: "Chest", x: 37, y: 66, after: ["b"] },
    { key: "d", type: "battle", name: "The bridge", x: 51, y: 46, after: ["c"] },
    { key: "e", type: "shop", name: "Traveling shop", x: 63, y: 70, after: ["d"] },
    { key: "f", type: "battle", name: "The gate", x: 75, y: 50, after: ["d"] },
    { key: "g", type: "battle", name: "Boss", x: 90, y: 30, after: ["f"], boss: true },
  ],
  fork: [
    { key: "a", type: "conversation", name: "Welcome", x: 9, y: 50 },
    { key: "b", type: "choice", name: "The fork", x: 25, y: 50, after: ["a"] },
    { key: "c", type: "battle", name: "High road", x: 42, y: 24, after: [["b", 0]] },
    { key: "d", type: "reward", name: "Lookout", x: 58, y: 22, after: ["c"] },
    { key: "e", type: "battle", name: "Low road", x: 42, y: 76, after: [["b", 1]] },
    { key: "f", type: "shop", name: "Hidden market", x: 58, y: 78, after: ["e"] },
    { key: "g", type: "battle", name: "Crossroads", x: 73, y: 50, after: ["d", "e"] },
    { key: "h", type: "battle", name: "Boss", x: 90, y: 50, after: ["g"], boss: true },
  ],
  tower: [
    { key: "a", type: "conversation", name: "At the door", x: 28, y: 86 },
    { key: "b", type: "battle", name: "First floor", x: 50, y: 82, after: ["a"] },
    { key: "c", type: "battle", name: "Second floor", x: 66, y: 66, after: ["b"] },
    { key: "d", type: "reward", name: "Supplies", x: 48, y: 57, after: ["c"] },
    { key: "e", type: "shop", name: "Peddler", x: 26, y: 58, after: ["c"] },
    { key: "f", type: "battle", name: "Third floor", x: 34, y: 38, after: ["d"] },
    { key: "g", type: "battle", name: "Fourth floor", x: 54, y: 30, after: ["f"] },
    { key: "h", type: "battle", name: "Boss", x: 72, y: 16, after: ["g"], boss: true },
  ],
  grand: [
    { key: "a", type: "conversation", name: "Welcome", x: 7, y: 78, size: 8 },
    { key: "b", type: "battle", name: "First fight", x: 17, y: 62, after: ["a"], size: 8 },
    { key: "c", type: "choice", name: "The fork", x: 28, y: 76, after: ["b"], size: 8 },
    { key: "d", type: "battle", name: "River", x: 40, y: 88, after: [["c", 0]], size: 8 },
    { key: "e", type: "battle", name: "Hills", x: 39, y: 58, after: [["c", 1]], size: 8 },
    { key: "f", type: "reward", name: "Old chest", x: 52, y: 82, after: ["d", "e"], size: 8 },
    { key: "g", type: "battle", name: "Gatekeeper", x: 64, y: 66, after: ["f"], boss: true, size: 11 },
    { key: "h", type: "shop", name: "Town market", x: 80, y: 80, after: ["g"], size: 8 },
    { key: "i", type: "conversation", name: "News from afar", x: 78, y: 52, after: ["g"], size: 8 },
    { key: "j", type: "battle", name: "Mountain pass", x: 90, y: 38, after: ["i"], size: 8 },
    { key: "k", type: "battle", name: "The cave", x: 74, y: 28, after: ["j"], size: 8 },
    { key: "l", type: "reward", name: "Secret chest", x: 90, y: 14, after: ["k"], secret: true, size: 8 },
    { key: "m", type: "battle", name: "The wall", x: 56, y: 32, after: ["k"], size: 8 },
    { key: "n", type: "battle", name: "Final boss", x: 36, y: 22, after: ["m"], boss: true, size: 13 },
  ],
};

const TALK: string[] = ["Welcome, traveler! The road ahead is long, and not everyone on it is friendly.", "Win your way to the end, and the prize is yours."];

/** What a game can give at a stop, the better the later. */
function prize({ snap, cards }: GameParts, big: boolean): Reward {
  const packs = snap.rules.packs?.enabled ? (snap.rules.packs.packs ?? []) : [];
  const pack = packs.find((p) => p.campaignOnly) ?? packs[0];
  const money = currencies(snap.rules)[0];
  if (pack) return { type: "packs", packId: pack.id, count: big ? 3 : 1 };
  if (money) return { type: "currency", ...(money.id ? { currency: money.id } : {}), amount: big ? 200 : 50 };
  const card = cards[big ? cards.length - 1 : 0];
  return card ? { type: "card", cardId: card.id, count: 1 } : { type: "title", title: big ? "Champion" : "Traveler" };
}

/** A shape turned into a campaign and the shops it needs. */
export function readyCampaign(shape: ShapeId, scenery: ScreenPreset, name: string, game: GameParts): { campaign: Campaign; shops: Shop[] } {
  const { snap, cards } = game;
  const decks = game.decks.filter((d) => d.kind !== "secondary");
  const money = currencies(snap.rules)[0];
  const price = (amount: number) => ({ ...(money?.id ? { currency: money.id } : {}), amount });
  const id = newId();
  const shops: Shop[] = [];
  const plan = PLANS[shape];
  const stops = new Map(plan.map((p) => [p.key, p.type === "shop" && !money ? newStop("reward", "Supplies") : newStop(p.type, p.name)]));
  let fights = 0;
  for (const p of plan) {
    const s = stops.get(p.key)!;
    Object.assign(s, { x: p.x, y: p.y, size: p.size ?? (p.boss ? 14 : 10) });
    if (p.secret) s.secret = true;
    if (p.boss) s.color = "#a33327";
    s.after = p.after?.map((a): After => {
      if (typeof a === "string") return { stop: stops.get(a)!.id };
      const from = stops.get(a[0])!;
      return { stop: from.id, ...(from.does.type === "choice" ? { option: from.does.options[a[1]].id } : {}) };
    });
    if (s.does.type === "conversation") s.does = { type: "conversation", lines: TALK.map((text) => ({ text })) };
    if (s.does.type === "choice") {
      const [one, two] = s.does.options;
      const ways = plan.filter((x) => x.after?.some((a) => typeof a !== "string" && a[0] === p.key)).map((x) => x.name);
      s.does = { type: "choice", options: [{ ...one, label: ways[0] }, { ...two, label: ways[1] }] };
    }
    if (s.does.type === "battle") {
      const people = snap.aiOpponents;
      // The strongest-looking opponent waits at the end.
      const who = people.length ? (p.boss ? people[people.length - 1] : people[fights % people.length]) : undefined;
      s.does = { type: "battle", deck: decks[(p.boss ? decks.length - 1 : fights) % (decks.length || 1)]?.id ?? "", ...(who ? { opponent: who.id } : fights === 0 ? { easy: true } : {}) };
      if (money) s.rewards = [{ reward: { type: "currency", ...(money.id ? { currency: money.id } : {}), amount: p.boss ? 100 : 25 } }];
      if (p.boss) s.rewards = [...(s.rewards ?? []), { reward: prize(game, true) }];
      fights++;
    }
    if (s.does.type === "reward") s.rewards = [{ reward: prize(game, false) }];
    if (s.does.type === "shop") {
      const packs = snap.rules.packs?.enabled ? (snap.rules.packs.packs ?? []) : [];
      const shop: Shop = {
        id: newId(),
        name: p.name,
        campaign: id,
        items: [
          ...[...packs].sort((a, b) => Number(!!b.campaignOnly) - Number(!!a.campaignOnly)).slice(0, 2).map((x) => ({ id: newId(), sells: { type: "packs", packId: x.id, count: 1 } as Reward, price: price(50) })),
          ...cards.slice(0, 4).map((c) => ({ id: newId(), sells: { type: "card", cardId: c.id, count: 1 } as Reward, price: price(25), limit: 1 })),
        ],
      };
      shops.push(shop);
      s.does = { type: "shop", shop: shop.id };
    }
  }
  return { campaign: { id, name, map: newMap(scenery), paths: { style: "dashed" }, stops: [...stops.values()].map((s) => (s.after ? s : { ...s, after: undefined })) }, shops };
}

/** A stop that gives a card pack: a reward stop with its reward filled in. */
export function packStop(snap: SetupSnapshot): Stop | null {
  const packs = snap.rules.packs?.packs ?? [];
  const pack = packs.find((p) => p.campaignOnly) ?? packs[0];
  return pack ? { ...newStop("reward", pack.name), does: newKind("reward"), rewards: [{ reward: { type: "packs", packId: pack.id, count: 1 } }] } : null;
}

/** Spread the stops from left to right in the order they open. */
export function tidyMap(stops: Stop[]): Stop[] {
  if (stops.length < 2) return stops;
  const by = new Map(stops.map((s) => [s.id, s]));
  const depth = new Map<string, number>();
  const deep = (s: Stop, on: Set<string>): number => {
    const known = depth.get(s.id);
    if (known !== undefined) return known;
    if (on.has(s.id)) return 0;
    const before = (s.after ?? []).flatMap((a) => (by.has(a.stop) ? [by.get(a.stop)!] : []));
    const d = before.length ? 1 + Math.max(...before.map((b) => deep(b, new Set([...on, s.id])))) : 0;
    depth.set(s.id, d);
    return d;
  };
  stops.forEach((s) => deep(s, new Set()));
  const last = Math.max(...depth.values());
  // A long way winds down the map in rows, turning at each end.
  const rows = Math.ceil((last + 1) / 9);
  const per = Math.ceil((last + 1) / rows);
  const leadsOn = new Set(stops.flatMap((s) => (s.after ?? []).map((a) => a.stop)));
  const out = new Map<string, { x: number; y: number }>();
  for (let d = 0; d <= last; d++) {
    const here = stops.filter((s) => depth.get(s.id) === d).sort((a, b) => Number(!leadsOn.has(a.id)) - Number(!leadsOn.has(b.id)) || a.y - b.y);
    const row = Math.floor(d / per);
    const col = d % per;
    const x = per === 1 ? 50 : 8 + (84 * (row % 2 ? per - 1 - col : col)) / (per - 1);
    const band = 84 / rows;
    here.forEach((s, i) => {
      // Where the way turns down, stops one under the other would hide a path.
      const aside = row > 0 && col === 0 && i % 2 ? (row % 2 ? -9 : 9) : 0;
      // A gentle wave keeps a single road from being a ruler line.
      const wave = here.length === 1 ? (d % 2 ? -1 : 1) * Math.min(7, band / 5) : 0;
      out.set(s.id, { x: Math.round((x + aside) * 2) / 2, y: Math.round((6 + band * row + (band * (i + 1)) / (here.length + 1) + wave) * 2) / 2 });
    });
  }
  return stops.map((s) => ({ ...s, ...out.get(s.id)! }));
}
