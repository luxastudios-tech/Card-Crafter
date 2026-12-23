// Set plans: a set described as slots ("3 common Fire Units that cost 1 to 2")
// that fill up as cards are made. Pure functions; SetPlanner.tsx draws them.
import type { Card, CardTypeData, FieldKind, SetupItem, SetupSnapshot } from "../api/types";
import { costOf } from "../routes/DeckStats";
import type { CardNotes } from "./api";

export interface PlanSlot {
  id: string;
  /** How many cards the slot asks for. */
  want: number;
  /** "" for any. */
  typeId: string;
  /** "" for any, "-" for cards without an element. */
  elementId: string;
  rarityId: string;
  /** Total cost, both ends included; null for no limit. */
  costMin: number | null;
  costMax: number | null;
  note: string;
}

export interface SetPlan {
  id: string;
  name: string;
  /** Only cards of this card set count; "" counts every card. */
  setId: string;
  /** Only cards with this status (a column of the status board) count; "" counts all. */
  status: string;
  slots: PlanSlot[];
}

/** Name of the project document that holds the plans. */
export const PLANS_KEY = "set_plans";
export const MAX_SLOTS = 300;
export const MAX_WANT = 999;

export const newSlot = (patch: Partial<PlanSlot> = {}): PlanSlot => ({ id: crypto.randomUUID(), want: 1, typeId: "", elementId: "", rarityId: "", costMin: null, costMax: null, note: "", ...patch });
export const newPlan = (name: string): SetPlan => ({ id: crypto.randomUUID(), name, setId: "", status: "", slots: [] });

const str = (v: unknown) => (typeof v === "string" ? v : "");
const cost = (v: unknown) => (typeof v === "number" && v >= 0 ? v : null);

/** Plans as read from the project; anything damaged is left out. */
export function readPlans(data: unknown): SetPlan[] {
  if (!Array.isArray(data)) return [];
  return data
    .filter((p) => p && typeof p === "object" && str(p.id) && str(p.name))
    .map((p) => ({
      id: p.id,
      name: p.name,
      setId: str(p.setId),
      status: str(p.status),
      slots: (Array.isArray(p.slots) ? p.slots : [])
        .filter((s: PlanSlot) => s && typeof s === "object" && str(s.id))
        .map((s: PlanSlot) => ({ id: s.id, want: Math.min(MAX_WANT, Math.max(0, Math.round(Number(s.want) || 0))), typeId: str(s.typeId), elementId: str(s.elementId), rarityId: str(s.rarityId), costMin: cost(s.costMin), costMax: cost(s.costMax), note: str(s.note) })),
    }));
}

const typeOf = (c: Card, snap: SetupSnapshot) => snap.cardTypes.find((t) => t.id === c.cardTypeId);

/** What a card has in its fields of one kind (elements, rarity, card set). */
function picks(c: Card, type: SetupItem<CardTypeData> | undefined, kind: FieldKind): string[] {
  return (type?.data.fields ?? []).filter((f) => f.kind === kind).flatMap((f) => c.values[f.id] ?? []).filter((v): v is string => typeof v === "string" && v !== "");
}

/** Whether a card is what a slot asks for. */
export function fits(card: Card, slot: PlanSlot, snap: SetupSnapshot): boolean {
  const type = typeOf(card, snap);
  if (slot.typeId && card.cardTypeId !== slot.typeId) return false;
  const elements = picks(card, type, "element");
  if (slot.elementId === "-" ? elements.length > 0 : slot.elementId && !elements.includes(slot.elementId)) return false;
  if (slot.rarityId && !picks(card, type, "rarity").includes(slot.rarityId)) return false;
  if (slot.costMin !== null || slot.costMax !== null) {
    const { has, amounts } = costOf(card, type);
    if (!has) return false;
    const total = Object.values(amounts).reduce((a, b) => a + b, 0);
    if (slot.costMin !== null && total < slot.costMin) return false;
    if (slot.costMax !== null && total > slot.costMax) return false;
  }
  return true;
}

/** Cards a plan counts. */
export function planCards(plan: SetPlan, cards: Card[], snap: SetupSnapshot, notes: Record<string, CardNotes>): Card[] {
  return cards.filter((c) => (!plan.setId || picks(c, typeOf(c, snap), "cardSet").includes(plan.setId)) && (!plan.status || notes[c.id]?.status === plan.status));
}

export interface PlanFill {
  /** Cards in each slot, by slot id. */
  slots: Record<string, Card[]>;
  /** Cards no slot has room for. */
  extra: Card[];
  want: number;
  have: number;
}

/**
 * Put every card in at most one slot so that as many slots as possible fill
 * up. A card two slots could use goes where it is needed: when a slot is
 * full, a card in it moves on if another slot can take that one.
 */
export function fillPlan(plan: SetPlan, cards: Card[], snap: SetupSnapshot): PlanFill {
  const slots = plan.slots;
  const held: number[][] = slots.map(() => []);
  const options = cards.map((c) => slots.map((s, i) => (fits(c, s, snap) ? i : -1)).filter((i) => i >= 0));
  const place = (card: number, tried: Set<number>): boolean => {
    for (const s of options[card])
      if (!tried.has(s) && held[s].length < slots[s].want) {
        held[s].push(card);
        return true;
      }
    for (const s of options[card]) {
      if (tried.has(s) || slots[s].want === 0) continue;
      tried.add(s);
      for (let k = 0; k < held[s].length; k++) {
        if (place(held[s][k], tried)) {
          held[s][k] = card;
          return true;
        }
      }
    }
    return false;
  };
  // Slots a failed search went through are full for good: no later card can
  // free them, so they are not searched again.
  const full = new Set<number>();
  const extra = cards.filter((_, i) => {
    const tried = new Set(full);
    if (place(i, tried)) return false;
    tried.forEach((s) => full.add(s));
    return true;
  });
  return {
    slots: Object.fromEntries(slots.map((s, i) => [s.id, held[i].map((c) => cards[c]).sort((a, b) => a.name.localeCompare(b.name))])),
    extra,
    want: slots.reduce((n, s) => n + s.want, 0),
    have: held.reduce((n, h) => n + h.length, 0),
  };
}

/** Values a new card for this slot starts with, for the fields its type has. */
export function slotValues(slot: PlanSlot, plan: SetPlan, type: SetupItem<CardTypeData>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  const set = (kind: FieldKind, id: string) => {
    const f = type.data.fields.find((x) => x.kind === kind);
    if (f && id && id !== "-") out[f.id] = f.multiple ? [id] : id;
  };
  set("element", slot.elementId);
  set("rarity", slot.rarityId);
  set("cardSet", plan.setId);
  return out;
}

/** One slot for each element and rarity picked: a quick start for a plan. */
export function gridSlots(typeId: string, elements: string[], rarities: { id: string; want: number }[]): PlanSlot[] {
  return (elements.length ? elements : [""]).flatMap((elementId) => rarities.filter((r) => r.want > 0).map((r) => newSlot({ typeId, elementId, rarityId: r.id, want: r.want })));
}
