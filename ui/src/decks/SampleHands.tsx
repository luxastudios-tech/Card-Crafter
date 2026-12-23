// "Sample hands": deal opening hands from the open deck, take mulligans, draw
// on turn by turn, and see how likely a card is by each turn.
import { useMemo, useState } from "react";
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";
import { Modal } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { costOf } from "../routes/DeckStats";
import { chanceOf, deal, dealRules, deckPile, keep, nextTurn, openingHandSize, putOnBottom, seenBy, type Sample } from "./sampleHand";

const TURNS = 8;
const pct = (n: number) => (n > 0 && n < 0.005 ? "<1%" : n < 1 && n > 0.995 ? ">99%" : `${Math.round(n * 100)}%`);

export function SampleHands({ entries, leader, cards, snap, onClose }: { entries: DeckEntry[]; leader?: Card; cards: Map<string, Card>; snap: SetupSnapshot; onClose: () => void }) {
  const rules = useMemo(() => dealRules(snap.rules, leader), [snap, leader]);
  const pile = useMemo(() => deckPile(entries.filter((e) => cards.has(e.cardId)), leader, !!snap.rules.deck.leader?.leaderStats).filter((id) => cards.has(id)), [entries, cards, leader, snap]);
  const [first, setFirst] = useState(true);
  const [s, setS] = useState<Sample>(() => deal(pile, rules, true));
  const again = (f = first) => setS(deal(pile, rules, f));

  const targets = useMemo(() => {
    const count = (test: (c: Card) => boolean) => pile.reduce((n, id) => n + (test(cards.get(id)!) ? 1 : 0), 0);
    const total = (c: Card) => {
      const { has, amounts } = costOf(c, snap.cardTypes.find((t) => t.id === c.cardTypeId));
      return has ? Object.values(amounts).reduce((a, b) => a + b, 0) : null;
    };
    const types = snap.cardTypes.map((t) => ({ id: `type:${t.id}`, label: `Any ${t.name}`, copies: count((c) => c.cardTypeId === t.id) }));
    const costs = [1, 2, 3].map((n) => ({
      id: `cost:${n}`,
      label: `Any card that costs ${n} or less`,
      copies: count((c) => {
        const x = total(c);
        return x !== null && x <= n;
      }),
    }));
    const single = [...new Set(pile)].map((id) => ({ id: `card:${id}`, label: cards.get(id)!.name, copies: count((c) => c.id === id) })).sort((a, b) => a.label.localeCompare(b.label));
    return { groups: [...types, ...costs].filter((x) => x.copies > 0), single };
  }, [pile, cards, snap]);
  const all = [...targets.groups, ...targets.single];
  const [targetId, setTargetId] = useState("");
  const target = all.find((t) => t.id === targetId) ?? all[0];

  const turn = s.turn;
  const canMulligan = !s.kept && s.toBottom === 0 && s.mulligans < rules.mulligans;
  const nextSize = openingHandSize(rules, s.first, s.mulligans + 1);
  return (
    <Modal title="Sample hands" onClose={onClose}>
      <div className="stack sample-hands">
        {pile.length === 0 ? (
          <p className="muted">Add cards to the deck first.</p>
        ) : (
          <>
            <div className="row wrap">
              <div className="segmented" role="group" aria-label="Turn order">
                <button type="button" aria-pressed={first} onClick={() => (setFirst(true), again(true))}>
                  Going first
                </button>
                <button type="button" aria-pressed={!first} onClick={() => (setFirst(false), again(false))}>
                  Going second
                </button>
              </div>
              <button type="button" onClick={() => again()}>
                New hand
              </button>
              {canMulligan && (
                <button type="button" onClick={() => setS(deal(pile, rules, s.first, s.mulligans + 1))}>
                  Mulligan ({nextSize} {nextSize === 1 ? "card" : "cards"})
                </button>
              )}
              {rules.mulligans > 0 && !s.kept && s.toBottom === 0 && (
                <button type="button" onClick={() => setS(keep(s, rules))}>
                  Keep
                </button>
              )}
              <button type="button" className="primary" disabled={(rules.mulligans > 0 && !s.kept) || s.toBottom > 0} onClick={() => setS(nextTurn(s.kept ? s : keep(s, rules), rules))}>
                Next turn
              </button>
            </div>
            <p role="status" className="muted small">
              {s.toBottom > 0
                ? `Pick ${s.toBottom} ${s.toBottom === 1 ? "card" : "cards"} to put on the bottom of the deck.`
                : `${turn === 0 ? "Opening hand" : `Turn ${turn}`}: ${s.hand.length} ${s.hand.length === 1 ? "card" : "cards"}, ${s.deck.length} left in the deck${s.mulligans ? `, after ${s.mulligans} ${s.mulligans === 1 ? "mulligan" : "mulligans"}` : ""}.`}
            </p>
            <ul className="sample-hand" aria-label="Hand">
              {s.hand.map((id, i) => {
                const c = cards.get(id)!;
                const face = <CardFace card={c} snap={snap} fallback={<span className="sample-name">{c.name}</span>} />;
                return (
                  <li key={i} className={i >= s.opening ? "drawn" : undefined} title={i >= s.opening ? `${c.name} (drawn later)` : c.name}>
                    {s.toBottom > 0 ? (
                      <button type="button" aria-label={`Put ${c.name} on the bottom`} onClick={() => setS(putOnBottom(s, i, rules))}>
                        {face}
                      </button>
                    ) : (
                      face
                    )}
                    <span className="sr-only">{c.name}</span>
                  </li>
                );
              })}
            </ul>
            {target && (
              <div className="stack tight">
                <label>
                  Chance to have
                  <select value={target.id} onChange={(e) => setTargetId(e.target.value)}>
                    <optgroup label="Groups">
                      {targets.groups.map((t) => (
                        <option key={t.id} value={t.id}>
                          {t.label} ({t.copies})
                        </option>
                      ))}
                    </optgroup>
                    <optgroup label="Cards">
                      {targets.single.map((t) => (
                        <option key={t.id} value={t.id}>
                          {t.label} ({t.copies})
                        </option>
                      ))}
                    </optgroup>
                  </select>
                </label>
                <div className="scroll-x">
                  <table className="table compact odds" aria-label="Odds by turn">
                    <thead>
                      <tr>
                        <th>By turn</th>
                        <th>Opening</th>
                        {Array.from({ length: TURNS }, (_, i) => (
                          <th key={i}>{i + 1}</th>
                        ))}
                      </tr>
                    </thead>
                    <tbody>
                      {[true, false].map((f) => (
                        <tr key={String(f)}>
                          <td>{f ? "Going first" : "Going second"}</td>
                          {Array.from({ length: TURNS + 1 }, (_, t) => (
                            <td key={t}>{pct(chanceOf(pile.length, target.copies, seenBy(t, f, rules)))}</td>
                          ))}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
                <p className="muted small">At least one of {target.copies} in {pile.length} cards, without mulligans or cards that draw more.</p>
              </div>
            )}
          </>
        )}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Close
          </button>
        </div>
      </div>
    </Modal>
  );
}
