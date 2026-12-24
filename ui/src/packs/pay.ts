// What packs and decks cost a player, and how many they can pay for now.
// The Packs screen and the shops say the same things with it.
import type { CardPack, PackRules, PackStatus } from "../api/types";
import { isOn } from "../shop/dates";
import { MAX_OPEN_AT_ONCE } from "./model";
import { amount, pointsName } from "./ShopSettings";

export function payments(rules: PackRules, status: PackStatus) {
  const packs = rules.packs ?? [];
  /** Pack points the player has; null when packs are opened freely. */
  const left = status.packsToOpen ?? null;
  const earn = status.earning;
  const pts = pointsName(earn);
  // Older games call the points packs: 1 point a pack, no name of their own.
  const plainPacks = left !== null && !earn?.name?.trim() && packs.every((p) => p.pointCost === undefined || p.pointCost === 1);
  const pointText = (n: number) => (plainPacks ? `${n} pack${n === 1 ? "" : "s"}` : amount(n, pts, earn?.icon));
  const shop = rules.shop?.enabled && status.currency != null ? rules.shop : null;
  /** What the player has of a currency: the shop's, or one of the game's others. */
  const purse = (currency?: string) => (currency ? status.money?.find((m) => m.id === currency) : { ...shop?.currency, amount: status.currency ?? 0 });
  const money = (currency?: string) => purse(currency)?.amount ?? 0;
  const moneyText = (n: number, currency?: string) => {
    const m = purse(currency);
    return m?.name ? amount(n, m.name, m.icon) : String(n);
  };
  const granted = (p: CardPack) => Math.min(MAX_OPEN_AT_ONCE, status.granted?.[p.id] ?? 0);
  /** Pack points one pack costs; null: not for points. */
  const pointCost = (p: CardPack) => (p.pointCost === undefined ? 1 : p.pointCost);
  /** Opened at no cost: no pack points in this game, and not a pack that is only sold. */
  const free = (p: CardPack) => isOn(p.dates) && left === null && !(p.pointCost === null && p.price != null && shop);
  /** Most of this pack the player can open at once with points (or freely). */
  const mostWithPoints = (p: CardPack) => {
    if (!isOn(p.dates)) return 0;
    if (left === null) return free(p) ? MAX_OPEN_AT_ONCE : 0;
    const c = pointCost(p);
    return c === null ? 0 : Math.min(MAX_OPEN_AT_ONCE, Math.floor(left / c));
  };
  const mostWithMoney = (p: CardPack) => (shop && p.price != null && isOn(p.dates) ? (p.price === 0 ? MAX_OPEN_AT_ONCE : Math.min(MAX_OPEN_AT_ONCE, Math.floor(money(p.priceCurrency) / p.price))) : 0);
  const most = (p: CardPack) => Math.max(mostWithPoints(p), mostWithMoney(p), granted(p));
  return { left, earn, pts, plainPacks, pointText, shop, money, moneyText, free, granted, pointCost, mostWithPoints, mostWithMoney, most };
}

/** The packs of the shop: campaign packs are not there, and a list picks some. */
export function shopPacks(rules: PackRules | undefined, only?: string[]): CardPack[] {
  const open = (rules?.packs ?? []).filter((p) => !p.campaignOnly);
  return only?.length ? only.flatMap((id) => open.filter((p) => p.id === id)) : open;
}

/** The ones a player finds today: on sale, or theirs to open already. */
export const packsToday = (packs: CardPack[], status: PackStatus) => packs.filter((p) => isOn(p.dates) || (status.granted?.[p.id] ?? 0) > 0);
