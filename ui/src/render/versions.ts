// Alternate versions of a card, and the "print" of a copy: which version it
// is and which foil it has. The core keeps the same rules in
// `setup/versions.rs`; this file only works out what to draw.
import { CARD_LIVING_KEY, CARD_VERSIONS_KEY, type Card, type CardVersion, type FieldDef, type FoilKind, type PrintCounts } from "../api/types";
import { layLiving, livingOf } from "./living";

/** Most versions a card can have (same as the core). */
export const MAX_VERSIONS = 20;

/** A card's versions, in the creator's order. */
export function versionsOf(values: Record<string, unknown> | undefined): CardVersion[] {
  const v = values?.[CARD_VERSIONS_KEY];
  return Array.isArray(v) ? v.filter((x): x is CardVersion => !!x && typeof x === "object" && typeof (x as CardVersion).id === "string") : [];
}

/** Fields a version may have its own value for (looks only, never rules). */
export const versionField = (f: FieldDef) => f.kind === "image" || f.kind === "text" || f.kind === "longText" || f.kind === "rarity";

/** Id of a version as a drawn side of its card, for template updates. */
export const versionSideId = (cardId: string, version: string) => `${cardId}#v:${version}`;

export function printKey(version: string | null | undefined, foil: string | null | undefined): string {
  if (!version) return foil ?? "";
  return foil ? `v:${version}+${foil}` : `v:${version}`;
}

export function splitPrint(print: string | null | undefined): { version: string | null; foil: string | null } {
  if (!print) return { version: null, foil: null };
  if (!print.startsWith("v:")) return { version: null, foil: print };
  const rest = print.slice(2);
  const plus = rest.indexOf("+");
  return plus < 0 ? { version: rest, foil: null } : { version: rest.slice(0, plus), foil: rest.slice(plus + 1) || null };
}

const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/**
 * `card` drawn as one of its versions (the card itself for an unknown one).
 * `printed` is the card as designed when `card` carries a match's live
 * values: a value changed during the match stays on show.
 */
export function versionCard(card: Card, version: CardVersion | undefined, printed: Card = card): Card {
  if (!version) return card;
  const values = { ...card.values };
  for (const [k, v] of Object.entries(version.values ?? {})) {
    if (v === null || v === undefined || v === "") continue;
    if (same(card.values[k], printed.values[k])) values[k] = v;
  }
  const living = layLiving(livingOf(card.values), version.values);
  if (living) values[CARD_LIVING_KEY] = living;
  else delete values[CARD_LIVING_KEY];
  const own = Object.keys(version.layout ?? {}).length > 0;
  return {
    ...card,
    values,
    ...(version.templateId ? { templateId: version.templateId, templateVersion: version.templateVersion ?? null, layout: version.layout ?? {} } : own ? { layout: version.layout! } : {}),
  };
}

/** What to draw for a copy: its version's card and its foil. */
export function printLook(card: Card, print: string | null | undefined, foils: FoilKind[], printed: Card = card): { card: Card; foil: FoilKind | undefined } {
  const { version, foil } = splitPrint(print);
  return {
    card: version ? versionCard(card, versionsOf(printed.values).find((v) => v.id === version), printed) : card,
    foil: foil ? foils.find((f) => f.id === foil) : undefined,
  };
}

/** "Full art", "Holo", "Full art, Holo"; null when the card or game no longer has it. */
export function printName(card: Card, print: string, foils: FoilKind[]): string | null {
  const { version, foil } = splitPrint(print);
  const v = version ? versionsOf(card.values).find((x) => x.id === version) : undefined;
  const f = foil ? foils.find((x) => x.id === foil) : undefined;
  if ((version && !v) || (foil && !f) || (!v && !f)) return null;
  return [v?.name, f?.name].filter(Boolean).join(", ");
}

/** Every print a creator can put in a deck: versions, foils, and foils of versions. */
export function allPrints(card: Card, foils: FoilKind[]): string[] {
  const vs = versionsOf(card.values);
  return [...vs.map((v) => printKey(v.id, null)), ...foils.map((f) => printKey(null, f.id)), ...vs.flatMap((v) => foils.map((f) => printKey(v.id, f.id)))];
}

/** The copies counted in `p`, only prints the card and game still have. */
export function livePrints(card: Card | undefined, p: PrintCounts | undefined, foils: FoilKind[]): [string, number][] {
  if (!card || !p) return [];
  return Object.entries(p).filter(([k, n]) => n > 0 && printName(card, k, foils) !== null);
}

/** Keep at most `count` copies, in order. */
export function capPrints(p: PrintCounts, count: number): PrintCounts {
  let left = count;
  const out: PrintCounts = {};
  for (const [k, n] of Object.entries(p)) {
    const take = Math.min(n, left);
    if (take > 0) out[k] = take;
    left -= Math.max(0, take);
  }
  return out;
}
