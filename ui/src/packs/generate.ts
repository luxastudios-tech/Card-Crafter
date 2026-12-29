// The pack generator: turns a few choices into finished card packs to pick
// from. Pure (the caller brings the random numbers), no React. What it makes
// are ordinary packs: nothing in them remembers where they came from.
import type { Card, CardPack, PackFilter, SetupSnapshot } from "../api/types";
import { idsOf, keywordsOf } from "../decks/filters";
import { newGuarantee } from "../progression/model";
import { plainColor } from "../render/gameStyle";
import { cardTags, tagInfo } from "../setup/tags";
import { filterText, fitsFilter, tidyFilter } from "./filter";
import { cardRarity, newPack } from "./model";
import { keptOut } from "../cards/keptOut";

/** What a pack can be built around. */
export type ThemeKind = "element" | "tag" | "cardType" | "keyword" | "set";
export const THEME_KINDS: ThemeKind[] = ["element", "tag", "cardType", "keyword", "set"];
/** The filter list each kind of theme fills. */
const LIST = { element: "elementIds", tag: "tags", cardType: "cardTypeIds", keyword: "keywordIds", set: "setIds" } as const;

export type RarityOdds = "steep" | "gentle" | "even";

export interface PackRecipe {
  /** Packs to make, 1 to MAX_IDEAS. */
  count: number;
  /** Themes to build around; empty: the cards allowed by `only`, as they are. */
  around: ThemeKind[];
  /** Also combine two themes, such as Fire with Dragon, or Fire with Water. */
  mix: boolean;
  /** Only these cards may be in any of the packs. */
  only: PackFilter;
  cardsPerPack: number;
  /** Fewest different cards a pack may choose from. */
  minCards: number;
  odds: RarityOdds;
  /** One card above the lowest rarity in every pack. */
  promise: boolean;
  noDuplicates: boolean;
  /** Fill the packs by filter, so matching cards made later join them. */
  growing: boolean;
  /** Put a card's picture on the front. */
  pictures: boolean;
  /** Price in the shop; null: not sold there. */
  price: number | null;
}

export const MAX_IDEAS = 12;

export const defaultRecipe = (snap: SetupSnapshot): PackRecipe => ({
  count: 3,
  around: ["element", "tag"],
  mix: true,
  only: {},
  cardsPerPack: 5,
  minCards: 8,
  odds: "steep",
  promise: snap.rarities.length > 1,
  noDuplicates: true,
  growing: true,
  pictures: true,
  price: null,
});

interface Theme {
  kind: ThemeKind;
  /** An id, or a tag's name in lower case. */
  value: string;
  name: string;
  color?: string;
}

export interface PackIdea {
  pack: CardPack;
  /** What it is built around, in words ("Fire + Dragon"). */
  theme: string;
  /** The cards it can hold now. */
  cardIds: string[];
}

export interface Ideas {
  ideas: PackIdea[];
  /** Fewer packs than asked for: nothing else fits the choices. */
  short: boolean;
}

const lower = (s: string) => s.trim().toLowerCase();
const clamp = (n: number, min: number, max: number) => Math.max(min, Math.min(max, Math.round(n)));

/** What names a pack: words that suit any theme. */
const ENDINGS = ["Booster", "Surge", "Hoard", "Vault", "Legends", "Rising", "Awakening", "Trove", "Chronicles", "Arsenal", "Origins", "Horizons"];
/** Colors for themes that have none, as [front, fades to]. */
const PALETTE: [string, string][] = [
  ["#3b5bdb", "#7048e8"],
  ["#0b7285", "#2b8a3e"],
  ["#c2255c", "#862e9c"],
  ["#d9480f", "#c92a2a"],
  ["#5f3dc4", "#1864ab"],
  ["#495057", "#1c7ed6"],
];

const HEX = /^#[0-9a-f]{6}$/i;
const rgb = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const hex = (v: number[]) => `#${v.map((n) => clamp(n, 0, 255).toString(16).padStart(2, "0")).join("")}`;
/** A darker shade, for the color a pack fades to. */
const darker = (c: string) => hex(rgb(c).map((n) => n * 0.45));
/** How bright a color looks, 0 to 1. */
const brightness = (c: string) => {
  const [r, g, b] = rgb(c).map((n) => (n / 255) ** 2.2);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
/** White text (packs draw a dark shadow behind it), or dark on colors that are nearly white. */
const textOn = (colors: string[]) => (Math.min(...colors.map(brightness)) > 0.7 ? "#1b1b1b" : "#ffffff");

/** Rarity weights by the order of the game's rarities, the most common first. */
export function rarityWeights(odds: RarityOdds, snap: SetupSnapshot): Record<string, number> | undefined {
  if (odds === "even" || snap.rarities.length < 2) return undefined;
  const step = odds === "steep" ? 0.35 : 0.6;
  return Object.fromEntries(snap.rarities.map((r, i) => [r.id, Math.max(1, Math.round(100 * step ** i))]));
}

/** Each theme of the ticked kinds with the cards that have it. */
function themesOf(recipe: PackRecipe, cards: Card[], snap: SetupSnapshot): { theme: Theme; cards: Set<string> }[] {
  const out = new Map<string, { theme: Theme; cards: Set<string> }>();
  const style = snap.rules.style;
  const colorOf = (kind: ThemeKind, value: string, name: string) => {
    const raw =
      kind === "element"
        ? snap.elements.find((x) => x.id === value)?.data.color
        : kind === "cardType"
          ? snap.cardTypes.find((x) => x.id === value)?.data.color
          : kind === "set"
            ? snap.cardSets?.find((x) => x.id === value)?.data.color
            : kind === "tag"
              ? tagInfo(snap.rules, name)?.color
              : undefined;
    const plain = raw ? plainColor(raw, style) : "";
    return HEX.test(plain) ? plain : undefined;
  };
  const items = { element: snap.elements, cardType: snap.cardTypes, keyword: snap.keywords, set: snap.cardSets ?? [] };
  for (const card of cards) {
    const type = snap.cardTypes.find((t) => t.id === card.cardTypeId);
    for (const kind of recipe.around) {
      const have =
        kind === "tag"
          ? cardTags(card, snap)
          : kind === "cardType"
            ? [card.cardTypeId]
            : kind === "keyword"
              ? keywordsOf(card, type, snap)
              : idsOf(card, type, kind === "set" ? "cardSet" : "element");
      const wanted = recipe.only[LIST[kind]];
      for (const v of have) {
        const value = kind === "tag" ? lower(v) : v;
        const name = kind === "tag" ? v : items[kind].find((x) => x.id === v)?.name;
        // Filtered down to some elements, a pack is not built around another.
        if (!name || (wanted?.length && !wanted.some((w) => (kind === "tag" ? lower(w) : w) === value))) continue;
        const k = `${kind}:${value}`;
        const entry = out.get(k) ?? { theme: { kind, value, name, color: colorOf(kind, value, name) }, cards: new Set<string>() };
        entry.cards.add(card.id);
        out.set(k, entry);
      }
    }
  }
  return [...out.values()];
}

interface Candidate {
  themes: Theme[];
  /** Balances the kinds of pack: "element", "element+tag", "element+element"... */
  shape: string;
}

function candidates(recipe: PackRecipe, cards: Card[], snap: SetupSnapshot, need: number): Candidate[] {
  if (!recipe.around.length) return [{ themes: [], shape: "all" }];
  // In naming order: "Fire Dragon", not "Dragon Fire".
  const all = themesOf(recipe, cards, snap).sort((a, b) => THEME_KINDS.indexOf(a.theme.kind) - THEME_KINDS.indexOf(b.theme.kind));
  const out: Candidate[] = all.filter((t) => t.cards.size >= need).map((t) => ({ themes: [t.theme], shape: t.theme.kind }));
  if (!recipe.mix) return out;
  all.forEach((a, i) =>
    all.slice(i + 1).forEach((b) => {
      const shape = `${a.theme.kind}+${b.theme.kind}`;
      if (a.theme.kind === b.theme.kind) {
        // Two elements share a pack; two tags or types would read as a mix-up.
        if (a.theme.kind === "element" && new Set([...a.cards, ...b.cards]).size >= need) out.push({ themes: [a.theme, b.theme], shape });
        return;
      }
      let shared = 0;
      for (const id of a.cards) if (b.cards.has(id)) shared++;
      // Every card of one theme already has the other: nothing new.
      if (shared >= need && shared < a.cards.size && shared < b.cards.size) out.push({ themes: [a.theme, b.theme], shape });
    }),
  );
  return out;
}

const fingerprint = (ids: string[]) => [...ids].sort().join(" ");

function filterOf(c: Candidate, only: PackFilter): PackFilter {
  const f: PackFilter = { ...only };
  for (const kind of new Set(c.themes.map((t) => t.kind))) f[LIST[kind]] = c.themes.filter((t) => t.kind === kind).map((t) => (kind === "tag" ? t.name : t.value));
  return tidyFilter(f);
}

function nameFor(c: Candidate, taken: Set<string>, pick: <T>(list: T[]) => T): string {
  const words = c.themes.map((t) => t.name);
  // Elements come before what they describe: "Fire Dragon", "Fire & Water".
  const base = !words.length ? "" : c.themes.every((t) => t.kind === "element") ? words.join(" & ") : words.join(" ");
  const free = ENDINGS.map((e) => `${base} ${e}`.trim()).filter((n) => n.length <= 60 && !taken.has(lower(n)));
  if (free.length) return pick(free);
  for (let n = 2; ; n++) {
    const name = `${(base || "Booster").slice(0, 54)} ${n}`;
    if (!taken.has(lower(name))) return name;
  }
}

/** The picture of one of the pack's cards, a rare one first. */
function pictureFor(pool: Card[], snap: SetupSnapshot, images: Set<string>, pick: <T>(list: T[]) => T): string | null {
  const rank = (c: Card) => snap.rarities.findIndex((r) => r.id === cardRarity(c, snap));
  const found = pool.flatMap((c) => {
    const type = snap.cardTypes.find((t) => t.id === c.cardTypeId);
    const field = type?.data.fields.find((f) => f.kind === "image" && typeof c.values[f.id] === "string" && images.has(c.values[f.id] as string));
    return field ? [{ id: c.values[field.id] as string, rank: rank(c) }] : [];
  });
  if (!found.length) return null;
  const top = Math.max(...found.map((x) => x.rank));
  return pick(found.filter((x) => x.rank === top)).id;
}

function build(c: Candidate, filter: PackFilter, pool: Card[], recipe: PackRecipe, snap: SetupSnapshot, images: Set<string>, taken: Set<string>, pick: <T>(list: T[]) => T): CardPack {
  const pack = newPack(nameFor(c, taken, pick));
  pack.description = `${filterText(filter, snap)}.`.slice(0, 200);
  pack.cardsPerPack = clamp(recipe.cardsPerPack, 1, 30);
  if (recipe.growing) pack.filter = filter;
  else pack.cards = pool.map((x) => x.id);
  if (recipe.noDuplicates) pack.noDuplicates = true;
  const weights = rarityWeights(recipe.odds, snap);
  if (weights) pack.rarityWeights = weights;

  const inside = new Set(pool.map((x) => cardRarity(x, snap)));
  const above = snap.rarities.slice(1).filter((r) => inside.has(r.id));
  if (recipe.promise && above.length) pack.guarantees = [{ ...newGuarantee(pack, snap.rarities), rarityIds: above.map((r) => r.id) }];
  if (above.length) pack.look.specialRarities = [above[above.length - 1].id];
  if (recipe.price !== null) pack.price = clamp(recipe.price, 0, 1_000_000);

  const colors = c.themes.flatMap((t) => t.color ?? []);
  const [color, color2] = colors.length > 1 ? colors : colors.length ? [colors[0], darker(colors[0])] : pick(PALETTE);
  pack.look = { ...pack.look, color, color2, textColor: textOn([color, color2]) };
  if (recipe.pictures) pack.look.imageAssetId = pictureFor(pool, snap, images, pick);
  return pack;
}

/**
 * Make packs that fit the recipe. No two hold the same cards, and none holds
 * the cards of a pack in `avoid` (the game's own packs, and ideas already on
 * the table); names in `avoid` are not used again either.
 */
export function generatePacks(recipe: PackRecipe, cards: Card[], snap: SetupSnapshot, images: Set<string>, avoid: { name: string; cardIds: string[] }[] = [], random: () => number = Math.random): Ideas {
  const pick = <T>(list: T[]): T => list[Math.min(list.length - 1, Math.floor(random() * list.length))];
  const count = clamp(recipe.count, 1, MAX_IDEAS);
  // Without duplicates a pack needs at least as many cards as it gives.
  const need = Math.max(1, recipe.minCards, recipe.noDuplicates ? recipe.cardsPerPack : 1);
  const campaign = new Set(snap.rules.campaigns?.onlyCards ?? []);
  const allowed = cards.filter((c) => !c.deletedAt && !campaign.has(c.id) && !keptOut(c, snap) && fitsFilter(c, snap, recipe.only));
  const names = new Set(avoid.map((a) => lower(a.name)));
  const pools = new Set(avoid.map((a) => fingerprint(a.cardIds.filter((id) => !campaign.has(id)))));
  const left = candidates(recipe, allowed, snap, need);
  const shapes = new Map<string, number>();
  const uses = new Map<string, number>();
  const ideas: PackIdea[] = [];
  while (ideas.length < count && left.length) {
    // The kinds of pack take turns, and themes not used yet go first.
    const cost = (c: Candidate) => c.themes.reduce((n, t) => n + (uses.get(`${t.kind}:${t.value}`) ?? 0), 0) * 10 + (shapes.get(c.shape) ?? 0);
    const least = Math.min(...left.map(cost));
    const best = left.filter((c) => cost(c) === least);
    // First a shape, then one of it: there are far more mixes than single themes.
    const shape = pick([...new Set(best.map((c) => c.shape))]);
    const c = pick(best.filter((x) => x.shape === shape));
    left.splice(left.indexOf(c), 1);
    const filter = filterOf(c, recipe.only);
    const pool = allowed.filter((x) => fitsFilter(x, snap, filter));
    const print = fingerprint(pool.map((x) => x.id));
    if (pool.length < need || pools.has(print)) continue;
    const pack = build(c, filter, pool, recipe, snap, images, names, pick);
    pools.add(print);
    names.add(lower(pack.name));
    shapes.set(c.shape, (shapes.get(c.shape) ?? 0) + 1);
    c.themes.forEach((t) => uses.set(`${t.kind}:${t.value}`, (uses.get(`${t.kind}:${t.value}`) ?? 0) + 1));
    ideas.push({ pack, theme: c.themes.map((t) => t.name).join(" + ") || "All allowed cards", cardIds: pool.map((x) => x.id) });
  }
  return { ideas, short: ideas.length < count };
}
