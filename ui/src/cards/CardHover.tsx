// Card previews for deck building screens: the card enlarged while the pointer
// rests on it (the same enlarge-on-hover as the game table, both sides of a
// double-sided card), a still preview that shows the back side too, and
// search filters that are kept between visits.
import { useCallback, useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import type { Card, FoilKind, SetupSnapshot } from "../api/types";
import { CardFace } from "../render/CardFace";
import { backSideCard } from "../render/back";
import { effectiveHoverZoom, hoverZoomEnabled, ZoomPreview } from "../table/battle";

type Rect = { left: number; top: number; width: number; height: number };

export interface CardHoverHandlers {
  onMouseEnter: (e: MouseEvent<HTMLElement>) => void;
  onMouseLeave: () => void;
}

/**
 * Enlarge on hover for a list or grid of cards. `hover(card)` gives the
 * handlers for the element that shows the card; `overlay` is the enlarged
 * card, to be put anywhere in the screen. It uses the game's own
 * enlarge-on-hover delay and size (Table look) and the viewer's switch from
 * the game table; a double-sided card shows both sides.
 */
export function useCardHover(snap: SetupSnapshot | null): { hover: (card: Card | undefined, foil?: FoilKind) => CardHoverHandlers; overlay: ReactNode } {
  const [shown, setShown] = useState<{ card: Card; foil?: FoilKind; rect: Rect } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const zoom = snap ? effectiveHoverZoom(snap.rules.table, hoverZoomEnabled()) : undefined;
  const clear = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
  }, []);
  useEffect(() => clear, [clear]);
  // A scrolled list moves the card away from under the enlarged one.
  useEffect(() => {
    if (!shown) return;
    const hide = () => {
      clear();
      setShown(null);
    };
    window.addEventListener("scroll", hide, true);
    return () => window.removeEventListener("scroll", hide, true);
  }, [shown, clear]);

  const hover = (card: Card | undefined, foil?: FoilKind): CardHoverHandlers => ({
    onMouseEnter: (e) => {
      clear();
      if (!card || !zoom) return;
      const el = e.currentTarget;
      const show = () => {
        if (!el.isConnected) return;
        const r = el.getBoundingClientRect();
        setShown({ card, foil, rect: { left: r.left, top: r.top, width: r.width, height: r.height } });
      };
      const ms = Math.max(0, zoom.delay) * 1000;
      if (ms === 0) show();
      else timer.current = setTimeout(show, ms);
    },
    onMouseLeave: () => {
      clear();
      setShown(null);
    },
  });

  const overlay =
    shown && snap && zoom ? (
      <ZoomPreview rect={shown.rect} card={shown.card} foil={shown.foil} other={backSideCard(shown.card, snap)} snap={snap} size={zoom.size} name={shown.card.name} prefer="side" />
    ) : null;
  return { hover, overlay };
}

/** A card's still preview: its front, and its back side beside it when it has one. */
export function CardSides({ card, snap, width }: { card: Card; snap: SetupSnapshot; width: number }) {
  const back = backSideCard(card, snap);
  if (!back) return <CardFace live card={card} snap={snap} width={width} fallback={<p className="muted small">{card.name} has no template.</p>} />;
  return (
    <div className="card-sides" aria-label={`${card.name}, both sides`}>
      <figure style={{ maxWidth: width }}>
        <CardFace live card={card} snap={snap} width="100%" fallback={<p className="muted small">{card.name}</p>} />
        <figcaption className="muted small">Front</figcaption>
      </figure>
      <figure aria-label={`Back side: ${back.name}`} style={{ maxWidth: width }}>
        <CardFace live card={back} snap={snap} width="100%" fallback={<p className="muted small">{back.name}</p>} />
        <figcaption className="muted small">Back</figcaption>
      </figure>
    </div>
  );
}

/**
 * State kept on this device under `key` (null: not kept), for search filters
 * that should still be set when the screen is opened again. Bad or missing
 * stored values fall back to `initial`, field by field.
 */
export function useStoredFilters<T extends Record<string, unknown>>(key: string | null, initial: T): [T, (patch: Partial<T>) => void, () => void] {
  const read = (k: string | null): T => {
    if (!k) return initial;
    try {
      const raw = JSON.parse(localStorage.getItem(k) ?? "null");
      if (!raw || typeof raw !== "object") return initial;
      const out = { ...initial };
      for (const f of Object.keys(initial) as (keyof T)[]) {
        if (typeof raw[f] === typeof initial[f]) out[f] = raw[f];
      }
      return out;
    } catch {
      return initial;
    }
  };
  const [state, setState] = useState<{ key: string | null; value: T }>(() => ({ key, value: read(key) }));
  // Another project or game: its own filters.
  const value = state.key === key ? state.value : read(key);
  useEffect(() => {
    if (state.key !== key) setState({ key, value: read(key) });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  const save = (next: T) => {
    setState({ key, value: next });
    if (!key) return;
    try {
      localStorage.setItem(key, JSON.stringify(next));
    } catch {
      /* storage unavailable: the filters last for this screen only */
    }
  };
  return [value, (patch) => save({ ...value, ...patch }), () => save(initial)];
}
