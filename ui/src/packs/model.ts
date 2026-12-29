// Card packs: helpers shared by the studio's Card packs screen and the Player.
import { versionsOf } from "../render/versions";
import { fitsFilter } from "./filter";
import type { Card, CardPack, CardVersion, FoilKind, PackRules, SetupSnapshot } from "../api/types";
import { keptOut } from "../cards/keptOut";

/** Weight of a rarity that has none set (same as the engine). */
export const DEFAULT_RARITY_WEIGHT = 10;

export const EMPTY_PACK_RULES: PackRules = { enabled: false };

export function packRules(snap: SetupSnapshot): PackRules {
  return snap.rules.packs ?? EMPTY_PACK_RULES;
}

function uuid(): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) return crypto.randomUUID();
  return "xxxxxxxx-xxxx-4xxx-8xxx-xxxxxxxxxxxx".replace(/x/g, () => Math.floor(Math.random() * 16).toString(16));
}

export const DEFAULT_PACK_LOOK: CardPack["look"] = { color: "#3b5bdb", color2: "#7048e8", textColor: "#ffffff", imageAssetId: null, imageFit: "window", tagline: "", foil: true, effects: true };

export function newPack(name = "New pack"): CardPack {
  return {
    id: uuid(),
    name,
    cardsPerPack: 5,
    cards: [],
    look: { ...DEFAULT_PACK_LOOK },
  };
}

/** The card's rarity id (from its card type's rarity field), if it has one. */
export function cardRarity(card: Card, snap: SetupSnapshot): string | undefined {
  const ty = snap.cardTypes.find((t) => t.id === card.cardTypeId)?.data;
  const f = ty?.fields.find((x) => x.kind === "rarity");
  const v = f ? card.values[f.id] : undefined;
  if (typeof v === "string") return v;
  if (Array.isArray(v) && typeof v[0] === "string") return v[0];
  return undefined;
}

/** The card's set id (from its card type's first set field), if it has one. */
export function cardSetId(card: Card, snap: SetupSnapshot): string | undefined {
  const ty = snap.cardTypes.find((t) => t.id === card.cardTypeId)?.data;
  const f = ty?.fields.find((x) => x.kind === "cardSet");
  const v = f ? card.values[f.id] : undefined;
  if (typeof v === "string") return v;
  if (Array.isArray(v) && typeof v[0] === "string") return v[0];
  return undefined;
}

/** Card ids a pack can hold: every card that fits its filter or is in its set, or its own list (same as the engine). */
export function packCardIds(pack: CardPack, cards: Card[], snap: SetupSnapshot): string[] {
  if (pack.filter) return cards.filter((c) => !keptOut(c, snap) && fitsFilter(c, snap, pack.filter!)).map((c) => c.id);
  if (pack.setId) return cards.filter((c) => !keptOut(c, snap) && cardSetId(c, snap) === pack.setId).map((c) => c.id);
  return pack.cards;
}

export interface PackOdds {
  cardId: string;
  weight: number;
  /** Chance that one pulled card is this card, 0 to 1. */
  chance: number;
}

/** How likely each card of the pack is (cards gone from the project are left out). */
export function packOdds(pack: CardPack, cards: Card[], snap: SetupSnapshot): PackOdds[] {
  const byId = new Map(cards.map((c) => [c.id, c]));
  const seen = new Set<string>();
  const rows = packCardIds(pack, cards, snap)
    .filter((id) => !seen.has(id) && seen.add(id) && byId.has(id) && !keptOut(byId.get(id)!, snap))
    .map((id) => {
      const r = cardRarity(byId.get(id)!, snap);
      const w = r !== undefined ? (pack.rarityWeights?.[r] ?? DEFAULT_RARITY_WEIGHT) : DEFAULT_RARITY_WEIGHT;
      return { cardId: id, weight: w, chance: 0 };
    });
  const total = rows.reduce((n, r) => n + r.weight, 0);
  return rows.map((r) => ({ ...r, chance: total > 0 ? r.weight / total : 0 }));
}

/** A pretend opening for the studio's preview (the Player opens packs in the engine). `since` counts packs toward the guarantees. */
export function simulateOpen(pack: CardPack, cards: Card[], snap: SetupSnapshot, since: Record<string, number> = {}): string[] {
  const odds = packOdds(pack, cards, snap);
  const out = simulatePlain(pack, odds);
  const byId = new Map(cards.map((c) => [c.id, c]));
  const promised = (id: string, rarityIds: string[]) => rarityIds.includes(cardRarity(byId.get(id)!, snap) ?? "");
  /** Places in the pack an earlier promise already counts on. */
  const kept = new Set<number>();
  for (const g of pack.guarantees ?? []) {
    const n = (since[g.id] ?? 0) + 1;
    const fits = out.map((_, i) => i).filter((i) => promised(out[i], g.rarityIds));
    for (const i of fits.slice(0, g.count)) kept.add(i);
    const lucky = fits.length >= g.count;
    if (!lucky && n < g.every) {
      since[g.id] = n;
      continue;
    }
    for (let need = g.count - fits.length; need > 0; need--) {
      const pool = odds.filter((o) => promised(o.cardId, g.rarityIds) && !(pack.noDuplicates && out.includes(o.cardId)));
      if (!pool.length) break;
      // A rarity weighing 0 comes only through its guarantee.
      const pick = weighted(pool.some((o) => o.weight > 0) ? pool.filter((o) => o.weight > 0) : pool.map((o) => ({ ...o, weight: 1 })));
      let at = out.length;
      if (out.length >= pack.cardsPerPack) {
        const free = out.map((_, i) => i).filter((i) => !kept.has(i));
        if (!free.length) break;
        at = free[free.length - 1];
      }
      out[at] = pick.cardId;
      kept.add(at);
    }
    since[g.id] = 0;
  }
  return out;
}

function weighted(pool: PackOdds[]): PackOdds {
  let pick = Math.random() * pool.reduce((n, o) => n + o.weight, 0);
  let j = 0;
  while (j < pool.length - 1 && pick >= pool[j].weight) {
    pick -= pool[j].weight;
    j++;
  }
  return pool[j];
}

function simulatePlain(pack: CardPack, odds: PackOdds[]): string[] {
  let pool = odds.filter((o) => o.weight > 0);
  const out: string[] = [];
  for (let i = 0; i < pack.cardsPerPack && pool.length > 0; i++) {
    const o = weighted(pool);
    out.push(o.cardId);
    if (pack.noDuplicates) pool = pool.filter((x) => x !== o);
  }
  return out;
}

/** Foils for a pretend opening, the way the core rolls them (chance per card, then a kind by weight). */
export function simulateFoils(pack: CardPack, foils: FoilKind[], count: number): (FoilKind | null)[] {
  const kinds = foils.filter((f) => f.weight > 0 && (!pack.foilKinds?.length || pack.foilKinds.includes(f.id)));
  const chance = pack.foilChance ?? 0;
  const total = kinds.reduce((n, f) => n + f.weight, 0);
  return Array.from({ length: count }, () => {
    if (!kinds.length || Math.random() * 100 >= chance) return null;
    let pick = Math.random() * total;
    for (const k of kinds) {
      if (pick < k.weight) return k;
      pick -= k.weight;
    }
    return kinds[kinds.length - 1];
  });
}

/** Versions for a pretend opening: each by its share of the card's pulled copies. */
export function simulateVersions(ids: string[], cards: Map<string, Card>): (CardVersion | null)[] {
  return ids.map((id) => {
    let roll = Math.random() * 100;
    for (const v of versionsOf(cards.get(id)?.values)) {
      if (roll < (v.packChance ?? 0)) return v;
      roll -= v.packChance ?? 0;
    }
    return null;
  });
}

export function percent(x: number): string {
  if (x <= 0) return "0%";
  if (x < 0.001) return "<0.1%";
  return `${(x * 100).toFixed(x < 0.1 ? 1 : 0)}%`;
}

/** Most packs a game can have. */
export const MAX_PACKS = 50;

/** Most packs a player can open in one go (same as the Player's core). */
export const MAX_OPEN_AT_ONCE = 5;

export interface RarityLook {
  name: string;
  color: string;
  /** Listed as a special rarity of the pack: a big reveal. */
  special: boolean;
}

/** How a card's reveal looks: its rarity's color, and whether it is special for this pack. */
export function rarityLook(pack: CardPack, card: Card | undefined, snap: SetupSnapshot): RarityLook | null {
  if (!card) return null;
  const r = cardRarity(card, snap);
  const item = snap.rarities.find((x) => x.id === r);
  if (!item) return null;
  return { name: item.name, color: item.data.color || "#ffffff", special: !!pack.look.specialRarities?.includes(item.id) };
}
