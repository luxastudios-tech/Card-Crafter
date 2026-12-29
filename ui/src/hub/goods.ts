// Everything the game sells, in one list the Shop, the event shops and the
// buying window share. No React here, so it is easy to test.
import type { Dates, PackLook, SetupSnapshot } from "../api/types";
import { paidText } from "../sales/paid";
import type { Paid, Shop, ShopItem } from "../campaigns/types";
import { itemName } from "../live/model";
import type { LiveEvent } from "../live/types";
import { packsToday, shopPacks } from "../packs/pay";
import { currencies, lookKind, priceText, rewardText } from "../progression/goals";
import type { Look, LookKind, Money, Price, Reward } from "../progression/goalTypes";
import { isOn } from "../shop/dates";
import { openShops } from "../shop/model";
import type { HubData } from "./driver";

export type Buy = { type: "pack"; pack: string } | { type: "deck"; deck: string } | { type: "look"; look: string } | { type: "item"; shop: string; item: string; deal: boolean };

/** What a tile shows. */
export type Art =
  | { type: "pack"; pack: { name: string; look: PackLook } }
  | { type: "card"; cardId: string }
  | { type: "deck"; cardIds: string[] }
  | { type: "look"; look: Look }
  | { type: "picture"; assetId: string }
  | { type: "money"; currency: string }
  | { type: "star" };

export type Shelf = "packs" | "decks" | "cards" | "looks" | "more";

export interface Good {
  id: string;
  shelf: Shelf;
  name: string;
  line: string;
  art: Art;
  /** What kind of cosmetic it is, whatever its picture. */
  cosmetic?: LookKind | "title";
  /** The title it gives. */
  title?: string;
  price: Price;
  /** Sold for real money instead. */
  paid?: Paid;
  /** The price before today's deal. */
  was?: number;
  /** `owned`: theirs already; `gone`: sold out for now. */
  state: "sale" | "owned" | "gone";
  buy: Buy;
  /** More than one can be bought at once. */
  many?: boolean;
  badge?: string;
  dates?: Dates;
  /** The event it belongs to. */
  event?: string;
  /** Everything a bundle holds. */
  holds?: string[];
  deal?: boolean;
  /** The Unlock Packs in it, by id. */
  unlocks?: string[];
}

const artOf = (r: Reward, snap: SetupSnapshot): Art => {
  switch (r.type) {
    case "card":
      return { type: "card", cardId: r.cardId };
    case "packs": {
      const pack = snap.rules.packs?.packs?.find((p) => p.id === r.packId);
      return pack ? { type: "pack", pack } : { type: "star" };
    }
    case "look": {
      const look = snap.rules.progression?.looks?.find((l) => l.id === r.lookId);
      return look ? { type: "look", look } : { type: "star" };
    }
    case "currency":
      return { type: "money", currency: r.currency ?? "" };
    case "deck":
      return r.coverCardId ? { type: "deck", cardIds: [r.coverCardId] } : { type: "star" };
    case "unlockPack": {
      const pack = snap.rules.live?.unlockPacks?.find((p) => p.id === r.packId);
      return pack ? { type: "pack", pack } : { type: "star" };
    }
    default:
      return { type: "star" };
  }
};
export const rewardArt = artOf;

const span = { day: " today", week: " this week", never: "" };

/** What the player has of a currency. */
export const purse = (data: Pick<HubData, "progress" | "packs">): Money[] => {
  if (data.progress?.money.length) return data.progress.money;
  const p = data.packs;
  if (!p) return [];
  return [...(p.currency != null ? [{ id: "", name: "", icon: "", amount: p.currency }] : []), ...(p.money ?? [])];
};
export const has = (data: Pick<HubData, "progress" | "packs">, currency: string | undefined) => purse(data).find((m) => m.id === (currency ?? ""))?.amount ?? 0;

/** All that is on sale today, in the game's own order. */
export function goodsOf(snap: SetupSnapshot, data: HubData, cardName: (id: string) => string | undefined): Good[] {
  const { rules } = snap;
  const events = (rules.live?.events ?? []).filter((e) => isOn(e.dates));
  const money = new Set(currencies(rules).map((c) => c.id));
  const eventOf = (kind: "items" | "packs" | "decks", id: string, price: Price) => events.find((e) => e[kind]?.includes(id) || (!!price.currency && e.currencies?.includes(price.currency)))?.id;
  const out: Good[] = [];

  const sells = !!rules.packs?.enabled && !!rules.packs.shop?.enabled;
  if (sells && data.packs)
    for (const p of packsToday(shopPacks(rules.packs), data.packs)) {
      if (p.price == null || !isOn(p.dates) || !money.has(p.priceCurrency ?? "")) continue;
      const price = { currency: p.priceCurrency, amount: p.price };
      out.push({ id: `pack:${p.id}`, shelf: "packs", name: p.name, line: p.description || `${p.cardsPerPack} cards`, art: { type: "pack", pack: p }, price, state: "sale", buy: { type: "pack", pack: p.id }, many: true, dates: p.dates, event: eventOf("packs", p.id, price) });
    }

  for (const d of data.packs?.shopDecks ?? []) {
    if (!isOn(d.dates)) continue;
    const price = { currency: d.currency, amount: d.price };
    const cards = [d.coverCardId, ...d.cardIds].filter((x): x is string => !!x);
    out.push({ id: `deck:${d.deckId}`, shelf: "decks", name: d.name, line: d.description || `${d.cardCount} cards, ready to play`, art: { type: "deck", cardIds: [...new Set(cards)].slice(0, 3) }, price, state: d.bought ? "owned" : "sale", buy: { type: "deck", deck: d.deckId }, dates: d.dates, event: eventOf("decks", d.deckId, price) });
  }

  const looks = new Set(data.progress?.looks ?? []);
  for (const l of rules.progression?.looks ?? []) {
    if (!l.price || !money.has(l.price.currency ?? "")) continue;
    out.push({ id: `look:${l.id}`, shelf: "looks", name: l.name, line: l.description || lookKind(l.kind).one, art: { type: "look", look: l }, cosmetic: l.kind, price: l.price, state: looks.has(l.id) ? "owned" : "sale", buy: { type: "look", look: l.id }, event: eventOf("items", l.id, l.price) });
  }

  for (const s of openShops(rules.campaigns)) out.push(...shopItems(s, snap, data, cardName, looks, eventOf));
  return out;
}

function shopItems(s: Shop, snap: SetupSnapshot, data: HubData, cardName: (id: string) => string | undefined, looks: Set<string>, eventOf: (kind: "items", id: string, price: Price) => string | undefined): Good[] {
  const { rules } = snap;
  const view = data.shops[s.id];
  const deals = new Map((view?.deals ?? []).map((d) => [d.item, d]));
  const dealOnly = new Set((s.daily?.picks ?? []).filter((p) => p.only).map((p) => p.item));
  return (s.items ?? []).flatMap((i): Good[] => {
    if (!isOn(i.dates)) return [];
    const deal = i.paid ? undefined : deals.get(i.id);
    if (dealOnly.has(i.id) && !deal) return [];
    const bundle = !!i.with?.length || !!i.decks?.length;
    const all = [i.sells, ...(i.with ?? [])].map((r) => rewardText(rules, r, cardName));
    const holds = bundle ? [...all, ...(i.decks ?? []).map((d) => `The deck ${view?.decks?.[d] ?? ""}`.trim())] : undefined;
    const unlocks = [i.sells, ...(i.with ?? [])].flatMap((r) => (r.type === "unlockPack" ? [r.packId] : []));
    const ownDeck = i.sells.type === "deck" && data.decks.some((d) => i.sells.type === "deck" && d.id === i.sells.deckId);
    const sold = i.sells.type === "look" && !bundle ? i.sells.lookId : null;
    const look = rules.progression?.looks?.find((l) => l.id === sold);
    // A look with the same price of its own is on the shelf already.
    const twice = !i.paid && !!look?.price && look.price.amount === i.price.amount && (look.price.currency ?? "") === (i.price.currency ?? "");
    const left = i.limit === undefined || i.paid ? null : Math.max(0, i.limit - (view?.bought[`${s.id}/${i.id}`] ?? 0));
    const base: Good = {
      id: `item:${s.id}/${i.id}`,
      shelf: shelfOf(i, bundle),
      name: i.name?.trim() || look?.name || (!bundle && i.sells.type === "deck" && i.sells.name) || itemName(rules, i, cardName),
      line: lineOf(i, bundle, left, snap),
      art: i.imageAssetId ? { type: "picture", assetId: i.imageAssetId } : artOf(i.sells, snap),
      price: i.price,
      state: (sold && looks.has(sold)) || (!bundle && ownDeck) ? "owned" : left === 0 ? "gone" : "sale",
      buy: { type: "item", shop: s.id, item: i.id, deal: false },
      event: eventOf("items", `${s.id}/${i.id}`, i.price),
      ...(i.paid ? { paid: i.paid } : {}),
      ...(look ? { cosmetic: look.kind } : {}),
      ...(!bundle && i.sells.type === "title" ? { cosmetic: "title" as const, title: i.sells.title } : {}),
      ...(i.badge ? { badge: i.badge } : {}),
      ...(i.dates ? { dates: i.dates } : {}),
      ...(holds ? { holds } : {}),
      ...(unlocks.length ? { unlocks } : {}),
    };
    const today: Good | null = deal
      ? { ...base, id: `deal:${s.id}/${i.id}`, deal: true, badge: `${deal.off}% off`, was: i.price.amount, price: { ...i.price, amount: deal.price }, state: deal.taken ? "gone" : base.state, line: s.daily?.title || "Only today", buy: { type: "item", shop: s.id, item: i.id, deal: true } }
      : null;
    return [...(today ? [today] : []), ...(dealOnly.has(i.id) || twice ? [] : [base])];
  });
}

const shelfOf = (i: ShopItem, bundle: boolean): Shelf => (bundle ? "more" : i.sells.type === "card" ? "cards" : i.sells.type === "look" || i.sells.type === "title" ? "looks" : i.sells.type === "deck" ? "decks" : i.sells.type === "unlockPack" ? "packs" : "more");

function lineOf(i: ShopItem, bundle: boolean, left: number | null, snap: SetupSnapshot): string {
  const what = bundle ? "Bundle" : i.sells.type === "look" ? lookKind(snap.rules.progression?.looks?.find((l) => i.sells.type === "look" && l.id === i.sells.lookId)?.kind ?? "sleeve").one : { currency: "Money", points: "To open packs", packs: "Card packs", card: "For your collection", title: "A title for your profile", deck: "A deck, ready to play", unlockPack: "Unlock Pack" }[i.sells.type];
  return left === null ? what : `${what}, ${left} left${span[i.limitEvery ?? "never"]}`;
}

/** The front page of the shop: one big thing, then what is worth a look. */
export function featured(goods: Good[], events: LiveEvent[]): { hero: Good | null; rest: Good[] } {
  const own = goods.filter((g) => !g.event || g.shelf === "packs");
  const open = own.filter((g) => g.state === "sale");
  const first = (list: Good[], ...tests: ((g: Good) => boolean)[]) => tests.map((t) => list.find(t)).find(Boolean) ?? null;
  const hero = first(
    open,
    (g) => g.shelf === "more" && !!g.holds && g.art.type !== "money",
    (g) => g.shelf === "packs" && events.some((e) => e.id === g.event),
    (g) => g.shelf === "packs",
    (g) => g.shelf === "decks",
    () => true,
  );
  const rest: Good[] = [];
  const add = (g: Good | null | undefined) => g && g !== hero && !rest.includes(g) && rest.push(g);
  own.filter((g) => g.deal).forEach(add);
  own.filter((g) => g.badge).forEach(add);
  own.filter((g) => g.shelf === "more").forEach(add);
  // At least four things, one of each kind before a second of any.
  const kinds: Shelf[] = ["packs", "decks", "looks", "cards"];
  for (let round = 0; rest.length < 4 && round < 4; round++) for (const k of kinds) if (rest.length < 4) add(open.filter((g) => g.shelf === k && g !== hero && !rest.includes(g))[0]);
  return { hero, rest };
}

/** The price of `n`, in words. */
export const costText = (snap: SetupSnapshot, g: Good, n = 1) => (g.paid ? paidText(g.paid) : g.price.amount ? priceText(snap.rules, { ...g.price, amount: g.price.amount * n }) : "Free");
