// "Finish my deck": cards that would fill the open deck's gaps, up to a legal
// size. The core suggests them (decks::finish); nothing is added until asked.
import { useEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../api/client";
import type { Card, DeckEntry, DeckKind, DeckReport, SetupSnapshot } from "../api/types";
import type { CardHoverHandlers } from "../cards/CardHover";
import { Modal, Notice } from "../components/ui";

export interface FinishRequest {
  cards: DeckEntry[];
  leaderId: string | null;
  kind: DeckKind;
  formatId: string | null;
  /** Cards the finished deck should have; null: the smallest legal size. */
  target: number | null;
  exclude: string[];
  deckId: string | null;
}
export interface FinishPlan {
  adds: { cardId: string; count: number; reasons: string[] }[];
  sizeBefore: number;
  target: number;
  /** The deck with every suggestion added. */
  after: DeckReport;
  /** Other decks the shape was learned from (0: from the cards themselves). */
  learnedFromDecks: number;
}

/** Put cards into a deck: copies of a card already there are added to it. */
export function addCards(deck: DeckEntry[], adds: DeckEntry[]): DeckEntry[] {
  const next = deck.map((e) => ({ ...e }));
  for (const a of adds) {
    if (a.count <= 0) continue;
    const have = next.find((e) => e.cardId === a.cardId);
    if (have) have.count = Math.min(99, have.count + a.count);
    else next.push({ cardId: a.cardId, count: Math.min(99, a.count) });
  }
  return next;
}

const cardsWord = (n: number) => `${n} ${n === 1 ? "card" : "cards"}`;

export function FinishDeckDialog({
  deck,
  cards,
  snap,
  suggest,
  hover,
  onAdd,
  onClose,
}: {
  deck: Pick<FinishRequest, "cards" | "leaderId" | "kind" | "formatId" | "deckId">;
  cards: Map<string, Card>;
  /** The game as the deck's format plays it. */
  snap: SetupSnapshot;
  suggest: (r: FinishRequest) => Promise<FinishPlan>;
  hover?: (card: Card | undefined) => CardHoverHandlers;
  onAdd: (cards: DeckEntry[], message: string) => void;
  onClose: () => void;
}) {
  const [target, setTarget] = useState("");
  const [exclude, setExclude] = useState<string[]>([]);
  const [plan, setPlan] = useState<FinishPlan | null>(null);
  const [counts, setCounts] = useState<Record<string, number>>({});
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(true);
  const asked = useRef(0);

  const ask = async (size: string, without: string[]) => {
    const id = ++asked.current;
    setBusy(true);
    setError(null);
    try {
      const n = Number(size);
      const p = await suggest({ ...deck, target: size.trim() && Number.isFinite(n) ? Math.max(0, Math.min(999, Math.round(n))) : null, exclude: without });
      // A slower answer to an earlier question is not the one asked for.
      if (id !== asked.current) return;
      setPlan(p);
      setCounts(Object.fromEntries(p.adds.map((a) => [a.cardId, a.count])));
    } catch (e) {
      if (id === asked.current) setError(errorMessage(e));
    } finally {
      if (id === asked.current) setBusy(false);
    }
  };
  useEffect(() => {
    void ask("", []);
  }, []);

  const groups = useMemo(
    () =>
      snap.cardTypes
        .map((t) => ({ type: t, adds: (plan?.adds ?? []).filter((a) => cards.get(a.cardId)?.cardTypeId === t.id) }))
        .filter((g) => g.adds.length > 0),
    [plan, cards, snap],
  );
  const chosen = (plan?.adds ?? []).map((a) => ({ cardId: a.cardId, count: counts[a.cardId] ?? 0 })).filter((a) => a.count > 0);
  const total = chosen.reduce((n, a) => n + a.count, 0);
  const untouched = !!plan && plan.adds.every((a) => counts[a.cardId] === a.count);
  const skip = (id: string) => {
    const next = [...exclude, id];
    setExclude(next);
    void ask(target, next);
  };

  return (
    <Modal title="Finish my deck" onClose={onClose}>
      <div className="stack finish-deck" aria-busy={busy}>
        {error && <Notice kind="error">{error}</Notice>}
        <div className="row wrap">
          <label>
            Cards in the finished deck
            <input
              type="number"
              min={0}
              max={999}
              value={target}
              placeholder={plan ? String(plan.target) : ""}
              onChange={(e) => {
                setTarget(e.target.value);
                void ask(e.target.value, exclude);
              }}
            />
          </label>
          {exclude.length > 0 && (
            <button
              type="button"
              className="link"
              onClick={() => {
                setExclude([]);
                void ask(target, []);
              }}
            >
              Allow the {exclude.length === 1 ? "skipped card" : `${exclude.length} skipped cards`} again
            </button>
          )}
        </div>
        {!plan ? (
          !error && <p className="muted">Looking through the cards…</p>
        ) : plan.adds.length === 0 ? (
          <p role="status">
            {plan.sizeBefore >= plan.target
              ? plan.after.valid
                ? `The deck has ${cardsWord(plan.sizeBefore)} and follows the rules. Type a larger size above to get suggestions.`
                : "The deck has enough cards, but it breaks a rule that more cards can't fix."
              : "No card of this game fits into the deck without breaking a rule."}
          </p>
        ) : (
          <>
            <p className="muted small">
              {plan.learnedFromDecks > 0
                ? `Shaped like ${plan.learnedFromDecks === 1 ? "your other valid deck" : `your ${plan.learnedFromDecks} other valid decks`} for card types and costs.`
                : "Shaped after the mix of card types and costs in your cards. Once you have other valid decks, those are the example."}
            </p>
            <div className="finish-list">
              {groups.map((g) => (
                <div key={g.type.id}>
                  <h4>{g.type.name}</h4>
                  <ul className="deck-cards">
                    {g.adds.map((a) => {
                      const c = cards.get(a.cardId)!;
                      const n = counts[a.cardId] ?? 0;
                      return (
                        <li key={a.cardId} className="row" {...hover?.(c)}>
                          <span className="grow">
                            <strong>{c.name}</strong>
                            <br />
                            <span className="muted small">{a.reasons.join(" · ")}</span>
                          </span>
                          <button type="button" aria-label={`One ${c.name} less`} disabled={n === 0} onClick={() => setCounts({ ...counts, [a.cardId]: n - 1 })}>
                            −
                          </button>
                          <span className="bench-count" aria-label={`${c.name} to add`}>
                            {n}
                          </span>
                          <button type="button" aria-label={`One ${c.name} more`} disabled={n >= a.count} onClick={() => setCounts({ ...counts, [a.cardId]: n + 1 })}>
                            +
                          </button>
                          <button type="button" className="link small" aria-label={`Suggest something else for ${c.name}`} title="Leave this card out and suggest others" onClick={() => skip(a.cardId)}>
                            Swap
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              ))}
            </div>
            {untouched && (
              <p role="status" className="small">
                The deck will have <strong>{cardsWord(plan.after.size)}</strong>
                {plan.after.valid ? " and follow the rules." : "."}
              </p>
            )}
            {untouched && !plan.after.valid && (
              <ul className="plain-list small">
                {plan.after.problems.map((p, i) => (
                  <li key={i} className="danger-text">
                    {p.message}
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
        <div className="actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="primary" disabled={busy || total === 0} onClick={() => onAdd(addCards(deck.cards, chosen), `Added ${cardsWord(total)}. Save the deck to keep ${total === 1 ? "it" : "them"}.`)}>
            {total === 0 ? "Add cards" : `Add ${cardsWord(total)}`}
          </button>
        </div>
      </div>
    </Modal>
  );
}
