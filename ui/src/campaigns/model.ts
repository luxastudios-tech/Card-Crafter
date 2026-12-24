// Words, defaults, starting screens and tidying for campaigns. No React
// here, so it is easy to test.
import { tidyBanner } from "../live/model";
import type { Block, GameRules, Screen } from "../api/types";
import { newId } from "../progression/goals";
import type { Reward } from "../progression/goalTypes";
import { tidyRun } from "../runs/model";
import type { After, Campaign, CampaignPart, CampaignRules, CampaignView, Shop, Stop, StopKind, StopReward, StopType } from "./types";

export const STOP_TYPES: { type: StopType; label: string; about: string }[] = [
  { type: "battle", label: "Battle", about: "A match against a computer opponent." },
  { type: "conversation", label: "Conversation", about: "Someone talks to the player, line by line." },
  { type: "reward", label: "Reward", about: "Gives something, or lets the player pick from several things." },
  { type: "shop", label: "Shop", about: "A campaign shop the player can come back to." },
  { type: "choice", label: "Choice", about: "The player picks one option. Paths can wait for a certain option, so the map splits." },
];
export const stopType = (t: StopType) => STOP_TYPES.find((x) => x.type === t)!;

/** Drawn on stops without a picture of their own (24 by 24). */
export const STOP_ICONS: Record<StopType, string> = {
  battle: "M5 4l9 9 M19 4l-9 9 M7 15l-3 3 2 2 3-3 M17 15l3 3-2 2-3-3 M5 12l6 6 M19 12l-6 6",
  conversation: "M4 5h16v11h-9l-4 4v-4H4Z M8 9h8 M8 12h5",
  reward: "M4 10h16v4H4Z M6 14v6h12v-6 M12 10v10 M12 10C10 6 7 6 7 8s3 2 5 2c2 0 5 0 5-2s-3-2-5 2Z",
  shop: "M4 9l2-5h12l2 5 M4 9h16 M5 9v11h14V9 M10 20v-6h4v6",
  choice: "M12 21v-7 M12 14L5 7 M12 14l7-7 M5 7v5 M5 7h5 M19 7v5 M19 7h-5",
};

/** The parts a stop's own screen can show. */
export function partsOf(t: StopType): CampaignPart[] {
  if (t === "conversation") return ["conversation", "name", "rewards"];
  if (t === "choice") return ["choices", "name"];
  if (t === "shop") return ["goods", "money", "continue", "name"];
  if (t === "reward") return ["rewards", "continue", "name"];
  return ["continue", "rewards", "money", "name"];
}
/** Without this part a player could not go on. */
export const neededPart = (t: StopType): CampaignPart => (t === "conversation" ? "conversation" : t === "choice" ? "choices" : "continue");

export function lacksPart(screen: Screen | undefined, t: StopType): boolean {
  return !!screen && !(screen.blocks ?? []).some((b) => b.kind === "campaign" && b.part === neededPart(t) && !b.hidden);
}

export type ScreenPreset = "plain" | "meadow" | "forest" | "sea" | "cavern" | "night";
export const SCREEN_PRESETS: { id: ScreenPreset; name: string }[] = [
  { id: "plain", name: "Plain" },
  { id: "meadow", name: "Meadow (swaying grass)" },
  { id: "forest", name: "Forest (trees and leaves)" },
  { id: "sea", name: "Seaside (waves)" },
  { id: "cavern", name: "Cavern (fire and embers)" },
  { id: "night", name: "Night (stars and fireflies)" },
];

const scene = (id: string, name: string, s: Extract<Block, { kind: "scenery" }>["scene"], y: number, h: number, extra: Partial<Extract<Block, { kind: "scenery" }>> = {}): Block => ({ id, name, kind: "scenery", scene: s, box: { x: 0, y, w: 100, h }, ...extra });

/** What lies behind a stop's parts. */
export function presetBackground(p: ScreenPreset): Pick<Screen, "backgroundColor" | "backdrop" | "blocks"> {
  switch (p) {
    case "plain":
      return { blocks: [] };
    case "meadow":
      return { backgroundColor: "#7fb6d9", backdrop: { seconds: 40, particles: { kind: "petals", count: 14 } }, blocks: [scene("sky", "Clouds", "clouds", 0, 40, { opacity: 0.8 }), scene("grass", "Swaying grass", "grass", 72, 28)] };
    case "forest":
      return { backgroundColor: "#28402f", backdrop: { seconds: 40, particles: { kind: "leaves", count: 18 } }, blocks: [scene("trees", "Trees", "trees", 30, 62), scene("fog", "Mist", "fog", 55, 45, { opacity: 0.5 }), scene("grass", "Swaying grass", "grass", 82, 18)] };
    case "sea":
      return { backgroundColor: "#8cc7e3", blocks: [scene("sky", "Clouds", "clouds", 0, 40), scene("waves", "Waves", "water", 62, 38)] };
    case "cavern":
      return { backgroundColor: "#1d1410", backdrop: { seconds: 40, particles: { kind: "embers", count: 30 } }, blocks: [scene("fire", "Fire", "fire", 74, 26)] };
    case "night":
      return { backgroundColor: "#0d1330", backdrop: { seconds: 40, particles: { kind: "stars", count: 60 } }, blocks: [scene("trees", "Trees", "trees", 48, 52, { color: "#0a0f1c", color2: "#101a2c" })] };
  }
}

const part = (p: CampaignPart, x: number, y: number, w: number, h: number, extra: Partial<Extract<Block, { kind: "campaign" }>> = {}): Block => ({ id: p, name: p[0].toUpperCase() + p.slice(1), kind: "campaign", part: p, box: { x, y, w, h }, ...extra });

/** The map's pictures and moving scenery, to stand behind a stop's parts. */
const mapScenery = (map: Screen): Block[] => (map.blocks ?? []).filter((b) => b.kind === "image" || b.kind === "scenery" || b.kind === "shape").map((b) => ({ ...b, id: `map-${b.id}` }));

/** A complete screen for a kind of stop: the one players see until the creator designs their own. */
export function stopScreen(t: StopType, preset: ScreenPreset = "plain", like?: Screen): Screen {
  const back: Partial<Screen> = like ? { backgroundColor: like.backgroundColor, backgroundAssetId: like.backgroundAssetId, backgroundFit: like.backgroundFit, backdrop: like.backdrop, blocks: mapScenery(like) } : presetBackground(preset);
  const shade: Block = { id: "shade", name: "Shade", kind: "shape", fill: "#0b0f1c", opacity: like ? 0.5 : 0.25, box: { x: 0, y: 0, w: 100, h: 100 } };
  const name = part("name", 10, 5, 80, 12, { size: 6 });
  const parts: Record<StopType, Block[]> = {
    battle: [name, part("rewards", 20, 24, 60, 40), part("continue", 32, 72, 36, 20)],
    conversation: [name, part("conversation", 6, 48, 88, 46)],
    reward: [name, part("rewards", 10, 22, 80, 56), part("continue", 36, 83, 28, 11)],
    shop: [part("name", 4, 4, 56, 10, { size: 6 }), part("money", 62, 4, 34, 10), part("goods", 4, 17, 92, 66), part("continue", 38, 86, 24, 10)],
    choice: [name, part("choices", 18, 24, 64, 66)],
  };
  const out: Screen = { id: "stop", name: stopType(t).label, ...back, blocks: [...(back.blocks ?? []), ...(like || preset !== "plain" ? [shade] : []), ...parts[t]] };
  for (const k of Object.keys(out) as (keyof Screen)[]) if (out[k] === undefined) delete out[k];
  return out;
}

export const newMap = (preset: ScreenPreset = "meadow"): Screen => ({ id: "map", name: "Map", ...presetBackground(preset) });

export function newCampaign(n: number): Campaign {
  const first: Stop = { ...newStop("conversation", "Welcome"), x: 14, y: 60 };
  return { id: newId(), name: `Campaign ${n}`, map: newMap(), stops: [first] };
}

export function newKind(t: StopType): StopKind {
  switch (t) {
    case "battle":
      return { type: t, deck: "" };
    case "conversation":
      return { type: t, lines: [{ text: "Hello, traveler!" }] };
    case "reward":
      return { type: t };
    case "shop":
      return { type: t, shop: "" };
    case "choice":
      return { type: t, options: [{ id: newId(), label: "Left" }, { id: newId(), label: "Right" }] };
  }
}

export const newStop = (t: StopType, name?: string): Stop => ({ id: newId(), name: name ?? stopType(t).label, x: 50, y: 50, size: 10, does: newKind(t) });

/** A free place on the map for a new stop, to the right of `near` when there is room. */
export function placeFor(stops: Stop[], near?: Stop): { x: number; y: number } {
  const free = (x: number, y: number) => x >= 6 && x <= 94 && y >= 8 && y <= 90 && !stops.some((s) => Math.abs(s.x - x) < 9 && Math.abs(s.y - y) < 15);
  const from = near ?? stops[stops.length - 1];
  if (from) {
    for (const [dx, dy] of [[14, 0], [14, -20], [14, 20], [0, -24], [0, 24], [-14, -20], [-14, 20], [-14, 0]]) if (free(from.x + dx, from.y + dy)) return { x: from.x + dx, y: from.y + dy };
  }
  for (let y = 20; y <= 90; y += 18) for (let x = 10; x <= 90; x += 11) if (free(x, y)) return { x, y };
  return { x: 50, y: 50 };
}

/** Connect two stops, or take the connection away. Null: it would only wait for itself. */
export function connect(stops: Stop[], from: string, to: string): Stop[] | null {
  const target = stops.find((s) => s.id === to);
  if (!target || from === to) return null;
  if (target.after?.some((a) => a.stop === from)) return stops.map((s) => (s.id === to ? { ...s, after: s.after!.filter((a) => a.stop !== from) } : s));
  // The way back must not make a circle nobody can enter.
  if (reaches(stops, to, from)) return null;
  return stops.map((s) => (s.id === to ? { ...s, after: [...(s.after ?? []), { stop: from }] } : s));
}

function reaches(stops: Stop[], from: string, to: string): boolean {
  const seen = new Set<string>();
  const go = [from];
  while (go.length) {
    const id = go.pop()!;
    if (id === to) return true;
    if (seen.has(id)) continue;
    seen.add(id);
    for (const s of stops) if (s.after?.some((a) => a.stop === id)) go.push(s.id);
  }
  return false;
}

/** Take a stop off the map; the ones after it then follow what came before. */
export function removeStop(stops: Stop[], id: string): Stop[] {
  const gone = stops.find((s) => s.id === id);
  return stops
    .filter((s) => s.id !== id)
    .map((s) => {
      if (!s.after?.some((a) => a.stop === id)) return s;
      const rest = s.after.filter((a) => a.stop !== id);
      const bridge = (gone?.after ?? []).filter((a) => a.stop !== s.id && !rest.some((r) => sameAfter(r, a)));
      return { ...s, after: [...rest, ...bridge] };
    });
}
/** Paths that waited for an option which is gone wait for the stop itself. */
export function cleanPaths(stops: Stop[]): Stop[] {
  const by = new Map(stops.map((s) => [s.id, s]));
  return stops.map((s) => {
    if (!s.after?.some((a) => a.option)) return s;
    const after = s.after.map((a) => {
      const d = by.get(a.stop)?.does;
      return a.option && !(d?.type === "choice" && d.options.some((o) => o.id === a.option)) ? { stop: a.stop } : a;
    });
    return { ...s, after };
  });
}

const sameAfter = (a: After, b: After) => a.stop === b.stop && a.option === b.option;

/** Keep each reward's own "stays" while the plain list of rewards is edited. */
export function mergeRewards(old: StopReward[], next: Reward[]): StopReward[] {
  return next.map((reward, i) => {
    const was = old.find((o) => o.reward === reward) ?? (next.length === old.length ? old[i] : undefined);
    return was?.stays && reward.type === "card" ? { reward, stays: true } : { reward };
  });
}

/** Players can lack some cards: the game has packs, or cards only campaigns give. */
export const cardsCanBeLocked = (rules: GameRules) => !!rules.packs?.enabled || !!rules.campaigns?.onlyCards?.length;

/** The campaign stops and shops that give a pack, in words. */
export function packPlaces(r: CampaignRules | undefined, packId: string): string[] {
  const gives = (x: Reward) => x.type === "packs" && x.packId === packId;
  return [
    ...(r?.list ?? []).flatMap((c) => (c.stops ?? []).filter((s) => s.rewards?.some((w) => gives(w.reward))).map((s) => `the stop "${s.name}" of ${c.name}`)),
    ...(r?.shops ?? []).filter((s) => s.items?.some((i) => [i.sells, ...(i.with ?? [])].some(gives))).map((s) => `the shop "${s.name}"`),
  ];
}

/** Cards found only in campaigns and runs that the player has not found: lists leave them out. */
export function notFoundYet(rules: GameRules, ownership: { cardId: string; allowed: number | null }[] | null | undefined): Set<string> {
  const only = new Set(ownership ? rules.campaigns?.onlyCards : []);
  for (const o of ownership ?? []) if (o.allowed !== 0) only.delete(o.cardId);
  return only;
}

/** What is not right yet, in words, by stop id ("" for the campaign itself). */
export function problemsOf(c: Campaign, rules: CampaignRules, deckIds: Set<string>): Map<string, string[]> {
  const out = new Map<string, string[]>();
  const say = (id: string, text: string) => out.set(id, [...(out.get(id) ?? []), text]);
  const stops = c.stops ?? [];
  if (!c.name.trim()) say("", "The campaign needs a name.");
  if (!stops.length) say("", "The map has no stops yet.");
  else if (stops.every((s) => s.after?.length)) say("", "No stop is open from the start.");
  const starter = c.ownDeck?.starterDeck;
  if (starter && !deckIds.has(starter)) say("", "The deck players start with is gone.");
  for (const s of stops) {
    const d = s.does;
    if (!s.name.trim()) say(s.id, "It needs a name.");
    if (d.type === "battle" && !d.deck) say(s.id, "Choose the opponent's deck.");
    else if (d.type === "battle" && !deckIds.has(d.deck)) say(s.id, "The opponent's deck is gone.");
    if (d.type === "battle" && d.playerDeck && !deckIds.has(d.playerDeck)) say(s.id, "The player's deck is gone.");
    if (d.type === "conversation" && !d.lines.length) say(s.id, "Nobody says anything.");
    if (d.type === "reward" && !s.rewards?.length) say(s.id, "It gives nothing yet.");
    if (d.type === "shop" && !rules.shops?.some((x) => x.id === d.shop)) say(s.id, "Choose or make its shop.");
    if (d.type === "choice" && !d.options.length) say(s.id, "There is nothing to choose.");
    const screen = d.type === "shop" ? rules.shops?.find((x) => x.id === d.shop)?.screen : s.screen;
    if (lacksPart(screen, d.type)) say(s.id, "Its screen lacks the part that lets the player go on.");
  }
  return out;
}

/** Leave out what is empty or off, so a game without campaigns saves as before. */
export function tidyCampaigns(r: CampaignRules | undefined): CampaignRules | undefined {
  if (!r) return undefined;
  const out: CampaignRules = { ...r };
  const list = (r.list ?? []).map((c) => {
    const x: Campaign = { ...c, name: c.name.trim(), stops: c.stops?.map(tidyStop) };
    if (!x.description?.trim()) delete x.description;
    if (!x.imageAssetId) delete x.imageAssetId;
    if (!x.stops?.length) delete x.stops;
    if (x.paths && x.paths.style === "solid" && !x.paths.color && x.paths.width === undefined) delete x.paths;
    return x;
  });
  const own = new Set(list.filter((c) => c.ownDeck).map((c) => c.id));
  // A card can stay only in a campaign with a deck of its own.
  for (const c of list) if (!own.has(c.id)) c.stops = c.stops?.map((s) => (s.rewards ? { ...s, rewards: s.rewards.map((w) => ({ reward: w.reward })) } : s));
  const shops = (r.shops ?? []).map((s) => {
    const x: Shop = { ...s, name: s.name.trim(), items: s.items?.map((i) => (i.stays && s.campaign && own.has(s.campaign) && i.sells.type === "card" ? i : { ...i, stays: undefined })) };
    if (!x.campaign) delete x.campaign;
    if (!x.items?.length) delete x.items;
    if (!x.columns) delete x.columns;
    if (!x.tabs?.length) delete x.tabs;
    else x.tabs = x.tabs.map((t) => ({ ...t, label: t.label.trim() }));
    const shelves = new Set((x.tabs ?? []).filter((t) => t.shows.type === "items").map((t) => t.id));
    x.items = x.items?.map((i) => {
      const y = { ...i, badge: i.badge?.trim() };
      if (!y.badge) delete y.badge;
      if (!y.tab || !shelves.has(y.tab)) delete y.tab;
      y.name = y.name?.trim();
      for (const k of ["name", "imageAssetId", "dates"] as const) if (!y[k]) delete y[k];
      for (const k of ["with", "decks"] as const) if (!y[k]?.length) delete y[k];
      if (y.limit === undefined || y.limitEvery === "never") delete y.limitEvery;
      return y;
    });
    if (!x.items) delete x.items;
    tidyExtras(x);
    return x;
  });
  out.list = list;
  out.shops = shops;
  if (r.runs) out.runs = r.runs.map(tidyRun);
  for (const k of ["list", "shops", "onlyCards", "battleDecks", "runs"] as const) if (!out[k]?.length) delete out[k];
  return Object.keys(out).length ? out : undefined;
}

/** Banners and deals of what is still sold; campaign shops have none. */
function tidyExtras(s: Shop) {
  const sold = new Set(s.items?.map((i) => i.id));
  const tabs = new Set(s.tabs?.map((t) => t.id));
  s.featured = s.campaign
    ? []
    : s.featured?.map((f) => {
        const x = { ...f, banner: tidyBanner(f.banner) };
        if (!x.dates) delete x.dates;
        if (!x.item || !sold.has(x.item)) delete x.item;
        if (!x.tab || x.item || !tabs.has(x.tab)) delete x.tab;
        return x;
      });
  if (!s.featured?.length) delete s.featured;
  if (!s.daily || s.campaign) delete s.daily;
  else {
    const picks = s.daily.picks?.filter((p) => sold.has(p.item)).map((p) => ({ item: p.item, off: p.off, ...(p.only ? { only: true } : {}) }));
    s.daily = { slots: s.daily.slots, ...(s.daily.title?.trim() ? { title: s.daily.title.trim() } : {}), ...(picks?.length ? { picks } : {}) };
  }
}

function tidyStop(s: Stop): Stop {
  const x: Stop = { ...s, name: s.name.trim() };
  if (!x.after?.length) delete x.after;
  if (!x.needsAll || (x.after?.length ?? 0) < 2) delete x.needsAll;
  if (!x.secret) delete x.secret;
  if (!x.rewards?.length) delete x.rewards;
  if (!x.iconAssetId) delete x.iconAssetId;
  if (!x.color) delete x.color;
  if (x.does.type === "reward" && x.does.pick !== undefined && x.does.pick > (x.rewards?.length ?? 0)) x.does = { type: "reward" };
  return x;
}

/** How far along a campaign is, for its list. */
export function progressText(v: CampaignView): string {
  if (v.finished) return "Finished";
  if (!v.started) return "Not started";
  const done = v.stops.filter((s) => s.state === "done").length;
  return `${done} ${done === 1 ? "stop" : "stops"} done`;
}

/** The journey is shown as a new player would find it. */
export function freshView(c: Campaign): CampaignView {
  return { id: c.id, started: false, finished: false, bought: {}, money: [], stops: (c.stops ?? []).map((s) => ({ id: s.id, state: s.after?.length ? (s.secret ? "hidden" : "locked") : "open" })) };
}
