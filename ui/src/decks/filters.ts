// Filters of the Deck Builder's collection. Pure, no React.
import type { Card, CardTypeData, DeckCardFilter, DeckReport, DeckRule, FieldKind, SetupItem, SetupSnapshot } from "../api/types";
import { scanKeywords } from "../render/resolve";
import { costOf } from "../routes/DeckStats";
import { cardIdentity } from "./identity";
import { cardTags } from "../setup/tags";

export type CollectionFilters = {
  search: string;
  typeId: string;
  elementId: string;
  fitsLeader: boolean;
  keywordId: string;
  setId: string;
  rarityId: string;
  tag: string;
  minCost: string;
  maxCost: string;
};

export const NO_COLLECTION_FILTERS: CollectionFilters = {
  search: "",
  typeId: "",
  elementId: "",
  fitsLeader: false,
  keywordId: "",
  setId: "",
  rarityId: "",
  tag: "",
  minCost: "",
  maxCost: "",
};

type Type = SetupItem<CardTypeData> | undefined;

/** Whether a card fits the elements of the checked deck's leader, as the deck rules see it. Null: there is nothing to fit. */
export function leaderFit(report: DeckReport | null, snap: SetupSnapshot): ((card: Card) => boolean) | null {
  const rule = snap.rules.deck.leader;
  const allowed = report?.leader?.allowedElements ?? [];
  if (!rule?.matchElements || !report?.leader?.cardId || !allowed.length) return null;
  const types = new Map(snap.cardTypes.map((t) => [t.id, t]));
  return (card) => {
    const id = cardIdentity(card, types.get(card.cardTypeId));
    return (!!rule.onlyElementCosts && id.costElements.length === 0) || id.elements.every((e) => allowed.includes(e));
  };
}

/** Ids a card holds in its fields of one kind. */
export function idsOf(card: Card, type: Type, kind: FieldKind): string[] {
  const out: string[] = [];
  for (const f of type?.data.fields ?? []) {
    if (f.kind !== kind) continue;
    const v = card.values[f.id];
    for (const x of Array.isArray(v) ? v : [v]) {
      if (typeof x === "string") out.push(x);
      else if (x && typeof x === "object" && typeof (x as { id?: unknown }).id === "string") out.push((x as { id: string }).id);
    }
  }
  return out;
}

/** Keywords of a card: its keyword fields, `{Name}` in its text and the ones every card of its type has. */
export function keywordsOf(card: Card, type: Type, snap: SetupSnapshot): string[] {
  const ids = new Set(idsOf(card, type, "keywords"));
  for (const k of type?.data.keywords ?? []) ids.add(typeof k === "string" ? k : k.id);
  for (const f of type?.data.fields ?? []) {
    const v = card.values[f.id];
    if ((f.kind === "text" || f.kind === "longText") && typeof v === "string" && v.includes("{")) scanKeywords(v, snap).found.forEach((k) => ids.add(k));
  }
  return [...ids];
}

/** Whether a deck rule counts the card, as the deck check does: its filter or one of its "or" filters matches. */
export function countsFor(rule: DeckRule, card: Card, snap: SetupSnapshot): boolean {
  const type = snap.cardTypes.find((t) => t.id === card.cardTypeId);
  const matches = (f: DeckCardFilter) =>
    (!f.cardTypeId || card.cardTypeId === f.cardTypeId) &&
    (!f.elementId || idsOf(card, type, "element").includes(f.elementId)) &&
    (!f.keywordId || keywordsOf(card, type, snap).includes(f.keywordId)) &&
    (!f.rarityId || idsOf(card, type, "rarity").includes(f.rarityId)) &&
    (!f.tag || cardTags(card, snap).some((t) => t.toLowerCase() === f.tag!.trim().toLowerCase()));
  return [rule.filter, ...(rule.orFilters ?? [])].some(matches);
}

const num = (s: string) => (s.trim() === "" || Number.isNaN(Number(s)) ? null : Number(s));

/** Whether a card passes the filters (the search box, element and leader checks are the screen's own). */
export function passes(card: Card, type: Type, f: CollectionFilters, snap: SetupSnapshot): boolean {
  if (f.keywordId && !keywordsOf(card, type, snap).includes(f.keywordId)) return false;
  if (f.setId && !idsOf(card, type, "cardSet").includes(f.setId)) return false;
  if (f.rarityId && !idsOf(card, type, "rarity").includes(f.rarityId)) return false;
  if (f.tag && !cardTags(card, snap).some((t) => t.toLowerCase() === f.tag.toLowerCase())) return false;
  const [min, max] = [num(f.minCost), num(f.maxCost)];
  if (min !== null || max !== null) {
    const { has, amounts } = costOf(card, type);
    if (!has) return false;
    const total = Object.values(amounts).reduce((a, b) => a + b, 0);
    if ((min !== null && total < min) || (max !== null && total > max)) return false;
  }
  return true;
}

export const anyFilter = (f: CollectionFilters) => (Object.keys(NO_COLLECTION_FILTERS) as (keyof CollectionFilters)[]).some((k) => f[k] !== NO_COLLECTION_FILTERS[k]);
