// Opening a pack: drag across the tear line, then flip the cards over.
// The studio uses it to preview a pack; the Player uses it to open one for real.
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { CardPack } from "../api/types";
import { PackArt } from "./PackArt";

export interface PulledCardView {
  cardId: string;
  /** The player could not use this card before. */
  isNew?: boolean;
}

/** How far across (0 to 1) the drag must go to tear the pack open. */
const TEAR_AT = 0.7;
/** The tear line, as a share of the pack's height from the top. */
const CUT = 0.15;

type Stage = "sealed" | "tearing" | "opening" | "reveal";

export function PackOpener({
  pack,
  imageUrl,
  width = 240,
  open,
  renderCard,
  cardWidth = 150,
  onDone,
  onAgain,
  againLabel = "Open another",
}: {
  pack: CardPack;
  imageUrl?: string | null;
  width?: number;
  /** Pull the pack's cards; called once the pack is torn open. */
  open: () => Promise<PulledCardView[]>;
  renderCard: (cardId: string) => ReactNode;
  cardWidth?: number;
  onDone: () => void;
  onAgain?: () => void;
  againLabel?: string;
}) {
  const [stage, setStage] = useState<Stage>("sealed");
  const [progress, setProgress] = useState(0);
  const [cards, setCards] = useState<PulledCardView[] | null>(null);
  const [flipped, setFlipped] = useState<boolean[]>([]);
  const [error, setError] = useState<string | null>(null);
  const drag = useRef<{ startX: number; width: number; pointer: number } | null>(null);
  const pending = useRef<Promise<PulledCardView[]> | null>(null);

  useEffect(() => {
    if (stage !== "opening") return;
    let alive = true;
    const minDelay = new Promise((r) => setTimeout(r, 650));
    void Promise.all([pending.current, minDelay])
      .then(([got]) => {
        if (!alive) return;
        setCards(got ?? []);
        setFlipped((got ?? []).map(() => false));
        setStage("reveal");
      })
      .catch((e: unknown) => {
        if (!alive) return;
        setError(e instanceof Error ? e.message : typeof e === "string" ? e : "The pack could not be opened.");
        setStage("sealed");
        setProgress(0);
      });
    return () => {
      alive = false;
    };
  }, [stage]);

  function tear() {
    if (stage === "opening" || stage === "reveal") return;
    setError(null);
    setProgress(1);
    pending.current = open();
    setStage("opening");
  }

  function onPointerDown(e: React.PointerEvent<HTMLDivElement>) {
    if (stage !== "sealed") return;
    const box = e.currentTarget.getBoundingClientRect();
    drag.current = { startX: e.clientX, width: box.width, pointer: e.pointerId };
    e.currentTarget.setPointerCapture?.(e.pointerId);
    setStage("tearing");
  }
  function onPointerMove(e: React.PointerEvent<HTMLDivElement>) {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    const p = Math.min(1, Math.abs(e.clientX - d.startX) / d.width);
    setProgress(p);
    if (p >= TEAR_AT) {
      drag.current = null;
      tear();
    }
  }
  function onPointerUp() {
    if (!drag.current) return;
    drag.current = null;
    if (stage === "tearing") {
      setStage("sealed");
      setProgress(0);
    }
  }

  if (stage === "reveal" && cards) {
    const all = flipped.every(Boolean);
    return (
      <div className="pack-reveal stack" aria-label="Pack contents">
        {cards.length === 0 && <p className="muted">This pack was empty.</p>}
        <div className="pack-reveal-cards">
          {cards.map((c, i) => (
            <button
              key={i}
              type="button"
              className={`pack-flip ${flipped[i] ? "flipped" : ""}`}
              style={{ width: cardWidth, animationDelay: `${i * 90}ms` } as CSSProperties}
              aria-label={flipped[i] ? `Card ${i + 1}` : `Flip card ${i + 1}`}
              onClick={() => setFlipped(flipped.map((f, j) => (j === i ? true : f)))}
            >
              <span className="pack-flip-inner">
                <span className="pack-flip-back" style={{ "--pack-c1": pack.look.color, "--pack-c2": pack.look.color2, color: pack.look.textColor } as CSSProperties}>
                  <span>{pack.name}</span>
                </span>
                <span className="pack-flip-front">
                  {flipped[i] && renderCard(c.cardId)}
                  {flipped[i] && c.isNew && <span className="pack-new">New!</span>}
                </span>
              </span>
            </button>
          ))}
        </div>
        <div className="row" style={{ justifyContent: "center" }}>
          {!all && (
            <button type="button" onClick={() => setFlipped(flipped.map(() => true))}>
              Reveal all
            </button>
          )}
          {all && onAgain && (
            <button type="button" className="primary" onClick={onAgain}>
              {againLabel}
            </button>
          )}
          <button type="button" className={all && !onAgain ? "primary" : ""} onClick={onDone}>
            Done
          </button>
        </div>
      </div>
    );
  }

  const height = width / 0.62;
  const lift = stage === "opening" ? 1 : progress;
  return (
    <div className="pack-opener stack" style={{ alignItems: "center" }}>
      <div
        className={`pack-stage ${stage}`}
        style={{ width, height, "--cut": `${CUT * 100}%`, "--tear": `${Math.round(progress * 100)}%` } as CSSProperties}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        aria-label="Drag across the top of the pack to open it"
      >
        <div className="pack-piece pack-top" style={{ transform: stage === "opening" ? undefined : `translateY(${-lift * 8}px) rotate(${-lift * 6}deg)` }}>
          <PackArt look={pack.look} name={pack.name} imageUrl={imageUrl} width={width} />
        </div>
        <div className="pack-piece pack-bottom">
          <PackArt look={pack.look} name={pack.name} imageUrl={imageUrl} width={width} />
        </div>
        <div className="pack-tear-line" aria-hidden>
          <div className="pack-tear-done" />
        </div>
        {stage === "sealed" && <div className="pack-tear-hint" aria-hidden>Drag across to tear ⟶</div>}
      </div>
      {error && <p className="danger-text small">{error}</p>}
      <div className="row">
        <button type="button" disabled={stage === "opening"} onClick={tear}>
          Tear open
        </button>
        <button type="button" disabled={stage === "opening"} onClick={onDone}>
          Cancel
        </button>
      </div>
    </div>
  );
}
