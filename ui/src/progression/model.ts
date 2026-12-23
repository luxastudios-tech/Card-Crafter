// Pure helpers for crafting, guaranteed pulls and the player's record.
import type { CardPack, RarityData, SetupItem } from "../api/types";
import type { CraftRules, CraftStatus, CraftValue, GuaranteeStatus, PullGuarantee, Tally } from "./types";

export const MAX_GUARANTEES = 10;
export const MAX_GUARANTEE_PACKS = 1000;

export const DEFAULT_CRAFTING: CraftRules = { enabled: false, name: "Dust", foilPercent: 400, other: { gives: 5, costs: 40 } };

/** Drop settings left at their defaults, so untouched rules save as before. */
export function tidyCrafting(c: CraftRules | undefined): CraftRules | undefined {
  if (!c) return undefined;
  const out: CraftRules = { ...c };
  if (!out.icon?.trim()) delete out.icon;
  if (!out.anyCopy) delete out.anyCopy;
  if (!out.rarities || !Object.keys(out.rarities).length) delete out.rarities;
  const same = !out.enabled && !out.icon && !out.anyCopy && !out.rarities && out.name === DEFAULT_CRAFTING.name && out.foilPercent === DEFAULT_CRAFTING.foilPercent && out.other.gives === DEFAULT_CRAFTING.other.gives && out.other.costs === DEFAULT_CRAFTING.other.costs;
  return same ? undefined : out;
}

/** Suggested amounts when crafting is first turned on: each rarity is worth more than the one listed before it. */
export function suggestedValues(rarities: { id: string }[]): Record<string, CraftValue> {
  const gives = [5, 20, 100, 400];
  const costs = [40, 100, 400, 1600];
  return Object.fromEntries(rarities.map((r, i) => [r.id, { gives: gives[Math.min(i, 3)] * (i > 3 ? 2 ** (i - 3) : 1), costs: costs[Math.min(i, 3)] * (i > 3 ? 2 ** (i - 3) : 1) }]));
}

/** "A or B" for the rarities a guarantee names. */
export function guaranteeRarities(g: PullGuarantee, rarities: SetupItem<RarityData>[]): string {
  const names = g.rarityIds.map((id) => rarities.find((r) => r.id === id)?.name).filter((n): n is string => !!n);
  if (names.length < 2) return names[0] ?? "a missing rarity";
  return `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}`;
}

/** What a pack promises, as players read it. */
export function guaranteeText(g: PullGuarantee, rarities: SetupItem<RarityData>[], st?: GuaranteeStatus): string {
  const what = guaranteeRarities(g, rarities);
  const cards = `At least ${g.count} ${what} card${g.count === 1 ? "" : "s"}`;
  if (g.every <= 1) return `${cards} in every pack`;
  if (!st) return `${cards} in one of every ${g.every} packs`;
  return st.within <= 1 ? `${cards} in the next pack` : `${cards} within the next ${st.within} packs`;
}

/** A new promise for a pack, starting from the last (usually rarest) rarity. */
export function newGuarantee(pack: CardPack, rarities: { id: string }[]): PullGuarantee {
  const taken = new Set((pack.guarantees ?? []).map((g) => g.id));
  let n = 1;
  while (taken.has(`g${n}`)) n++;
  return { id: `g${n}`, rarityIds: rarities.length ? [rarities[rarities.length - 1].id] : [], count: 1, every: 1 };
}

/** What breaking down every spare normal copy would give. */
export function sparesWorth(c: CraftStatus, anyCopy: boolean): { copies: number; gives: number } | null {
  // With "any copy" the list also holds copies the player needs, so the total is not known here.
  if (anyCopy) return null;
  let copies = 0;
  let gives = 0;
  for (const o of c.cards) {
    if (!o.gives) continue;
    copies += o.spare;
    gives += o.spare * o.gives;
  }
  return { copies, gives };
}

export const played = (t: Tally) => t.won + t.lost + t.drawn;

/** Wins out of matches played, "60%", or a dash before the first match. */
export function winRate(t: Tally): string {
  const n = played(t);
  return n ? `${Math.round((t.won / n) * 100)}%` : "–";
}
