// What lies in a player's binders: one for each set of the game, with a
// pocket for every card, and for every version of it when the creator wants
// that. Pure.
import type { BinderOptions, Card, CardOwnership, CardVersion, SetupSnapshot } from "../api/types";
import { elementIds } from "../render/resolve";
import { printKey, splitPrint, versionsOf } from "../render/versions";
import { cardRarity, cardSetId } from "./model";
import { keptOut } from "../cards/keptOut";

export const DEFAULT_BINDER: BinderOptions = { columns: 3, rows: 3, versions: true, names: true };

export interface Pocket {
  /** Its number in the binder, from 1. */
  n: number;
  card: Card;
  version: CardVersion | null;
  owned: boolean;
  /** Copies the player has of just this; null: not counted. */
  copies: number | null;
  /** How the copy in the pocket looks: a foil when the player has one. */
  print: string;
}

export interface BinderSet {
  /** A set's id; "": cards without a set. */
  id: string;
  name: string;
  color?: string;
  iconAssetId?: string | null;
  code?: string;
  pockets: Pocket[];
}

/** One card's pockets. No ownership list: the player has everything. */
function pocketsOf(card: Card, o: CardOwnership | undefined, everything: boolean, split: boolean, foils: Set<string>): Omit<Pocket, "n">[] {
  const mine = Object.entries(o?.foils ?? {}).filter(([, n]) => n > 0);
  const versions = versionsOf(card.values);
  const known = new Set(versions.map((v) => v.id));
  const has = (version: string | null) => mine.filter(([k]) => splitPrint(k).version === version);
  const best = (list: [string, number][]) => list.map(([k]) => k).find((k) => foils.has(splitPrint(k).foil ?? ""));
  const special = split ? mine.reduce((n, [k, x]) => n + (known.has(splitPrint(k).version ?? "") ? x : 0), 0) : 0;
  const pulled = o?.pulled ?? 0;
  const base: Omit<Pocket, "n"> = {
    card,
    version: null,
    owned: everything || (!!o && (special > 0 ? pulled > special : o.allowed !== 0)),
    copies: everything ? null : pulled - special || null,
    print: best(has(null)) ?? "",
  };
  if (!split) return [base];
  return [
    base,
    ...versions.map((version) => {
      const list = has(version.id);
      const copies = list.reduce((n, [, x]) => n + x, 0);
      return { card, version, owned: everything || copies > 0, copies: copies || null, print: best(list) ?? printKey(version.id, null) };
    }),
  ];
}

/** The binders, in the order of the game's sets; cards without a set come last. */
export function binders(snap: SetupSnapshot, cards: Card[], ownership: CardOwnership[] | null, options: BinderOptions): BinderSet[] {
  const own = new Map((ownership ?? []).map((o) => [o.cardId, o]));
  const foils = new Set((snap.rules.packs?.foils ?? []).map((f) => f.id));
  const at = (list: { id: string }[], id: string | undefined) => {
    const i = list.findIndex((x) => x.id === id);
    return i < 0 ? list.length : i;
  };
  const place = (c: Card) => (options.order === "rarity" ? at(snap.rarities, cardRarity(c, snap)) : options.order === "cardType" ? at(snap.cardTypes, c.cardTypeId) : options.order === "element" ? at(snap.elements, elementIds(c, snap)[0]) : 0);
  const sorted = cards.filter((c) => !keptOut(c, snap)).map((c) => ({ c, at: place(c) })).sort((a, b) => a.at - b.at || a.c.name.localeCompare(b.c.name));
  const by = new Map<string, Card[]>();
  for (const { c } of sorted) {
    const id = cardSetId(c, snap) ?? "";
    const key = snap.cardSets.some((s) => s.id === id) ? id : "";
    by.set(key, [...(by.get(key) ?? []), c]);
  }
  const fill = (list: Card[]) => list.flatMap((c) => pocketsOf(c, own.get(c.id), !ownership, options.versions, foils)).map((p, i) => ({ ...p, n: i + 1 }));
  const out: BinderSet[] = snap.cardSets
    .filter((s) => by.has(s.id))
    .map((s) => ({ id: s.id, name: s.name, color: s.data.color, iconAssetId: s.data.iconAssetId, code: s.data.code, pockets: fill(by.get(s.id)!) }));
  const rest = by.get("");
  if (rest) out.push({ id: "", name: out.length ? "Other cards" : "All cards", pockets: fill(rest) });
  return out;
}

export const filled = (b: BinderSet) => b.pockets.filter((p) => p.owned).length;

/** The pockets on each page. */
export function pagesOf(b: BinderSet, options: BinderOptions): Pocket[][] {
  const size = Math.max(1, options.columns * options.rows);
  return Array.from({ length: Math.ceil(b.pockets.length / size) }, (_, i) => b.pockets.slice(i * size, (i + 1) * size));
}
