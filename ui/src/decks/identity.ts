// The elements of a card, as the deck rules read them. Pure, no React.
import type { Card, CardTypeData, SetupItem } from "../api/types";
import { isX } from "../api/types";

/** Element ids set on a card (any element field of its type). */
export function cardElements(card: Card, type: SetupItem<CardTypeData> | undefined): string[] {
  const ids: string[] = [];
  type?.data.fields
    .filter((f) => f.kind === "element")
    .forEach((f) => {
      const v = card.values[f.id];
      if (typeof v === "string") ids.push(v);
      else if (Array.isArray(v)) v.forEach((x) => typeof x === "string" && ids.push(x));
    });
  return ids;
}

/** A card's elements for leader checks: its element fields and the elements in its element cost. */
export function cardIdentity(card: Card, type: SetupItem<CardTypeData> | undefined): { elements: string[]; costElements: string[] } {
  const costElements: string[] = [];
  type?.data.fields
    .filter((f) => f.kind === "elementCost")
    .forEach((f) => {
      const v = card.values[f.id];
      if (v && typeof v === "object" && !Array.isArray(v)) {
        Object.entries(v as Record<string, unknown>).forEach(([k, n]) => {
          if (k !== "any" && ((typeof n === "number" && n > 0) || isX(n)) && !costElements.includes(k)) costElements.push(k);
        });
      }
    });
  const elements = cardElements(card, type);
  return { elements: [...new Set([...elements, ...costElements])], costElements };
}
