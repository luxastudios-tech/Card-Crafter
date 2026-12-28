// Deck stats for the Deck Builder: the cost curve, the element spread and the
// card type spread. Everything comes from the game's own setup (its cost
// fields, resources, elements and card types), so a game without costs or
// elements simply shows fewer sections.
import { useState } from "react";
import { ANY_ELEMENT, type Card, type CardTypeData, type DeckEntry, type SetupItem, type SetupSnapshot } from "../api/types";
import { cardIdentity } from "../decks/identity";

/** Costs at or above this are counted together as "N+". */
export const CURVE_CAP = 10;

export interface Currency {
  /** `resource:<id>`, `element:<id>` or `element:any`. */
  key: string;
  name: string;
}

export interface DeckStats {
  copies: number;
  /** Copies whose card type has a cost field. */
  costed: number;
  /** Copies by total cost (index = cost, last = CURVE_CAP and more). */
  curve: number[];
  average: number | null;
  /** Everything costs are paid in, in setup order (only those used). */
  currencies: Currency[];
  /** Copies with no element at all. */
  noElement: number;
  elements: { id: string; name: string; color: string; copies: number }[];
  types: { id: string; name: string; copies: number }[];
}

/** A card's cost amounts by currency key (cost and element cost fields). */
export function costOf(card: Card, type: SetupItem<CardTypeData> | undefined): { has: boolean; amounts: Record<string, number> } {
  const amounts: Record<string, number> = {};
  let has = false;
  for (const f of type?.data.fields ?? []) {
    if (f.kind !== "cost" && f.kind !== "elementCost") continue;
    has = true;
    const v = card.values[f.id];
    if (!v || typeof v !== "object" || Array.isArray(v)) continue;
    for (const [k, n] of Object.entries(v as Record<string, unknown>)) {
      if (typeof n !== "number" || n <= 0) continue;
      const key = f.kind === "cost" ? `resource:${k}` : `element:${k}`;
      amounts[key] = (amounts[key] ?? 0) + n;
    }
  }
  return { has, amounts };
}

/**
 * Stats for the deck's entries. `currency` limits the cost curve to one
 * thing costs are paid in (null: the total of all of them).
 */
export function deckStats(entries: DeckEntry[], cards: Map<string, Card>, snap: SetupSnapshot, currency: string | null = null): DeckStats {
  const typeOf = new Map(snap.cardTypes.map((t) => [t.id, t]));
  const curve = Array<number>(CURVE_CAP + 1).fill(0);
  const used = new Set<string>();
  const elementCopies = new Map<string, number>();
  const typeCopies = new Map<string, number>();
  let copies = 0;
  let costed = 0;
  let sum = 0;
  let noElement = 0;
  for (const e of entries) {
    const card = cards.get(e.cardId);
    if (!card || e.count <= 0) continue;
    const type = typeOf.get(card.cardTypeId);
    copies += e.count;
    typeCopies.set(card.cardTypeId, (typeCopies.get(card.cardTypeId) ?? 0) + e.count);
    const { has, amounts } = costOf(card, type);
    Object.keys(amounts).forEach((k) => used.add(k));
    if (has) {
      const total = currency === null ? Object.values(amounts).reduce((a, b) => a + b, 0) : amounts[currency] ?? 0;
      costed += e.count;
      sum += total * e.count;
      curve[Math.min(CURVE_CAP, Math.max(0, Math.round(total)))] += e.count;
    }
    const { elements } = cardIdentity(card, type);
    if (elements.length === 0) noElement += e.count;
    elements.forEach((id) => elementCopies.set(id, (elementCopies.get(id) ?? 0) + e.count));
  }
  const currencies: Currency[] = [
    ...snap.resources.filter((r) => used.has(`resource:${r.id}`)).map((r) => ({ key: `resource:${r.id}`, name: r.name })),
    ...(used.has(`element:${ANY_ELEMENT}`) ? [{ key: `element:${ANY_ELEMENT}`, name: "Any element" }] : []),
    ...snap.elements.filter((x) => used.has(`element:${x.id}`)).map((x) => ({ key: `element:${x.id}`, name: x.name })),
  ];
  return {
    copies,
    costed,
    curve,
    average: costed > 0 ? sum / costed : null,
    currencies,
    noElement,
    elements: snap.elements.filter((x) => elementCopies.has(x.id)).map((x) => ({ id: x.id, name: x.name, color: x.data.color, copies: elementCopies.get(x.id)! })),
    types: snap.cardTypes.filter((t) => typeCopies.has(t.id)).map((t) => ({ id: t.id, name: t.name, copies: typeCopies.get(t.id)! })),
  };
}

const pct = (n: number, of: number) => (of > 0 ? `${Math.round((n / of) * 100)}%` : "0%");

function SpreadRow({ name, copies, of, color }: { name: string; copies: number; of: number; color: string }) {
  return (
    <li className="deck-spread-row" title={`${name}: ${copies} of ${of} cards (${pct(copies, of)})`}>
      <span className="deck-spread-name">{name}</span>
      <span className="deck-spread-track">
        <span className="deck-spread-bar" style={{ width: pct(copies, of), background: color }} />
      </span>
      <span className="deck-spread-num">
        {copies} <span className="muted">· {pct(copies, of)}</span>
      </span>
    </li>
  );
}

export function DeckStatsPanel({ entries, cards, snap, title = "Deck stats" }: { entries: DeckEntry[]; cards: Map<string, Card>; snap: SetupSnapshot; title?: string }) {
  const [currency, setCurrency] = useState<string | null>(null);
  const all = deckStats(entries, cards, snap, null);
  const valid = currency !== null && all.currencies.some((c) => c.key === currency) ? currency : null;
  const stats = valid === null ? all : deckStats(entries, cards, snap, valid);
  if (stats.copies === 0) return null;
  const last = stats.curve.reduce((m, n, i) => (n > 0 ? i : m), 0);
  const bars = stats.curve.slice(0, Math.max(last, 3) + 1);
  const peak = Math.max(1, ...bars);
  const unpriced = stats.copies - stats.costed;
  return (
    <details className="deck-stats" open aria-label={title}>
      <summary>
        <h4>{title}</h4>
      </summary>
      {stats.costed > 0 && (
        <div className="deck-stats-block">
          <div className="row wrap">
            <h5 className="grow">Cost curve</h5>
            {all.currencies.length > 1 && (
              <select aria-label="Cost curve counts" value={valid ?? ""} onChange={(e) => setCurrency(e.target.value || null)}>
                <option value="">All costs added up</option>
                {all.currencies.map((c) => (
                  <option key={c.key} value={c.key}>
                    {c.name} only
                  </option>
                ))}
              </select>
            )}
          </div>
          <ol className="deck-curve" aria-label="Cost curve">
            {bars.map((n, cost) => {
              const label = cost === CURVE_CAP ? `${CURVE_CAP}+` : String(cost);
              return (
                <li key={cost} title={`Cost ${label}: ${n} ${n === 1 ? "card" : "cards"}`} aria-label={`Cost ${label}: ${n}`}>
                  <span className="deck-curve-count">{n > 0 ? n : ""}</span>
                  <span className="deck-curve-bar" style={{ height: `${(n / peak) * 100}%` }} />
                  <span className="deck-curve-cost">{label}</span>
                </li>
              );
            })}
          </ol>
          <p className="muted small">
            Average cost {stats.average!.toFixed(1)}
            {unpriced > 0 && ` · ${unpriced} ${unpriced === 1 ? "card has" : "cards have"} no cost field and ${unpriced === 1 ? "is" : "are"} left out`}
          </p>
        </div>
      )}
      {snap.elements.length > 0 && (
        <div className="deck-stats-block">
          <h5>Elements</h5>
          <ul className="plain-list" aria-label="Element spread">
            {stats.elements.map((x) => (
              <SpreadRow key={x.id} name={x.name} copies={x.copies} of={stats.copies} color={x.color} />
            ))}
            {stats.noElement > 0 && <SpreadRow name="No element" copies={stats.noElement} of={stats.copies} color="var(--muted)" />}
          </ul>
          {stats.elements.length > 1 && <p className="muted small">A card with several elements counts for each of them.</p>}
        </div>
      )}
      {stats.types.length > 1 && (
        <div className="deck-stats-block">
          <h5>Card types</h5>
          <ul className="plain-list" aria-label="Card type spread">
            {stats.types.map((t) => (
              <SpreadRow key={t.id} name={t.name} copies={t.copies} of={stats.copies} color="var(--accent)" />
            ))}
          </ul>
        </div>
      )}
    </details>
  );
}
