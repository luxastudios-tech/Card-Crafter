// Back sides of double-sided cards: a card's second face, drawn with its own
// template from its own values. The core keeps the same rules in
// `setup/back.rs`; this file only works out what to draw.
import { BACK_ID_SUFFIX, CARD_BACK_KEY, CARD_LIVING_KEY, type Card, type CardBackSide, type SetupSnapshot } from "../api/types";
import { layLiving, livingOf } from "./living";
import { cardType } from "./resolve";

/** A card's back side when it has one that is turned on. */
export function backOf(values: Record<string, unknown> | undefined): CardBackSide | null {
  const b = values?.[CARD_BACK_KEY] as CardBackSide | undefined;
  if (!b || typeof b !== "object" || b.enabled === false) return null;
  return b;
}

/** The front card id of a back side's id, or null for any other id. */
export function frontId(id: string): string | null {
  return id.endsWith(BACK_ID_SUFFIX) ? id.slice(0, -BACK_ID_SUFFIX.length) : null;
}

export const backId = (id: string) => `${id}${BACK_ID_SUFFIX}`;

/** Card type id of the back side of a card of type `frontType`. */
export function backTypeId(b: CardBackSide, frontType: string): string {
  return b.mode === "face" && b.cardTypeId ? b.cardTypeId : frontType;
}

/** The template the back side uses when it picks none. */
export function backDefaultTemplate(b: CardBackSide, frontType: string, snap: SetupSnapshot): string | null {
  return cardType(snap, frontType)?.data.backTemplateId ?? cardType(snap, backTypeId(b, frontType))?.data.templateId ?? null;
}

/**
 * The back side of `card` as a card of its own: the back's type, name and
 * values (with the front's under them for "more information" backs), and its
 * template choice made explicit. Null when the card has no back side.
 */
export function backSideCard(card: Card, snap: SetupSnapshot): Card | null {
  const b = backOf(card.values);
  if (!b) return null;
  const values: Record<string, unknown> = {};
  if (b.mode !== "face") for (const [k, v] of Object.entries(card.values)) if (!k.startsWith("$")) values[k] = v;
  for (const [k, v] of Object.entries(b.values ?? {})) if (v !== null && v !== undefined && v !== "") values[k] = v;
  const living = layLiving(b.mode === "face" ? {} : livingOf(card.values), b.values);
  if (living) values[CARD_LIVING_KEY] = living;
  else delete values[CARD_LIVING_KEY];
  return {
    ...card,
    id: backId(card.id),
    cardTypeId: backTypeId(b, card.cardTypeId),
    name: b.name?.trim() ? b.name : card.name,
    values,
    parked: {},
    templateId: b.templateId ?? backDefaultTemplate(b, card.cardTypeId, snap),
    templateVersion: b.templateVersion ?? null,
    layout: b.layout ?? {},
  };
}

/**
 * The card a match view's `cardId` is drawn as, and its other side: a flipped
 * card's id names its back side (`<id>#back`), and its other side is the
 * front. Null when the project does not have it.
 */
export function matchSides(cardId: string, cards: Map<string, Card>, snap: SetupSnapshot): { face: Card | null; other: Card | null; back: CardBackSide | null } {
  const front = frontId(cardId);
  if (front) {
    const f = cards.get(front);
    if (!f) return { face: null, other: null, back: null };
    return { face: backSideCard(f, snap), other: f, back: backOf(f.values) };
  }
  const f = cards.get(cardId);
  if (!f) return { face: null, other: null, back: null };
  return { face: f, other: backSideCard(f, snap), back: backOf(f.values) };
}
