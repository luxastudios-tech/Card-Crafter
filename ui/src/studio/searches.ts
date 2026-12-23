// Card library filters, and saved searches: named sets of filters kept in
// the project. Pure functions; the Cards screen draws them.
import type { CardQuery, FilterOp } from "../api/types";

export interface FieldCondition {
  field: string;
  op: FilterOp;
  value: string;
}

export type CardFilters = {
  search: string;
  typeId: string;
  elementId: string;
  rarityId: string;
  setId: string;
  keywordId: string;
  needsAbility: boolean;
  /** "" (any), "notes" or "todos". */
  notes: string;
  /** "" (any), "-" (cards without a status) or a column of the status board. */
  status: string;
  /** Every one has to hold. */
  fields: FieldCondition[];
  sortBy: string;
  descending: boolean;
};

export const NO_FILTERS: CardFilters = {
  search: "",
  typeId: "",
  elementId: "",
  rarityId: "",
  setId: "",
  keywordId: "",
  needsAbility: false,
  notes: "",
  status: "",
  fields: [],
  sortBy: "name",
  descending: false,
};

export interface SavedSearch {
  id: string;
  name: string;
  filters: CardFilters;
}

/** Name of the project document that holds the saved searches. */
export const SEARCHES_KEY = "saved_searches";

export const needsValue = (op: FilterOp) => op !== "isEmpty" && op !== "notEmpty";

/** Whether a field condition is filled in; half-typed ones do not filter. */
const complete = (c: FieldCondition) => !!c.field && (!needsValue(c.op) || !!c.value.trim());

export function filtersActive(f: CardFilters): boolean {
  return !!(f.search.trim() || f.typeId || f.elementId || f.rarityId || f.setId || f.keywordId || f.needsAbility || f.notes || f.status || f.fields.some(complete));
}

export const sameFilters = (a: CardFilters, b: CardFilters) => (Object.keys(NO_FILTERS) as (keyof CardFilters)[]).every((k) => JSON.stringify(a[k]) === JSON.stringify(b[k]));

/** The library query for a set of filters (without paging). */
export function queryFor(f: CardFilters): CardQuery {
  const q: CardQuery = { sort: { by: f.sortBy, descending: f.descending } };
  if (f.search.trim()) q.search = f.search;
  if (f.typeId) q.cardTypeIds = [f.typeId];
  if (f.elementId) q.elementIds = [f.elementId];
  if (f.rarityId) q.rarityIds = [f.rarityId];
  if (f.setId) q.setIds = [f.setId];
  if (f.keywordId) q.keywordIds = [f.keywordId];
  if (f.needsAbility) q.needsAbility = true;
  if (f.notes === "notes") q.hasNotes = true;
  if (f.notes === "todos") q.openTodos = true;
  if (f.status) q.status = f.status === "-" ? "" : f.status;
  const fields = f.fields.filter(complete);
  if (fields.length) {
    q.fieldFilters = fields.map((c) => {
      if (!needsValue(c.op)) return { field: c.field, op: c.op, value: undefined };
      const num = Number(c.value);
      return { field: c.field, op: c.op, value: Number.isNaN(num) ? c.value : num };
    });
  }
  return q;
}

/** Saved searches as read from the project; anything damaged is left out and missing filters are off. */
export function readSearches(data: unknown): SavedSearch[] {
  if (!Array.isArray(data)) return [];
  const out: SavedSearch[] = [];
  for (const s of data) {
    if (!s || typeof s !== "object" || typeof s.id !== "string" || typeof s.name !== "string") continue;
    const filters = { ...NO_FILTERS };
    for (const k of Object.keys(NO_FILTERS) as (keyof CardFilters)[]) {
      const v = s.filters?.[k];
      if (typeof v === typeof NO_FILTERS[k]) (filters as Record<string, unknown>)[k] = v;
    }
    filters.fields = (Array.isArray(filters.fields) ? filters.fields : []).filter((c) => c && typeof c.field === "string" && typeof c.op === "string" && typeof c.value === "string");
    out.push({ id: s.id, name: s.name, filters });
  }
  return out;
}

/** The list with a search added, or replaced when the name is taken (ignoring case). */
export function withSearch(list: SavedSearch[], name: string, filters: CardFilters, id: string): SavedSearch[] {
  const n = name.trim();
  const at = list.findIndex((s) => s.name.toLowerCase() === n.toLowerCase());
  const next = at >= 0 ? list.map((s, i) => (i === at ? { ...s, name: n, filters } : s)) : [...list, { id, name: n, filters }];
  return next.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" }));
}
