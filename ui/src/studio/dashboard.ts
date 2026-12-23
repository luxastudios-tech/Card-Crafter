// The numbers behind the dashboard: which cards count, which lack artwork,
// elements against costs, and what was worked on last. Pure functions;
// routes/Dashboard.tsx draws them.
import type { Card, Deck, SetupItem, SetupSnapshot } from "../api/types";
import { cardIdentity } from "../routes/DeckBuilder";
import { CURVE_CAP, costOf } from "../routes/DeckStats";
import { SETUP_KINDS } from "./QuickOpen";

const typeOf = (c: Card, snap: SetupSnapshot) => snap.cardTypes.find((t) => t.id === c.cardTypeId);

/** The cards the dashboard looks at. `setId` "" is every card. */
export function counted(cards: Card[], snap: SetupSnapshot, setId: string, demo: boolean): Card[] {
  return cards.filter((c) => {
    if (c.isDemo && !demo) return false;
    if (!setId) return true;
    return (typeOf(c, snap)?.data.fields ?? []).some((f) => f.kind === "cardSet" && [c.values[f.id]].flat().includes(setId));
  });
}

export interface ArtReport {
  /** Cards whose type has a picture field. */
  withField: number;
  /** Of those, the ones without any picture. */
  missing: Card[];
}

export function artReport(cards: Card[], snap: SetupSnapshot): ArtReport {
  const fields = new Map(snap.cardTypes.map((t) => [t.id, t.data.fields.filter((f) => f.kind === "image").map((f) => f.id)]));
  const able = cards.filter((c) => (fields.get(c.cardTypeId) ?? []).length > 0);
  return { withField: able.length, missing: able.filter((c) => fields.get(c.cardTypeId)!.every((id) => !c.values[id])) };
}

export interface BalanceRow {
  id: string;
  name: string;
  /** null: cards without an element. */
  color: string | null;
  /** Cards by total cost; the last one is that cost and more. */
  counts: number[];
  total: number;
}
export interface Balance {
  rows: BalanceRow[];
  /** Costs shown, 0 up to this. */
  maxCost: number;
  /** The most cards in one square. */
  peak: number;
  /** Cards whose type has no cost field; they are left out. */
  uncosted: number;
}

/** Cards by element and cost. A card with several elements counts in each. */
export function balance(cards: Card[], snap: SetupSnapshot): Balance {
  const rows: BalanceRow[] = [...snap.elements.map((e) => ({ id: e.id, name: e.name, color: e.data.color as string | null })), { id: "-", name: "No element", color: null }].map((r) => ({ ...r, counts: Array<number>(CURVE_CAP + 1).fill(0), total: 0 }));
  const byId = new Map(rows.map((r) => [r.id, r]));
  let uncosted = 0;
  let maxCost = 0;
  for (const c of cards) {
    const type = typeOf(c, snap);
    const { has, amounts } = costOf(c, type);
    if (!has) {
      uncosted++;
      continue;
    }
    const cost = Math.min(CURVE_CAP, Math.max(0, Math.round(Object.values(amounts).reduce((a, b) => a + b, 0))));
    maxCost = Math.max(maxCost, cost);
    const own = cardIdentity(c, type).elements.filter((e) => byId.has(e));
    for (const e of own.length ? new Set(own) : ["-"]) {
      const row = byId.get(e)!;
      row.counts[cost]++;
      row.total++;
    }
  }
  const shown = rows.filter((r) => r.id !== "-" || r.total > 0);
  shown.forEach((r) => (r.counts = r.counts.slice(0, maxCost + 1)));
  return { rows: shown, maxCost, peak: Math.max(0, ...shown.flatMap((r) => r.counts)), uncosted };
}

export interface RecentItem {
  key: string;
  name: string;
  /** "Card", "Deck", "Template"… */
  kind: string;
  to: string;
  at: string;
  made: boolean;
}

/** What was changed last, newest first. Demo content counts once it was changed. */
export function recentWork(cards: Card[], decks: Deck[], snap: SetupSnapshot, limit = 12): RecentItem[] {
  const out: RecentItem[] = [];
  const add = (x: { id: string; name: string; isDemo: boolean; createdAt: string; updatedAt: string }, kind: string, to: string) => {
    const made = x.createdAt === x.updatedAt;
    if (x.updatedAt && !(x.isDemo && made)) out.push({ key: `${kind}:${x.id}`, name: x.name, kind, to, at: x.updatedAt, made });
  };
  cards.forEach((c) => add(c, "Card", `/cards/${c.id}`));
  decks.forEach((d) => add(d, "Deck", `/decks/${d.id}`));
  snap.templates.forEach((t) => add(t, "Template", `/templates/${t.id}`));
  for (const k of SETUP_KINDS) for (const i of (snap[k.key] as SetupItem[] | undefined) ?? []) add(i, k.label, `/setup?tab=${k.kind}&item=${i.id}`);
  return out.sort((a, b) => b.at.localeCompare(a.at) || a.name.localeCompare(b.name)).slice(0, limit);
}
