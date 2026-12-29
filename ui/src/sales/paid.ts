// Prices in real money. Homebrew only shows them: players pay where the
// creator sells the codes. No React here, so it is easy to test.
import type { GameRules } from "../api/types";
import type { Paid, ShopItem } from "../campaigns/types";
import { priceText } from "../progression/goals";

/** The most used ones first; any other can be typed in. */
export const CURRENCIES = ["USD", "EUR", "GBP", "CAD", "AUD", "JPY", "BRL", "PLN", "SEK", "CHF", "MXN", "INR"];
export const MAX_AMOUNT = 100_000_000;

/** Digits after the point: 2 for dollars, none for yen. */
export function digits(currency: string): number {
  try {
    return new Intl.NumberFormat("en-US", { style: "currency", currency }).resolvedOptions().maximumFractionDigits ?? 2;
  } catch {
    return 2;
  }
}

export function paidText(p: Pick<Paid, "amount" | "currency">, locale?: string): string {
  const n = p.amount / 10 ** digits(p.currency);
  try {
    return new Intl.NumberFormat(locale, { style: "currency", currency: p.currency }).format(n);
  } catch {
    return `${n.toFixed(2)} ${p.currency}`;
  }
}

/** What a thing in a shop costs, in words. */
export const itemPrice = (rules: GameRules, i: ShopItem) => (i.paid ? paidText(i.paid) : i.price.amount ? priceText(rules, i.price) : "Free");

/** The game has something that a bought code unlocks. */
export const sellsForMoney = (r: GameRules) => (r.campaigns?.shops ?? []).some((s) => !s.campaign && s.items?.some((i) => i.paid));

/** The host of a web page, which people know a site by. */
export const siteOf = (page: string) => {
  try {
    return new URL(page).host.replace(/^www\./, "");
  } catch {
    return "";
  }
};
