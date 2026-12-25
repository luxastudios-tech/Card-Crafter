// Living cards: a card's picture in depth layers that drift while the card is
// shown enlarged. The core keeps the same rules in `setup/living.rs`; this
// file only works out what to draw. Drawn still everywhere else.
import type { CSSProperties } from "react";
import { CARD_LIVING_KEY, type Component, type Living, type LivingArt, type TemplateData } from "../api/types";
import type { CardLike } from "./resolve";

/** Pictures on top of the one in the field (same as the core). */
export const MAX_LIVING_LAYERS = 3;
/** The most a layer moves, as a part of the picture box's shorter side. */
const REACH = 0.06;

export function livingOf(values: Record<string, unknown> | undefined): Living {
  const v = values?.[CARD_LIVING_KEY];
  return v && typeof v === "object" && !Array.isArray(v) ? (v as Living) : {};
}

/** The layers of the picture a component shows; null when it has none. */
export function livingArt(c: Component, card: CardLike): LivingArt | null {
  if (c.kind !== "image" || !c.imageField || !card.values[c.imageField]) return null;
  const a = livingOf(card.values)[c.imageField];
  return a && Array.isArray(a.layers) && a.layers.length ? a : null;
}

export const isLiving = (t: TemplateData, card: CardLike) => t.components.some((c) => !c.hidden && livingArt(c, card));

/** Every picture the layers of a card use. */
export const livingAssets = (card: CardLike): string[] => Object.values(livingOf(card.values)).flatMap((a) => (a?.layers ?? []).map((l) => l.assetId));

/**
 * The layers of a side that has the front's values under its own: a picture
 * of its own comes with its own layers, never with those made for another
 * picture.
 */
export function layLiving(front: Living, own: Record<string, unknown> | undefined): Living | undefined {
  const mine = livingOf(own);
  const out: Living = {};
  for (const [k, a] of Object.entries(front)) if (!own?.[k]) out[k] = a;
  for (const [k, a] of Object.entries(mine)) if (own?.[k]) out[k] = a;
  return Object.keys(out).length ? out : undefined;
}

/**
 * What a layer needs to move, read by `styles/living.css`: how far (in card
 * units) and how much larger it is drawn, so its edge never shows.
 */
export function layerStyle(c: Component, move: number): CSSProperties {
  const part = (Math.max(-100, Math.min(100, move)) / 100) * REACH;
  return {
    "--living-move": `${Math.round(part * Math.min(c.w, c.h) * 100) / 100}px`,
    "--living-grow": Math.round(Math.abs(part) * 2 * 1000) / 1000,
    transformOrigin: `${c.x + c.w / 2}px ${c.y + c.h / 2}px`,
  } as CSSProperties;
}

/** Where the pointer is in `r`: -1 to 1 from left to right and from top to bottom. */
export function pointerAt(r: { left: number; top: number; width: number; height: number }, x: number, y: number): [number, number] {
  const at = (p: number, from: number, size: number) => (size > 0 ? Math.max(-1, Math.min(1, ((p - from) / size) * 2 - 1)) : 0);
  return [at(x, r.left, r.width), at(y, r.top, r.height)];
}
