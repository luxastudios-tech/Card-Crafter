// The player's collection as binders on a shelf: pick a set, then flip
// through its pages. Missing cards leave an empty pocket.
import { useEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { assetUrl } from "../api/client";
import type { BinderOptions, Card, CardOwnership, SetupSnapshot } from "../api/types";
import { motionOn } from "../frontend/motion";
import { CardFace } from "../render/CardFace";
import { applyStyle } from "../render/gameStyle";
import { printLook } from "../render/versions";
import { DEFAULT_BINDER, binders, filled, pagesOf, type BinderSet, type Pocket } from "./binder";

/** As long as `binder-turn` in binder.css. */
const TURN_MS = 650;

export interface BinderViewProps {
  snap: SetupSnapshot;
  cards: Card[];
  ownership: CardOwnership[] | null;
  options: Partial<BinderOptions>;
  showCounts?: boolean;
  /** A pocket was clicked; an empty one gives no print. */
  onOpen: (card: Card, print: string | null) => void;
}

export function BinderView({ snap, cards, ownership, options: given, showCounts = true, onOpen }: BinderViewProps) {
  const options = useMemo<BinderOptions>(() => applyStyle({ ...DEFAULT_BINDER, ...given }, snap.rules.style), [given, snap.rules.style]);
  const sets = useMemo(() => binders(snap, cards, ownership, options), [snap, cards, ownership, options]);
  const [open, setOpen] = useState<string | null>(null);
  const set = sets.find((s) => s.id === open) ?? (sets.length === 1 ? sets[0] : undefined);
  const cover = (s: BinderSet) =>
    ({
      // Pages as high as their pockets need, for cards of the usual shape.
      "--ratio": ((options.columns * 5.3) / (options.rows * 7.35 + 1)).toFixed(3),
      "--cover": options.coverColor ?? s.color ?? "#5b3a29",
      ...(options.coverAssetId ? { "--cover-art": `url("${assetUrl(options.coverAssetId)}")` } : {}),
      ...(options.pageColor ? { "--page": options.pageColor } : {}),
    }) as CSSProperties;
  if (sets.length === 0) return <p className="muted">This game has no cards yet.</p>;
  if (set) return <Book key={set.id} set={set} style={cover(set)} snap={snap} options={options} showCounts={showCounts && !!ownership} onOpen={onOpen} onClose={sets.length > 1 ? () => setOpen(null) : undefined} />;
  return (
    <ul className="binder-shelf" aria-label="Binders">
      {sets.map((s) => {
        const have = filled(s);
        const done = have === s.pockets.length;
        return (
          <li key={s.id}>
            <button type="button" className={`binder-cover${done && ownership ? " done" : ""}`} style={cover(s)} onClick={() => setOpen(s.id)} aria-label={`Open ${s.name}, ${have} of ${s.pockets.length}`}>
              {s.iconAssetId ? <img src={assetUrl(s.iconAssetId)} alt="" /> : <span className="binder-code">{s.code || s.name.slice(0, 1)}</span>}
              <strong>{s.name}</strong>
              {ownership && (
                <span className="binder-count">
                  {done ? "Complete" : `${have} of ${s.pockets.length}`}
                  <span className="binder-bar" aria-hidden>
                    <span style={{ width: `${(have / s.pockets.length) * 100}%` }} />
                  </span>
                </span>
              )}
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function Book({ set, style, snap, options, showCounts, onOpen, onClose }: { set: BinderSet; style: CSSProperties; snap: SetupSnapshot; options: BinderOptions; showCounts: boolean; onOpen: BinderViewProps["onOpen"]; onClose?: () => void }) {
  const pages = useMemo(() => pagesOf(set, options), [set, options]);
  const spreads = Math.max(1, Math.ceil(pages.length / 2));
  const [wanted, setAt] = useState(0);
  const at = Math.min(wanted, spreads - 1);
  /** The spread a page is being turned to. */
  const [to, setTo] = useState<number | null>(null);
  const from = useRef<number | null>(null);
  const swiped = useRef(false);
  useEffect(() => {
    if (to === null) return;
    const t = setTimeout(() => {
      setAt(to);
      setTo(null);
    }, TURN_MS);
    return () => clearTimeout(t);
  }, [to]);
  const turn = (n: number) => {
    if (to !== null || n === at || n < 0 || n >= spreads) return;
    if (motionOn()) setTo(n);
    else setAt(n);
  };
  const keys = (e: KeyboardEvent) => {
    const n = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: spreads - 1 }[e.key];
    if (n === undefined || (e.target as HTMLElement).tagName === "INPUT") return;
    e.preventDefault();
    turn(n);
  };
  const page = (i: number, side: "left" | "right") => <Page pockets={pages[i]} n={i + 1} side={side} snap={snap} options={options} showCounts={showCounts} total={set.pockets.length} onOpen={onOpen} />;
  const on = to !== null && to > at;
  const left = to !== null && !on ? to : at;
  const right = to !== null && on ? to : at;
  const have = filled(set);
  const last = Math.min(pages.length, at * 2 + 2);
  return (
    <section className="binder stack" style={style} aria-label={set.name} onKeyDown={keys}>
      <div className="row wrap binder-head">
        {onClose && (
          <button type="button" className="small" onClick={onClose}>
            ← Binders
          </button>
        )}
        <strong>{set.name}</strong>
        {showCounts && (
          <span>
            {have} of {set.pockets.length}
          </span>
        )}
        <span className="spacer" />
        <button type="button" className="small" aria-label="Pages before" disabled={at === 0 || to !== null} onClick={() => turn(at - 1)}>
          ◀
        </button>
        <span aria-live="polite" className="small">
          {at * 2 + 1 === last ? `Page ${last}` : `Pages ${at * 2 + 1} and ${last}`} of {pages.length}
        </span>
        <button type="button" className="small" aria-label="Pages after" disabled={at >= spreads - 1 || to !== null} onClick={() => turn(at + 1)}>
          ▶
        </button>
        {spreads > 2 && <input type="range" aria-label="Go to pages" min={0} max={spreads - 1} value={to ?? at} onChange={(e) => turn(Number(e.target.value))} />}
      </div>
      <div
        className="binder-book"
        onPointerDown={(e) => {
          from.current = e.clientX;
          swiped.current = false;
        }}
        onPointerUp={(e) => {
          const moved = from.current === null ? 0 : e.clientX - from.current;
          from.current = null;
          swiped.current = Math.abs(moved) > 60;
          if (swiped.current) turn(moved < 0 ? at + 1 : at - 1);
        }}
        onClickCapture={(e) => {
          // A swipe that ends on a card is not a click on it.
          if (swiped.current) e.stopPropagation();
          swiped.current = false;
        }}
      >
        {page(left * 2, "left")}
        {page(right * 2 + 1, "right")}
        {to !== null && (
          <div
            className={`binder-leaf ${on ? "on" : "back"}`}
            aria-hidden
            inert
          >
            <div className="binder-front">{page((on ? at : to) * 2 + 1, "right")}</div>
            <div className="binder-rear">{page((on ? to : at) * 2, "left")}</div>
          </div>
        )}
        <span className="binder-rings" aria-hidden />
      </div>
    </section>
  );
}

function Page({ pockets, n, side, snap, options, showCounts, total, onOpen }: { pockets: Pocket[] | undefined; n: number; side: "left" | "right"; snap: SetupSnapshot; options: BinderOptions; showCounts: boolean; total: number; onOpen: BinderViewProps["onOpen"] }) {
  const foils = snap.rules.packs?.foils ?? [];
  const digits = String(total).length;
  return (
    <div className={`binder-page ${side}`}>
      {pockets && (
        <ul style={{ gridTemplateColumns: `repeat(${options.columns}, minmax(0, 1fr))`, gridTemplateRows: `repeat(${options.rows}, minmax(0, 1fr))` }} aria-label={`Page ${n}`}>
          {pockets.map((p) => {
            const name = p.version ? `${p.card.name}, ${p.version.name}` : p.card.name;
            const number = String(p.n).padStart(digits, "0");
            return (
              <li key={p.n} className={p.owned ? "pocket" : "pocket empty"}>
                {p.owned ? (
                  <button type="button" aria-label={name} onClick={() => onOpen(p.card, p.print)}>
                    <CardFace {...printLook(p.card, p.print || null, foils)} snap={snap} />
                    {showCounts && (p.copies ?? 0) > 1 && <span className="badge">×{p.copies}</span>}
                  </button>
                ) : (
                  <button type="button" aria-label={options.names ? `${name} (missing)` : `Number ${number} (missing)`} disabled={!options.names} onClick={() => onOpen(p.card, null)}>
                    <b>{number}</b>
                    {options.names && <span>{name}</span>}
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {pockets && <small>{n}</small>}
    </div>
  );
}
