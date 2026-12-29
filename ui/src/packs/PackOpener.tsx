// Opening packs: drag across the tear line, then flip the cards over.
// The studio uses it to preview a pack; the Player uses it to open packs for
// real. Several packs of the same kind open together (they tear as a stack).
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { errorMessage } from "../api/client";
import type { PackLook } from "../api/types";
import { animationsEnabled } from "../vfx/useTableVisuals";
import type { RarityLook } from "./model";
import { StyledBack, useStyled } from "../hub/Styled";
import { PackArt } from "./PackArt";
import type { CardVersion, FoilKind } from "../api/types";

export interface PulledCardView {
  cardId: string;
  /** The player could not use this card before. */
  isNew?: boolean;
  /** The foil kind this copy came out as. */
  foil?: FoilKind | null;
  /** The version of the card this copy is. */
  version?: CardVersion | null;
}

/** How far across (0 to 1) the drag must go to tear the pack open. */
const TEAR_AT = 0.7;
/** The tear line, as a share of the pack's height from the top. */
const CUT = 0.15;

type Stage = "sealed" | "tearing" | "opening" | "reveal";

interface Spark {
  id: number;
  x: number;
  dx: number;
  dy: number;
}

function reducedMotion(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function PackOpener({
  pack,
  imageUrl,
  count = 1,
  width = 240,
  open,
  renderCard,
  rarityOf,
  cardWidth,
  backUrl,
  onDone,
  onAgain,
  againLabel = "Open more",
  onTear,
  thing = "Card",
}: {
  /** Called once when the pack is torn open (its sound). */
  onTear?: () => void;
  pack: { name: string; look: PackLook };
  /** What comes out of it, for screen readers. */
  thing?: string;
  imageUrl?: string | null;
  /** Packs opened together (1 to 5). */
  count?: number;
  width?: number;
  /** Pull the packs' cards, pack by pack; called once the stack is torn open. */
  open: () => Promise<PulledCardView[][]>;
  renderCard: (cardId: string, foil?: FoilKind | null, version?: CardVersion | null) => ReactNode;
  /** The card's rarity look, for glows and big reveals. */
  rarityOf?: (cardId: string, version?: CardVersion | null) => RarityLook | null;
  cardWidth?: number;
  /** The game's card back, on cards not turned over yet. */
  backUrl?: string | null;
  onDone: () => void;
  onAgain?: () => void;
  againLabel?: string;
}) {
  const styled = useStyled();
  const [stage, setStage] = useState<Stage>("sealed");
  const [progress, setProgress] = useState(0);
  const [groups, setGroups] = useState<PulledCardView[][] | null>(null);
  const [flipped, setFlipped] = useState<boolean[]>([]);
  const [sparks, setSparks] = useState<Spark[]>([]);
  const [error, setError] = useState<string | null>(null);
  const drag = useRef<{ startX: number; width: number; pointer: number } | null>(null);
  const pending = useRef<Promise<PulledCardView[][]> | null>(null);
  const lastSpark = useRef(0);
  const sparkId = useRef(0);
  const fx = pack.look.effects !== false && animationsEnabled() && !reducedMotion();

  useEffect(() => {
    if (stage !== "opening") return;
    let alive = true;
    const minDelay = new Promise((r) => setTimeout(r, fx ? 900 : 300));
    void Promise.all([pending.current, minDelay])
      .then(([got]) => {
        if (!alive) return;
        const g = got ?? [];
        setGroups(g);
        setFlipped(g.flat().map(() => false));
        setStage("reveal");
      })
      .catch((e: unknown) => {
        if (!alive) return;
        setError(errorMessage(e));
        setStage("sealed");
        setProgress(0);
      });
    return () => {
      alive = false;
    };
  }, [stage, fx]);

  // Sparks fade away on their own.
  useEffect(() => {
    if (sparks.length === 0) return;
    const t = setTimeout(() => setSparks((s) => s.slice(Math.max(0, s.length - 12))), 650);
    return () => clearTimeout(t);
  }, [sparks]);

  function tear() {
    if (stage === "opening" || stage === "reveal") return;
    setError(null);
    setProgress(1);
    onTear?.();
    pending.current = open();
    setStage("opening");
  }

  function spark(p: number) {
    if (!fx || p - lastSpark.current < 0.04) return;
    lastSpark.current = p;
    const burst = Array.from({ length: 3 }, () => ({
      id: ++sparkId.current,
      x: p,
      dx: (Math.random() - 0.3) * 40,
      dy: -10 - Math.random() * 30,
    }));
    setSparks((s) => [...s.slice(-24), ...burst]);
  }

  function onPointerDown(e: React.PointerEvent<HTMLDivElement>) {
    if (stage !== "sealed" || (e.pointerType === "mouse" && e.button !== 0)) return;
    e.preventDefault();
    const box = e.currentTarget.getBoundingClientRect();
    drag.current = { startX: e.clientX, width: box.width, pointer: e.pointerId };
    lastSpark.current = 0;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    setStage("tearing");
  }
  function onPointerMove(e: React.PointerEvent<HTMLDivElement>) {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    const p = Math.min(1, Math.abs(e.clientX - d.startX) / d.width);
    setProgress(p);
    spark(p);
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

  if (stage === "reveal" && groups) {
    const all = flipped.every(Boolean);
    const total = flipped.length;
    const w = cardWidth ?? (total > 15 ? 100 : total > 8 ? 120 : 150);
    let index = 0;
    return (
      <div className={`pack-reveal stack ${fx ? "fx" : ""}`} aria-label="Pack contents">
        {total === 0 && <p className="muted">{groups.length > 1 ? "These packs were empty." : "This pack was empty."}</p>}
        {groups.map((cards, g) => (
          <div key={g} className="pack-reveal-group" aria-label={groups.length > 1 ? `Pack ${g + 1}` : undefined}>
            {groups.length > 1 && <span className="pack-reveal-label">Pack {g + 1}</span>}
            <div className="pack-reveal-cards">
              {cards.map((c) => {
                const i = index++;
                const r = rarityOf?.(c.cardId, c.version) ?? null;
                const up = flipped[i];
                return (
                  <button
                    key={i}
                    type="button"
                    className={`pack-flip ${up ? "flipped" : ""} ${up && fx && r ? "glow" : ""} ${up && fx && r?.special ? "special" : ""} ${up && (c.foil || c.version) ? "foil-reveal" : ""}`}
                    style={{ width: w, animationDelay: `${(i % 12) * 70}ms`, "--glow": r?.color ?? "#ffffff" } as CSSProperties}
                    aria-label={up ? `${thing} ${i + 1}` : `Flip ${thing.toLowerCase()} ${i + 1}`}
                    onClick={() => setFlipped(flipped.map((f, j) => (j === i ? true : f)))}
                  >
                    {up && fx && r?.special && <span className="pack-rays" aria-hidden />}
                    <span className="pack-flip-inner">
                      <span className="pack-flip-back" style={{ "--pack-c1": pack.look.color, "--pack-c2": pack.look.color2, color: pack.look.textColor } as CSSProperties}>
                        {backUrl ? <img src={backUrl} alt="" draggable={false} /> : styled ? <StyledBack style={styled.style} /> : <span>{pack.name}</span>}
                      </span>
                      <span className="pack-flip-front">
                        {up && renderCard(c.cardId, c.foil, c.version)}
                        {up && c.isNew && <span className="pack-new">New!</span>}
                        {up && (c.version || c.foil) && <span className="pack-foil-label">{[c.version?.name, c.foil?.name].filter(Boolean).join(", ")}!</span>}
                        {up && r?.special && <span className="pack-special">{r.name}!</span>}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        ))}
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
  const behind = Math.max(0, Math.min(4, count - 1));
  return (
    <div className="pack-opener stack" style={{ alignItems: "center" }}>
      <div
        className={`pack-stage ${stage} ${fx ? "fx" : ""}`}
        style={{ width, height, "--cut": `${CUT * 100}%`, "--tear": `${Math.round(progress * 100)}%`, "--shake": `${(stage === "tearing" ? progress : 0) * 1.5}px` } as CSSProperties}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onLostPointerCapture={onPointerUp}
        onDragStart={(e) => e.preventDefault()}
        aria-label={count > 1 ? `Drag across the top of the packs to open all ${count}` : "Drag across the top of the pack to open it"}
      >
        {Array.from({ length: behind }, (_, k) => (
          <div key={k} className="pack-piece pack-behind" style={{ transform: `translate(${(k + 1) * 7}px, ${(k + 1) * -5}px) rotate(${(k + 1) * 2.5}deg)`, zIndex: 0 }} aria-hidden>
            <PackArt look={{ ...pack.look, foil: false }} name={pack.name} imageUrl={imageUrl} width={width} />
          </div>
        ))}
        <div className="pack-piece pack-top" style={{ transform: stage === "opening" ? undefined : `translateY(${-lift * 8}px) rotate(${-lift * 6}deg)` }}>
          <PackArt look={pack.look} name={pack.name} imageUrl={imageUrl} width={width} />
        </div>
        <div className="pack-piece pack-bottom">
          <PackArt look={pack.look} name={pack.name} imageUrl={imageUrl} width={width} />
        </div>
        <div className="pack-tear-line" aria-hidden>
          <div className="pack-tear-done" />
          {sparks.map((s) => (
            <span key={s.id} className="pack-spark" style={{ left: `${s.x * 100}%`, "--dx": `${s.dx}px`, "--dy": `${s.dy}px` } as CSSProperties} />
          ))}
        </div>
        {stage === "opening" && fx && (
          <div className="pack-burst" aria-hidden style={{ "--burst": pack.look.color2 } as CSSProperties}>
            <span className="pack-burst-glow" />
            {Array.from({ length: 14 }, (_, k) => (
              <span key={k} className="pack-burst-bit" style={{ "--a": `${(k * 360) / 14}deg`, animationDelay: `${(k % 3) * 40}ms` } as CSSProperties} />
            ))}
          </div>
        )}
        {count > 1 && stage === "sealed" && <div className="pack-count">× {count}</div>}
        {stage === "sealed" && <div className="pack-tear-hint" aria-hidden>Drag across to tear ⟶</div>}
      </div>
      {error && <p className="danger-text small">{error}</p>}
      <div className="row">
        <button type="button" disabled={stage === "opening"} onClick={tear}>
          {count > 1 ? `Tear open all ${count}` : "Tear open"}
        </button>
        <button type="button" disabled={stage === "opening"} onClick={onDone}>
          Cancel
        </button>
      </div>
    </div>
  );
}
