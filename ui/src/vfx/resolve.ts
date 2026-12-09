// Which visual effect plays at a moment: the card's own choice first, then
// its card type's default. Mirrors the rules in docs/visual-effects.md.
import { CARD_VISUALS_KEY } from "../api/types";
import type { CardVisuals, SetupSnapshot, TypeVisuals, VisualEffectData, VisualSlot } from "../api/types";

export interface CardRef {
  cardTypeId: string;
  values: Record<string, unknown>;
}

export interface Picked {
  effect: VisualEffectData;
  slot: VisualSlot;
  name: string;
}

export function cardVisuals(card: CardRef | null | undefined): CardVisuals {
  const v = card?.values?.[CARD_VISUALS_KEY];
  return v && typeof v === "object" ? (v as CardVisuals) : {};
}

export function typeVisuals(snap: SetupSnapshot, cardTypeId: string | undefined): TypeVisuals {
  return snap.cardTypes.find((t) => t.id === cardTypeId)?.data.visuals ?? {};
}

export const isSet = (s: VisualSlot | null | undefined): s is VisualSlot => !!s && (!!s.effect || !!s.off);

function toPicked(snap: SetupSnapshot, s: VisualSlot | undefined): Picked | null {
  if (!s || s.off || !s.effect) return null;
  const item = snap.visualEffects.find((v) => v.id === s.effect);
  return item ? { effect: item.data, slot: s, name: item.name } : null;
}

/** The first slot that is set wins; an "off" slot stops the search. */
function first(snap: SetupSnapshot, ...slots: (VisualSlot | undefined)[]): Picked | null {
  for (const s of slots) if (isSet(s)) return toPicked(snap, s);
  return null;
}

export function pickPlayed(snap: SetupSnapshot, card: CardRef | null | undefined): Picked | null {
  if (!card) return null;
  return first(snap, cardVisuals(card).played, typeVisuals(snap, card.cardTypeId).played);
}

export function pickDestroyed(snap: SetupSnapshot, card: CardRef | null | undefined): Picked | null {
  if (!card) return null;
  return first(snap, cardVisuals(card).destroyed, typeVisuals(snap, card.cardTypeId).destroyed);
}

/** The card's choice for one of its abilities: a visual, "off" (no visuals for its actions), or nothing set. */
export function pickAbility(snap: SetupSnapshot, card: CardRef | null | undefined, abilityId: string): Picked | "off" | null {
  const s = cardVisuals(card).abilities?.[abilityId];
  if (!isSet(s)) return null;
  if (s.off) return "off";
  return toPicked(snap, s);
}

export function pickAction(snap: SetupSnapshot, card: CardRef | null | undefined, effectId: string): Picked | null {
  if (!card) return null;
  const c = cardVisuals(card);
  const t = typeVisuals(snap, card.cardTypeId);
  return first(snap, c.actions?.[effectId], t.actions?.[effectId], t.action);
}

/** What a card type's or card's slot means, in words, for pickers. */
export function slotLabel(snap: SetupSnapshot, s: VisualSlot | undefined): string {
  if (!isSet(s)) return "Nothing";
  if (s.off) return "No effect";
  return snap.visualEffects.find((v) => v.id === s.effect)?.name ?? "Missing effect";
}

/** Remove empty parts so cards and types store nothing for "use the default". */
export function cleanSlots<T extends Record<string, unknown>>(v: T): T | undefined {
  const out: Record<string, unknown> = {};
  for (const [k, x] of Object.entries(v)) {
    if (x === undefined || x === null) continue;
    if (k === "abilities" || k === "actions") {
      const m = Object.fromEntries(Object.entries(x as Record<string, VisualSlot>).filter(([, s]) => isSet(s)));
      if (Object.keys(m).length) out[k] = m;
    } else if (isSet(x as VisualSlot)) out[k] = x;
  }
  return Object.keys(out).length ? (out as T) : undefined;
}
