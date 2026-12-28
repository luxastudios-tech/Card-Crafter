// The secondary deck (a side deck or spell book) built together with a main
// deck, in the studio's Deck Builder and Homebrew Player's.
import type { ReactNode } from "react";
import type { Card, Deck, DeckEntry, DeckReport, Prints, SetupSnapshot } from "../api/types";
import type { CardHoverHandlers } from "../cards/CardHover";
import { DeckBadge } from "./DeckBadge";

/** The secondary deck built together with the open main deck. */
export interface PairDraft {
  id: string | null;
  name: string;
  description: string;
  cards: DeckEntry[];
  /** Which copies are foils or other versions. */
  prints?: Prints;
}
export const toPair = (d: Deck): PairDraft => ({ id: d.id, name: d.name, description: d.description, cards: d.cards, ...(d.prints ? { prints: d.prints } : {}) });
/** The open deck's paired secondary deck, as saved. */
export const savedPairOf = (d: Deck | undefined, decks: Deck[]): PairDraft | null => {
  const s = d?.secondaryId ? decks.find((x) => x.id === d.secondaryId && x.kind === "secondary") : undefined;
  return s ? toPair(s) : null;
};

/** A copy of a player's paired deck, for a copy of its main deck. `prints`: the looks to give it, as for the main deck's copy. */
export const copiedPair = (p: PairDraft | null, prints?: Prints): PairDraft | null => {
  if (!p) return null;
  const { prints: _all, ...rest } = p;
  return { ...rest, id: null, name: `${p.name} (copy)`.slice(0, 60), ...(prints ? { prints } : {}) };
};

/**
 * The paired deck once another leader leads the main deck. Where leaders set
 * the rules of the secondary deck, it was built for the old one: it starts
 * again empty. One that another main deck uses too is left alone, and a new
 * one takes its place.
 */
export function pairForLeader(pair: PairDraft | null, from: string | null, to: string | null, mainId: string | null, decks: Deck[], snap: SetupSnapshot): PairDraft | null {
  if (!pair || !from || from === to || !snap.rules.deck.leader?.leaderStats) return pair;
  const { prints: _gone, ...rest } = pair;
  const shared = !!pair.id && decks.some((d) => d.id !== mainId && d.secondaryId === pair.id);
  return { ...rest, ...(shared ? { id: null, name: `${pair.name} (new)`.slice(0, 60) } : {}), cards: [] };
}

/** The secondary deck (a side deck or spell book) built together with a main deck. */
export function PairSection({
  label,
  mainName,
  pair,
  decks,
  report,
  cardById,
  onPreview,
  hover,
  onChange,
  onCount,
  looks,
}: {
  label: string;
  mainName: string;
  pair: PairDraft | null;
  decks: Deck[];
  report: DeckReport | null;
  cardById: Map<string, Card>;
  onPreview: (id: string) => void;
  hover: (card: Card | undefined) => CardHoverHandlers;
  onChange: (p: PairDraft | null) => void;
  onCount: (id: string, n: number) => void;
  /** The version and foil choice of a card's copies. */
  looks?: (card: Card, count: number) => ReactNode;
}) {
  const choices = decks.filter((d) => d.kind === "secondary");
  const value = pair ? (pair.id ?? "__new") : "";
  return (
    <div className="deck-pair stack" aria-label={`${label} built with this deck`}>
      <h4>{label}</h4>
      <p className="muted small">Build a {label} together with this deck. Picking this deck for a match picks its {label} too.</p>
      <label>
        Paired {label}
        <select
          value={value}
          onChange={(e) => {
            const v = e.target.value;
            if (!v) onChange(null);
            else if (v === "__new") onChange({ id: null, name: `${mainName.trim() || "Deck"} ${label}`.slice(0, 60), description: "", cards: [] });
            else {
              const d = choices.find((x) => x.id === v);
              if (d) onChange(toPair(d));
            }
          }}
        >
          <option value="">None</option>
          <option value="__new">New {label}</option>
          {choices.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
            </option>
          ))}
        </select>
      </label>
      {pair && (
        <>
          <label>
            {label} name
            <input value={pair.name} maxLength={60} onChange={(e) => onChange({ ...pair, name: e.target.value })} />
          </label>
          {report && (
            <p className="small">
              <strong>{report.size} cards</strong> <span className="muted">({report.maxSize !== null ? `${report.minSize}–${report.maxSize}` : `at least ${report.minSize}`} allowed)</span> <DeckBadge report={report} />
            </p>
          )}
          {report && report.problems.length > 0 && (
            <ul className="plain-list small deck-problems">
              {report.problems.map((p, i) => (
                <li key={i} className="danger-text">
                  {p.message}
                </li>
              ))}
            </ul>
          )}
          {pair.cards.length === 0 && <p className="muted small">Add cards with “+ {label}” in the collection.</p>}
          <ul className="deck-cards">
            {pair.cards.map((e) => {
              const c = cardById.get(e.cardId);
              return (
                <li key={e.cardId} className="row" {...hover(c)}>
                  {c ? (
                    <button type="button" className="link grow" onClick={() => onPreview(c.id)}>
                      {c.name}
                    </button>
                  ) : (
                    <span className="grow muted">A deleted card</span>
                  )}
                  <button type="button" aria-label={`Remove one ${c?.name ?? "card"} from the ${label}`} onClick={() => onCount(e.cardId, e.count - 1)}>
                    −
                  </button>
                  <span className="bench-count" aria-label={`${c?.name ?? "card"} copies in the ${label}`}>
                    {e.count}
                  </span>
                  <button type="button" aria-label={`Add one ${c?.name ?? "card"} to the ${label}`} onClick={() => onCount(e.cardId, e.count + 1)}>
                    +
                  </button>
                  {c && looks?.(c, e.count)}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
