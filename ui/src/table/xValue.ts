// Helpers for cards and abilities whose X the player picks.
import type { CardTypeData, XRule } from "../api/types";
import { isX } from "../api/types";

/** Whether a card with these printed values asks its player for X when played. */
export function asksForX(values: Record<string, unknown> | undefined, type: CardTypeData | undefined): boolean {
  if (!values || !type) return false;
  let usesX = false;
  let rule: XRule | null = null;
  for (const f of type.fields) {
    const v = values[f.id];
    if (f.kind === "xValue" && v && typeof v === "object" && !rule) rule = v as XRule;
    if (f.kind === "number" && isX(v)) usesX = true;
    if ((f.kind === "cost" || f.kind === "elementCost") && v && typeof v === "object" && Object.values(v as Record<string, unknown>).some(isX)) usesX = true;
  }
  if (rule) usesX = true;
  return usesX && (rule?.source ?? "choose") === "choose";
}

/** Keep a picked X inside what can be paid. */
export function clampX(x: number, range: { min: number; max: number } | undefined): number {
  const n = Number.isFinite(x) ? Math.round(x) : 0;
  if (!range) return Math.max(0, Math.min(99, n));
  return Math.max(range.min, Math.min(range.max, n));
}
