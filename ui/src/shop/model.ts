// Shops with tabs: what each tab holds, ready-made shops, and a pretend
// player for the studio's preview. No React here, so it is easy to test.
import type { Card, Deck, GameRules, PackStatus, SetupSnapshot } from "../api/types";
import type { CampaignRules, Shop, ShopItem, ShopTab, TabKind } from "../campaigns/types";
import { DEFAULT_CURRENCY, NO_SHOP } from "../packs/ShopSettings";
import { shopPacks } from "../packs/pay";
import { newId } from "../progression/goals";

/** Same as the core. */
export const MAX_ITEMS = 300;
export const MAX_TABS = 12;
export const MAX_BADGE = 20;

export const TAB_KINDS: { kind: TabKind; label: string; about: string }[] = [
  { kind: "packs", label: "Card packs", about: "The game's packs, to buy and open." },
  { kind: "items", label: "Cards", about: "Single cards, looks, titles and anything else you put on the shelf." },
  { kind: "decks", label: "Decks", about: "Premade decks, sold with all their cards." },
  { kind: "collection", label: "My cards", about: "What the player owns already." },
];
export const tabKind = (k: TabKind) => TAB_KINDS.find((t) => t.kind === k)!;

/** Every item stands in one tab: its own, or the first that holds items. */
export function itemsOf(shop: Shop, tab: ShopTab | undefined): ShopItem[] {
  const items = shop.items ?? [];
  if (!tab) return shop.tabs?.length ? [] : items;
  if (tab.shows.type !== "items") return [];
  const shelves = (shop.tabs ?? []).filter((t) => t.shows.type === "items");
  return items.filter((i) => (shelves.find((t) => t.id === i.tab) ?? shelves[0])?.id === tab.id);
}

export const newTab = (kind: TabKind, label = tabKind(kind).label): ShopTab => ({ id: newId(), label, shows: { type: kind } as ShopTab["shows"] });

/** The shop most games want: packs, single cards and decks, each on a tab. */
export function readyShop(name = "Shop"): Shop {
  return { id: newId(), name, columns: 4, tabs: [newTab("packs"), newTab("items"), newTab("decks")], items: [] };
}

/** Take a tab away; what stood in it goes to the first items tab that is left. */
export function withoutTab(shop: Shop, id: string): Shop {
  const tabs = (shop.tabs ?? []).filter((t) => t.id !== id);
  const out: Shop = { ...shop, tabs, items: shop.items?.map((i) => (i.tab === id ? { ...i, tab: undefined } : i)) };
  if (!tabs.length) delete out.tabs;
  return out;
}

/** Where a new shop belongs: a campaign's own shop holds single things only. */
export function forCampaign(shop: Shop, campaign: string | undefined): Shop {
  if (!campaign) return { ...shop, campaign: undefined };
  const tabs = shop.tabs?.filter((t) => t.shows.type === "items");
  return { ...shop, campaign, tabs: tabs?.length ? tabs : undefined };
}

/** Packs and the shop's currency are on, so packs and decks can be sold. */
export const canSell = (rules: GameRules) => !!rules.packs?.enabled && !!rules.packs.shop?.enabled;
export function turnSellingOn(rules: GameRules): GameRules["packs"] {
  const p = rules.packs ?? { enabled: false };
  return { ...p, enabled: true, shop: { ...(p.shop ?? { ...NO_SHOP, currency: DEFAULT_CURRENCY }), enabled: true } };
}

/** A tab a player would find empty, in words. */
export function tabProblem(shop: Shop, tab: ShopTab, rules: GameRules): string | null {
  const s = tab.shows;
  if (s.type === "items") return itemsOf(shop, tab).length ? null : "Nothing is on this shelf yet.";
  if (s.type === "collection") return null;
  if (!rules.packs?.enabled) return "Card packs are off in this game.";
  if (s.type === "packs") {
    const packs = shopPacks(rules.packs, s.packs);
    if (!packs.length) return "The game has no packs players can buy yet.";
    return null;
  }
  if (!rules.packs.shop?.enabled) return "The shop's currency is off, so decks cannot be sold.";
  return (rules.packs.shop.decks ?? []).some((d) => !s.decks?.length || s.decks.includes(d.deckId)) ? null : "No deck is for sale yet.";
}

/** Shops players can walk into by themselves. */
export const openShops = (r: CampaignRules | undefined) => (r?.shops ?? []).filter((s) => !s.campaign);

/** A player with plenty of everything, for the preview. */
export function sampleStatus(snap: SetupSnapshot, decks: Deck[]): PackStatus {
  const p = snap.rules.packs;
  const names = new Map(decks.map((d) => [d.id, d]));
  return {
    enabled: !!p?.enabled,
    packsOpened: 0,
    cards: [],
    packsToOpen: p?.earning?.enabled ? 99 : null,
    earning: p?.earning,
    currency: p?.shop?.enabled ? 9999999 : null,
    money: (snap.rules.progression?.currencies ?? []).map((c) => ({ id: c.id, name: c.currency.name, icon: c.currency.icon ?? "", amount: 9999999 })),
    shopDecks: (p?.shop?.enabled ? (p.shop.decks ?? []) : []).flatMap((d) => {
      const deck = names.get(d.deckId);
      if (!deck) return [];
      const count = deck.cards.reduce((n, c) => n + c.count, 0);
      return [{ deckId: d.deckId, name: deck.name, description: "", price: d.price, ...(d.currency ? { currency: d.currency } : {}), cardCount: count, coverCardId: coverOf(deck), cardIds: deck.cards.map((c) => c.cardId), bought: false, ...(d.dates ? { dates: d.dates } : {}) }];
    }),
  };
}
const coverOf = (d: Deck) => d.leaderId ?? d.cards[0]?.cardId ?? null;

/** Cards a search finds, by name. */
export const findCards = (cards: Card[], q: string) => cards.filter((c) => !q.trim() || c.name.toLowerCase().includes(q.trim().toLowerCase()));
