// Opening a deck bought in the shop: the box opens, its cards fan out face
// down, then turn over one by one (click to turn them all at once).
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";

export interface DeckCardView {
  cardId: string;
  isNew: boolean;
}

export function DeckOpener({ name, cover, cards, renderCard, cardBack, onDone, style }: { /** The scene's colors. */ style?: CSSProperties; name: string; cover: ReactNode; cards: DeckCardView[]; renderCard: (cardId: string) => ReactNode; cardBack?: ReactNode; onDone: () => void }) {
  const reduced = typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  // 0: closed box; 1: open, cards face down; then cards turned so far.
  const [stage, setStage] = useState<"box" | "fan">(reduced ? "fan" : "box");
  const [turned, setTurned] = useState(reduced ? cards.length : 0);
  useEffect(() => {
    if (stage !== "fan" || turned >= cards.length) return;
    const t = window.setTimeout(() => setTurned((n) => n + 1), turned === 0 ? 500 : 140);
    return () => window.clearTimeout(t);
  }, [stage, turned, cards.length]);
  const done = stage === "fan" && turned >= cards.length;
  const fresh = cards.filter((c) => c.isNew).length;
  return (
    <div className="pack-overlay deck-opener" style={style} role="dialog" aria-label={`Opening ${name}`}>
      <h2>{name}</h2>
      {stage === "box" ? (
        <button type="button" className="deck-box" aria-label="Open the deck box" onClick={() => setStage("fan")}>
          <span className="deck-box-lid" aria-hidden />
          <span className="deck-box-front">{cover}</span>
        </button>
      ) : (
        <ul className="plain-list deck-fan" aria-label="Deck contents" onClick={() => setTurned(cards.length)}>
          {cards.map((c, i) => (
            <li key={c.cardId} className={`deck-fan-card${i < turned ? " turned" : ""}`} style={{ animationDelay: `${Math.min(i, 30) * 25}ms` }}>
              <div className="deck-fan-inner">
                <div className="deck-fan-back" aria-hidden>
                  {cardBack}
                </div>
                <div className="deck-fan-face">
                  {i < turned && renderCard(c.cardId)}
                  {i < turned && c.isNew && <span className="badge good">New</span>}
                </div>
              </div>
            </li>
          ))}
        </ul>
      )}
      {stage === "box" ? (
        <p className="muted">Click the box to open it.</p>
      ) : (
        <p className="muted" aria-live="polite">
          {done ? `${cards.length} different card${cards.length === 1 ? "" : "s"}${fresh ? `, ${fresh} new to you` : ""}. The deck is now in your decks.` : "Click to turn every card over."}
        </p>
      )}
      <button type="button" className="primary" disabled={!done} onClick={onDone}>
        Done
      </button>
    </div>
  );
}
