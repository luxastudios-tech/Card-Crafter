// A full-screen carousel of the game's packs: spin through them with the
// arrows, the keyboard or the mouse wheel, and open the one in front.
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { CardPack } from "../api/types";
import { PackArt } from "./PackArt";

export function PackCarousel({
  packs,
  imageUrl,
  canOpen,
  actions,
  balances,
  onClose,
  style,
}: {
  packs: CardPack[];
  imageUrl: (p: CardPack) => string | null;
  /** Whether the player can open this pack now (with points, money, or freely). */
  canOpen: (p: CardPack) => boolean;
  /** The buttons under the pack in front. */
  actions: (p: CardPack) => ReactNode;
  balances?: ReactNode;
  onClose: () => void;
  /** The scene's colors. */
  style?: CSSProperties;
}) {
  const [onlyOpenable, setOnlyOpenable] = useState(packs.some(canOpen));
  const shown = onlyOpenable ? packs.filter(canOpen) : packs;
  const [index, setIndex] = useState(0);
  const at = shown.length ? ((index % shown.length) + shown.length) % shown.length : 0;
  const spin = (by: number) => setIndex((i) => i + by);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    box.current?.focus();
  }, []);
  // A wheel turn moves one pack, however far the wheel spins.
  const wheelAt = useRef(0);
  const current = shown[at];
  return (
    <div
      ref={box}
      className="pack-overlay pack-carousel"
      style={style}
      role="dialog"
      aria-label="Choose a pack"
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") spin(-1);
        else if (e.key === "ArrowRight") spin(1);
        else if (e.key === "Escape") onClose();
        else return;
        e.preventDefault();
      }}
      onWheel={(e) => {
        const now = Date.now();
        if (now - wheelAt.current < 250 || Math.abs(e.deltaY) + Math.abs(e.deltaX) < 4) return;
        wheelAt.current = now;
        spin((e.deltaY || e.deltaX) > 0 ? 1 : -1);
      }}
    >
      <div className="pack-carousel-top">
        {balances}
        <label className="check">
          <input type="checkbox" checked={onlyOpenable} onChange={(e) => setOnlyOpenable(e.target.checked)} />
          Only packs I can open now
        </label>
        <button type="button" onClick={onClose}>
          Close
        </button>
      </div>
      {shown.length === 0 ? (
        <p className="muted">{onlyOpenable ? "You can't open any pack right now. Play matches to earn more, or show every pack." : "This game has no packs."}</p>
      ) : (
        <>
          <div className="pack-carousel-ring" aria-live="polite">
            {shown.map((p, i) => {
              // Where this pack sits from the front one: -2 .. 2 shown.
              let d = i - at;
              if (d > shown.length / 2) d -= shown.length;
              if (d < -shown.length / 2) d += shown.length;
              if (Math.abs(d) > 2) return null;
              return (
                <button
                  key={p.id}
                  type="button"
                  className={`pack-carousel-item${d === 0 ? " front" : ""}${canOpen(p) ? "" : " unavailable"}`}
                  style={{ "--offset": d } as CSSProperties}
                  aria-label={d === 0 ? `${p.name} (in front)` : `Show ${p.name}`}
                  aria-current={d === 0 ? "true" : undefined}
                  tabIndex={d === 0 ? -1 : 0}
                  onClick={() => d !== 0 && spin(d)}
                >
                  <PackArt look={p.look} name={p.name} imageUrl={imageUrl(p)} width={220} />
                </button>
              );
            })}
          </div>
          <div className="row pack-carousel-nav">
            <button type="button" aria-label="Previous pack" disabled={shown.length < 2} onClick={() => spin(-1)}>
              ‹
            </button>
            <span className="small">
              {at + 1} of {shown.length}
            </span>
            <button type="button" aria-label="Next pack" disabled={shown.length < 2} onClick={() => spin(1)}>
              ›
            </button>
          </div>
          {current && (
            <div className="stack tight pack-carousel-front" aria-label="Pack in front">
              <h2>{current.name}</h2>
              {current.description && <p className="muted small">{current.description}</p>}
              <span className="muted small">
                {current.cardsPerPack} card{current.cardsPerPack === 1 ? "" : "s"} per pack
              </span>
              <div className="row wrap pack-carousel-actions">{actions(current)}</div>
            </div>
          )}
        </>
      )}
    </div>
  );
}
