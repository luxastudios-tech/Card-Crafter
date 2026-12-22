// The hardest card a template has to hold: the longest name and texts, the
// biggest numbers and the most elements of the game's cards, all on one card.
import type { Card, CardTypeData, FieldDef, SetupItem, SetupSnapshot } from "../api/types";
import { costEntries, fieldText, keywordNames, type CardLike } from "../render/resolve";
import { estimate } from "../render/textLayout";
import { sampleCard } from "./model";

/** How much room a text asks for: its width in one line, and every line break. */
const room = (text: string) => estimate(text, 1, false) + 20 * (text.match(/\n/g)?.length ?? 0);

/** How demanding a field's value is to draw; 0 for nothing to draw. */
function weight(f: FieldDef, value: unknown, ty: SetupItem<CardTypeData>, snap: SetupSnapshot): number {
  if (value === undefined || value === null || value === "") return 0;
  const card: CardLike = { name: "", cardTypeId: ty.id, values: { [f.id]: value } };
  switch (f.kind) {
    case "number":
      // Digits first (100 is wider than 99), then the larger number.
      return typeof value === "number" ? String(value).length * 1e9 + Math.abs(value) + 1 : 1;
    case "boolean":
      return value ? 1 : 0;
    case "element":
      return (Array.isArray(value) ? value.length : 1) * 1000 + room(fieldText(card, f.id, snap));
    case "cost":
    case "elementCost": {
      const entries = costEntries(card, f.id, snap);
      return entries.length * 1000 + entries.reduce((n, e) => n + (Number(e.amount) || 0), 0);
    }
    case "keywords":
      return room(keywordNames(card, f.id, snap).join(", "));
    case "image":
      return 1 + room(snap.artists?.[String(value)] ?? "");
    default:
      return 1 + room(fieldText(card, f.id, snap));
  }
}

/** Values a field may take that no card may use yet: its largest number, each choice, each rarity and set. */
function possible(f: FieldDef, snap: SetupSnapshot): unknown[] {
  switch (f.kind) {
    case "choice":
      return (f.options ?? []).map((o) => (f.multiple ? [o] : o));
    case "rarity":
      return snap.rarities.map((r) => r.id);
    case "cardSet":
      return (snap.cardSets ?? []).map((s) => s.id);
    default:
      return [];
  }
}

/**
 * One card of type `ty` with the most demanding value of every field among
 * `cards`. Fields no card fills show their largest allowed number, or a
 * sample value.
 */
export function worstCaseCard(cards: Card[], ty: SetupItem<CardTypeData>, snap: SetupSnapshot): CardLike {
  const sample = sampleCard(snap, ty);
  const own = cards.filter((c) => c.cardTypeId === ty.id);
  const values: Record<string, unknown> = {};
  for (const f of ty.data.fields) {
    let best: unknown;
    let most = 0;
    for (const v of [...own.map((c) => c.values[f.id]), ...possible(f, snap)]) {
      const w = weight(f, v, ty, snap);
      if (w > most) {
        most = w;
        best = v;
      }
    }
    if (best === undefined && f.kind === "number" && f.max != null) best = f.max;
    values[f.id] = best ?? sample.values[f.id];
  }
  const name = own.reduce((a, c) => (room(c.name) > room(a) ? c.name : a), "");
  return { name: name || sample.name, cardTypeId: ty.id, values, layout: {} };
}
