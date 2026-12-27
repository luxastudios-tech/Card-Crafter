// Which card a picture file belongs to, from its file name.
import type { Card, SetupSnapshot } from "../api/types";
import type { ArtFile, ArtTarget } from "../api/looks";
import { backOf, backTypeId } from "../render/back";
import { cardType } from "../render/resolve";

/** One side of a card (or of every card with that name) a picture can go to. */
export interface ArtPlace {
  /** What the person sees and types: "Ember Scout" or "Ember Scout (back)". */
  label: string;
  targets: ArtTarget[];
  /** Pictures there now. */
  current: string[];
}

/** How sure a match is: the exact name, the name with extras such as "v2" taken off, or only similar. */
export type Sureness = "exact" | "likely" | "similar";

export interface ArtMatch {
  file: ArtFile;
  place: ArtPlace | null;
  how: Sureness | "picked" | null;
  /** Whether it will be imported. */
  use: boolean;
}

/** Letters and digits only, without accents or case. */
export const plainName = (s: string) =>
  s
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/&/g, "and")
    .replace(/[^\p{L}\p{N}]/gu, "");

/** Every place a picture can go, by name. `fieldId`: that picture field; otherwise each type's first. */
export function artPlaces(cards: Card[], snap: SetupSnapshot, fieldId?: string): ArtPlace[] {
  const out = new Map<string, ArtPlace>();
  const add = (label: string, cardId: string, typeId: string, values: Record<string, unknown>, back: boolean) => {
    const images = cardType(snap, typeId)?.data.fields.filter((f) => f.kind === "image") ?? [];
    const field = fieldId ? images.find((f) => f.id === fieldId) : images[0];
    if (!field) return;
    const key = label.toLowerCase();
    if (!out.has(key)) out.set(key, { label, targets: [], current: [] });
    const p = out.get(key)!;
    p.targets.push({ cardId, field: field.id, back });
    const now = values[field.id];
    if (typeof now === "string" && now) p.current.push(now);
  };
  for (const c of cards) {
    if (c.deletedAt) continue;
    add(c.name, c.id, c.cardTypeId, c.values, false);
    const b = backOf(c.values);
    if (b) add(`${c.name} (back)`, c.id, backTypeId(b, c.cardTypeId), b.values ?? {}, true);
  }
  return [...out.values()].sort((a, b) => a.label.localeCompare(b.label));
}

const BACK = /[\s_\-([]*(?:back|backside|back side|reverse)[\s)\]]*$/i;

/** The name without what people add to file names: numbers in front, "art", "final", "v2", "(1)", "copy". */
export function cleanedName(stem: string): string {
  let s = stem.replace(/[_]+/g, " ").trim();
  s = s.replace(/^\d+\s*[-.)\s]\s*(?=\p{L})/u, "");
  for (let last = ""; last !== s; ) {
    last = s;
    s = s
      .replace(/[\s\-([]+(?:v|ver|version)\.?\s*\d+[\s)\]]*$/i, "")
      .replace(/[\s\-([]+(?:art|artwork|illustration|final|copy|front|new|image|picture|card|hd|hires)[\s)\]]*$/i, "")
      .replace(/\s*[([]\s*\d+\s*[)\]]$/, "")
      .replace(/[\s-]+\d+$/, "")
      .trim();
  }
  return s;
}

/** Edits to turn one word into the other, stopping early once above `limit`. */
function distance(a: string, b: string, limit: number): number {
  if (Math.abs(a.length - b.length) > limit) return limit + 1;
  let prev = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const row = [i];
    let least = i;
    for (let j = 1; j <= b.length; j++) {
      row[j] = Math.min(prev[j] + 1, row[j - 1] + 1, prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      least = Math.min(least, row[j]);
    }
    if (least > limit) return limit + 1;
    prev = row;
  }
  return prev[b.length];
}

/** The place whose name is closest, when it is close and clearly closer than the next. */
function closest(name: string, places: { plain: string; place: ArtPlace }[]): ArtPlace | null {
  if (name.length < 4) return null;
  const limit = Math.max(1, Math.floor(name.length * 0.25));
  let best: ArtPlace | null = null;
  let least = limit + 1;
  let tie = false;
  for (const p of places) {
    const d = distance(name, p.plain, limit);
    if (d < least) {
      least = d;
      best = p.place;
      tie = false;
    } else if (d === least && d <= limit) tie = true;
  }
  if (best) return tie ? null : best;
  // "solaron dawnstorm herald sketch": the longest whole card name inside it.
  const inside = places.filter((p) => p.plain.length >= 5 && name.includes(p.plain)).sort((a, b) => b.plain.length - a.plain.length);
  return inside[0] && inside[0].plain.length !== inside[1]?.plain.length ? inside[0].place : null;
}

/**
 * Match every file to a card. Similar names are proposed but not ticked, and
 * when several files fit one card only the surest is ticked.
 */
export function matchArt(files: ArtFile[], places: ArtPlace[]): ArtMatch[] {
  const sides = (back: boolean) => places.filter((p) => p.targets[0].back === back).map((place) => ({ plain: plainName(back ? place.label.replace(/ \(back\)$/, "") : place.label), place }));
  const fronts = sides(false);
  const backs = sides(true);
  const index = (list: typeof fronts) => {
    const m = new Map<string, ArtPlace>();
    for (const p of list) if (p.plain && !m.has(p.plain)) m.set(p.plain, p.place);
    return m;
  };
  const frontBy = index(fronts);
  const backBy = index(backs);
  const out = files.map((file): ArtMatch => {
    const none: ArtMatch = { file, place: null, how: null, use: false };
    // A card may be called "Fall Back": a whole name wins over the word "back".
    const whole = frontBy.get(plainName(file.name));
    if (whole) return { file, place: whole, how: "exact", use: true };
    const isBack = BACK.test(file.name) && file.name.replace(BACK, "").trim() !== "";
    const stem = isBack ? file.name.replace(BACK, "") : file.name;
    const by = isBack ? backBy : frontBy;
    const exact = by.get(plainName(stem));
    if (exact) return { file, place: exact, how: "exact", use: true };
    const clean = plainName(cleanedName(stem));
    const likely = clean ? by.get(clean) : undefined;
    if (likely) return { file, place: likely, how: "likely", use: true };
    const near = closest(clean || plainName(stem), isBack ? backs : fronts);
    return near ? { file, place: near, how: "similar", use: false } : none;
  });
  return oneEach(out);
}

const RANK: Record<string, number> = { picked: 0, exact: 1, likely: 2, similar: 3 };

/** Untick all but the surest file of each card. */
export function oneEach(list: ArtMatch[]): ArtMatch[] {
  const best = new Map<string, ArtMatch>();
  for (const m of list) {
    if (!m.place || !m.use) continue;
    const cur = best.get(m.place.label);
    if (!cur || RANK[m.how ?? "similar"] < RANK[cur.how ?? "similar"]) best.set(m.place.label, m);
  }
  return list.map((m) => (m.use && m.place && best.get(m.place.label) !== m ? { ...m, use: false } : m));
}
