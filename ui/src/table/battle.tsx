// Battle screen extras drawn by the table renderer: enlarging a card the
// pointer rests on, the curved "held in a hand" arrangement, element icons
// on cards, and the creator's look for resource and element amounts. All of
// it is presentation: nothing here changes what a player may see or do.
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { assetUrl } from "../api/client";
import type { AmountLook, Card, FoilKind, HoverZoom, SetupSnapshot, TableLayout } from "../api/types";
import { CardFace } from "../render/CardFace";
import { elementIds, templateForCard } from "../render/resolve";

// ------------------------------------------------------------ hand arrangement

/** Default spread of a hand, in degrees from the first card to the last. */
export const DEFAULT_SPREAD = 30;

/**
 * Where card `i` of `n` sits in a hand held like a real one: its tilt, how
 * far it drops along the curve (percent of its own height) and how much it
 * tucks under its neighbour (fraction of a card's width).
 */
export function handSlot(i: number, n: number, spread = DEFAULT_SPREAD): { rotate: number; drop: number; overlap: number } {
  if (n <= 1) return { rotate: 0, drop: 0, overlap: 0 };
  // Small hands don't spread wider than a real hand would.
  const step = Math.min(spread / (n - 1), 14);
  const rotate = (i - (n - 1) / 2) * step;
  const rad = (Math.abs(rotate) * Math.PI) / 180;
  // Cards sit on a circle about four cards tall.
  const drop = (1 - Math.cos(rad)) * 400;
  const overlap = Math.min(0.75, 0.42 + Math.max(0, n - 6) * 0.03);
  return { rotate: round(rotate), drop: round(drop), overlap: round(overlap) };
}

const round = (v: number) => Math.round(v * 100) / 100;

/** Inline style for a hand slot (read by `.table-cards.hand` in the stylesheet). */
export function handSlotStyle(i: number, n: number, spread: number | undefined): CSSProperties {
  const s = handSlot(i, n, spread ?? DEFAULT_SPREAD);
  return { ["--rot" as string]: `${s.rotate}deg`, ["--drop" as string]: `${s.drop}%`, ["--overlap" as string]: s.overlap, zIndex: i + 1 };
}

// ------------------------------------------------------------ enlarge on hover

type Rect = { left: number; top: number; width: number; height: number };

/** How cards are enlarged when the game's rules say nothing: every face-up card, after half a second. */
export const DEFAULT_HOVER_ZOOM: HoverZoom = { delay: 0.5, size: 55, allZones: true };

const HOVER_ZOOM_KEY = "table-hover-zoom";

/** The viewer's own switch for enlarge on hover, kept on this device. On unless turned off. */
export function hoverZoomEnabled(): boolean {
  try {
    return localStorage.getItem(HOVER_ZOOM_KEY) !== "off";
  } catch {
    return true;
  }
}

export function setHoverZoomEnabled(on: boolean) {
  try {
    localStorage.setItem(HOVER_ZOOM_KEY, on ? "on" : "off");
  } catch {
    /* storage unavailable: the choice lasts for this screen only */
  }
}

/** The enlarge-on-hover settings in effect: the game's, else the defaults; none when the viewer turned it off. */
export function effectiveHoverZoom(layout: TableLayout | undefined, on: boolean): HoverZoom | undefined {
  if (!on) return undefined;
  return layout?.hoverZoom ?? DEFAULT_HOVER_ZOOM;
}

/**
 * Enlarge-on-hover state for one card. `enter` starts the delay; the card is
 * shown enlarged once it passes, until the pointer leaves or presses.
 */
export function useHoverZoom(zoom: HoverZoom | undefined, eligible: boolean) {
  const [rect, setRect] = useState<Rect | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const clear = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
  };
  useEffect(() => clear, []);
  useEffect(() => {
    if (!eligible) setRect(null);
  }, [eligible]);
  const on = !!zoom && eligible;
  return {
    rect: on ? rect : null,
    enter: (el: HTMLElement) => {
      if (!on) return;
      clear();
      const show = () => {
        const r = el.getBoundingClientRect();
        setRect({ left: r.left, top: r.top, width: r.width, height: r.height });
      };
      const ms = Math.max(0, zoom!.delay) * 1000;
      if (ms === 0) show();
      else timer.current = setTimeout(show, ms);
    },
    leave: () => {
      clear();
      setRect(null);
    },
  };
}

/**
 * Where the enlarged card goes: above the card, else below, else beside it;
 * always inside the window. `prefer: "side"` (rows of a list) tries beside
 * it first, right then left, so the rows above and below stay in view.
 */
export function zoomPlacement(card: Rect, w: number, h: number, view: { width: number; height: number }, gap = 12, prefer: "above" | "side" = "above"): { left: number; top: number } {
  const m = 8;
  const clampX = (x: number) => Math.min(Math.max(m, x), Math.max(m, view.width - w - m));
  const clampY = (y: number) => Math.min(Math.max(m, y), Math.max(m, view.height - h - m));
  const cx = card.left + card.width / 2;
  if (prefer === "side") {
    const cy = clampY(card.top + card.height / 2 - h / 2);
    if (card.left + card.width + gap + w <= view.width - m) return { left: card.left + card.width + gap, top: cy };
    if (card.left - gap - w >= m) return { left: card.left - gap - w, top: cy };
  }
  if (card.top - gap - h >= m) return { left: clampX(cx - w / 2), top: card.top - gap - h };
  if (card.top + card.height + gap + h <= view.height - m) return { left: clampX(cx - w / 2), top: card.top + card.height + gap };
  const cy = clampY(card.top + card.height / 2 - h / 2);
  if (card.left + card.width + gap + w <= view.width - m) return { left: card.left + card.width + gap, top: cy };
  return { left: clampX(card.left - gap - w), top: cy };
}

/** Where the enlarged card (or both sides of it) goes and how large each side is. */
export function zoomBox(rect: Rect, card: Card, snap: SetupSnapshot, size: number, twoSided: boolean, prefer?: "above" | "side"): Rect & { side: number } {
  const t = templateForCard(card, snap)?.data;
  const aspect = t && t.width > 0 && t.height > 0 ? t.width / t.height : 5 / 7;
  const view = { width: window.innerWidth || 1280, height: window.innerHeight || 800 };
  const faces = twoSided ? 2 : 1;
  const gap = twoSided ? 8 : 0;
  let h = (Math.min(95, Math.max(20, size)) / 100) * view.height;
  let w = h * aspect;
  if (w * faces + gap > view.width - 16) {
    w = (view.width - 16 - gap) / faces;
    h = w / aspect;
  }
  const at = zoomPlacement(rect, w * faces + gap, h, view, 12, prefer);
  return { ...at, width: w * faces + gap, height: h, side: w };
}

/**
 * The enlarged card, drawn above everything with the same card renderer. A
 * double-sided card shows both sides, the side that is up first (`other` is
 * the side facing down), so anyone who can see the card can plan around it.
 */
export function ZoomPreview({ rect, card, foil, other, snap, size, name, prefer }: { rect: Rect; card: Card; foil?: FoilKind; other?: Card | null; snap: SetupSnapshot; size: number; name: string; prefer?: "above" | "side" }) {
  if (typeof document === "undefined") return null;
  const at = zoomBox(rect, card, snap, size, !!other, prefer);
  const w = at.side;
  const h = at.height;
  return createPortal(
    <div
      className={`table-zoom${other ? " two-sided" : ""}`}
      role="img"
      aria-label={other ? `Enlarged ${name}, both sides` : `Enlarged ${name}`}
      style={{ left: at.left, top: at.top, width: at.width, height: h }}
    >
      {other ? (
        <>
          <div className="table-zoom-side" style={{ width: w, height: h }}>
            <CardFace card={card} snap={snap} foil={foil} live={rect} fallback={<span className="table-card-text">{name}</span>} />
          </div>
          <div className="table-zoom-side other" style={{ width: w, height: h }} aria-label={`Other side: ${other.name}`}>
            <CardFace card={other} snap={snap} live={rect} fallback={<span className="table-card-text">{other.name}</span>} />
          </div>
        </>
      ) : (
        <CardFace card={card} snap={snap} foil={foil} live={rect} fallback={<span className="table-card-text">{name}</span>} />
      )}
    </div>,
    document.body,
  );
}

// ------------------------------------------------------------ counters on cards

/** A card's counters in words, for screen readers: "Debt 3, Charge 1". */
export const countersText = (counters: Record<string, number>) => Object.entries(counters).map(([name, n]) => `${name} ${n}`).join(", ");

/** What a card on the table says besides its name, for screen readers. */
export const cardNotes = (c: { counters: Record<string, number> }, canAct: boolean) =>
  [canAct ? "Can be played or used now" : "", Object.keys(c.counters).length ? `Counters: ${countersText(c.counters)}` : ""].filter(Boolean).join(". ") || undefined;

/**
 * The counters on a card: the number large on a coin, with the counter's
 * name. `over` lays them over the card's picture, sized with the card and
 * along its left edge, which stays in view when cards in a row overlap.
 */
export function Counters({ counters, over }: { counters: Record<string, number>; over?: boolean }) {
  const list = Object.entries(counters);
  if (!list.length) return null;
  return (
    <span className={`card-counters${over ? " over" : ""}`}>
      <span className="card-counters-list">
        {list.map(([name, n]) => (
          <span key={name} className="card-counter" title={`${name}: ${n}`}>
            <strong>{n}</strong>
            <span className="card-counter-name">{name}</span>
          </span>
        ))}
      </span>
    </span>
  );
}

// ------------------------------------------------------------ elements on cards

/** Small element icons for a card on the table, when the game shows them. */
export function ElementChips({ card, snap, layout }: { card: Card; snap: SetupSnapshot; layout: TableLayout | undefined }) {
  if (!layout?.showElements) return null;
  const ids = elementIds(card, snap);
  const els = ids.map((id) => snap.elements.find((e) => e.id === id)).filter((e): e is NonNullable<typeof e> => !!e);
  if (!els.length) return null;
  return (
    <span className="table-card-elements" aria-label={`Elements: ${els.map((e) => e.name).join(", ")}`}>
      {els.map((e) =>
        e.data.iconAssetId ? (
          <img key={e.id} className="table-element" src={assetUrl(e.data.iconAssetId)} alt="" title={e.name} draggable={false} style={{ borderColor: e.data.color }} />
        ) : (
          <span key={e.id} className="table-element dot" title={e.name} style={{ background: e.data.color }}>
            {e.name.slice(0, 1).toUpperCase()}
          </span>
        ),
      )}
    </span>
  );
}

// ------------------------------------------------------------ amounts

export interface AmountBase {
  color?: string;
  iconAssetId?: string | null;
  /** Full bar when the look sets none. */
  max?: number | null;
}

/** The look of a resource or element pool, merged with its own color and icon. */
export function amountLook(layout: TableLayout | undefined, id: string, base: AmountBase): Required<Pick<AmountLook, "style">> & { color?: string; icon?: string; hideName: boolean; max: number | null; styled: boolean } {
  const l = layout?.amounts?.[id];
  return {
    style: l?.style ?? "number",
    color: l?.color || base.color,
    icon: l?.iconAssetId || base.iconAssetId || undefined,
    hideName: !!l?.hideName,
    max: l?.max ?? base.max ?? null,
    styled: !!l,
  };
}

const MAX_PIPS = 20;

/**
 * One amount (a resource or an element pool) on the battle screen, in the
 * creator's style. `label` names it for screen readers; `controls` are the
 * developer's − and + buttons.
 */
export function AmountView({ id, name, value, label, layout, base, controls, developer }: { id: string; name: string; value: number; label: string; layout: TableLayout | undefined; base: AmountBase; controls?: ReactNode; developer?: boolean }) {
  const look = amountLook(layout, id, base);
  if (look.style === "hidden" && !developer) return null;
  const icon = look.icon ? <img className="table-amount-icon" src={assetUrl(look.icon)} alt="" draggable={false} /> : null;
  const style = { ["--amount-color" as string]: look.color ?? "var(--t-accent)" } as CSSProperties;
  const cls = `table-amount style-${look.style}${look.styled ? " styled" : ""}`;
  const title = look.hideName ? name : undefined;
  const nameEl = look.hideName ? null : <span className="table-amount-name">{name}</span>;
  const number = (
    <strong className="table-amount-value" aria-label={label}>
      {value}
    </strong>
  );
  if (look.style === "bar") {
    const max = Math.max(1, look.max ?? value, value);
    const pct = Math.max(0, Math.min(100, (value / max) * 100));
    return (
      <span className={cls} style={style} title={title}>
        {icon}
        {nameEl}
        <span className="table-amount-bar" role="meter" aria-label={`${label} meter`} aria-valuemin={0} aria-valuemax={max} aria-valuenow={value}>
          <span className="table-amount-fill" style={{ width: `${pct}%` }} />
          <span className="table-amount-bar-text">
            {number}
            {look.max !== null && <span className="table-amount-max">/{max}</span>}
          </span>
        </span>
        {controls}
      </span>
    );
  }
  if (look.style === "pips") {
    const shown = Math.max(0, Math.min(value, MAX_PIPS));
    const empty = look.max !== null ? Math.max(0, Math.min(look.max, MAX_PIPS) - shown) : 0;
    return (
      <span className={cls} style={style} title={title}>
        {nameEl}
        <span className="table-amount-pips" aria-hidden="true">
          {Array.from({ length: shown }, (_, i) => (look.icon ? <img key={i} className="table-pip" src={assetUrl(look.icon)} alt="" draggable={false} /> : <span key={i} className="table-pip dot" />))}
          {Array.from({ length: empty }, (_, i) => (look.icon ? <img key={`e${i}`} className="table-pip spent" src={assetUrl(look.icon)} alt="" draggable={false} /> : <span key={`e${i}`} className="table-pip dot spent" />))}
          {value > MAX_PIPS && <span className="table-pip-more">+{value - MAX_PIPS}</span>}
        </span>
        <span className="sr-only">{number}</span>
        {controls}
      </span>
    );
  }
  return (
    <span className={`${cls}${look.style === "hidden" ? " dev-hidden" : ""}`} style={style} title={look.style === "hidden" ? `${name} (hidden from players)` : title}>
      {icon}
      {nameEl}
      {number}
      {controls}
    </span>
  );
}
