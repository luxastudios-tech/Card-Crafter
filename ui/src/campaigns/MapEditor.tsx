// The map in the studio: drag stops where they belong, and drag from a
// stop's arrow to another to make a path, or to an empty place for a new
// stop. New stops also come off the palette, or with a double-click.
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import type { FrontEnd } from "../api/types";
import { FrontRoot, ScreenView, type FrontHost } from "../frontend/ScreenRenderer";
import { usePalette } from "../frontend/usePalette";
import { Paths, StopFace, stopStyle } from "./CampaignMap";
import { STOP_ICONS, STOP_TYPES, connect, stopType } from "./model";
import type { Campaign, Stop, StopType } from "./types";

/** A kind of stop, or a reward stop with a card pack in it. */
export type StopPiece = StopType | "pack";
const pieceLabel = (p: StopPiece) => (p === "pack" ? "Card pack" : stopType(p).label);
const pieceIcon = (p: StopPiece) => (p === "pack" ? "M6 3h12v18H6Z M6 6h12 M6 18h12 M12 9l1 2 2 .3-1.5 1.5.4 2.2-1.9-1-1.9 1 .4-2.2L9 11.3l2-.3Z" : STOP_ICONS[p]);

type Point = { x: number; y: number };
const inside = (v: number) => Math.min(98, Math.max(2, Math.round(v * 2) / 2));

export function MapEditor({
  campaign,
  selected,
  onSelect,
  onChange,
  onOpen,
  front,
  host,
  problems,
  disabled,
  onRefused,
  onAdd,
  onRemove,
  packs,
}: {
  campaign: Campaign;
  selected: string | null;
  onSelect: (id: string | null) => void;
  onChange: (stops: Stop[]) => void;
  /** Double-click: what happens at the stop. */
  onOpen: (id: string) => void;
  front: FrontEnd;
  host: FrontHost;
  problems: Map<string, string[]>;
  disabled?: boolean;
  /** A path that cannot be. */
  onRefused: (why: string) => void;
  /** A new stop: at a place, or wherever there is room; after `from`, or after the picked one. */
  onAdd: (piece: StopPiece, at?: Point, from?: string | null) => void;
  onRemove: (id: string) => void;
  /** The game has card packs to give. */
  packs: boolean;
}) {
  const stops = campaign.stops ?? [];
  const stage = useRef<HTMLDivElement>(null);
  const move = useRef<{ id: string; from: Point; at: Point } | null>(null);
  const [drag, setDrag] = useState<{ id: string } & Point | null>(null);
  /** Asks which kind of stop to put on an empty place. */
  const [asking, setAsking] = useState<{ at: Point; from: string | null } | null>(null);
  const [flying, setFlying] = useState<{ piece: StopPiece; x: number; y: number } | null>(null);
  const [line, setLine] = useState<{ from: string; to: Point; over: string | null } | null>(null);
  const shown = drag ? { ...campaign, stops: stops.map((s) => (s.id === drag.id ? { ...s, x: drag.x, y: drag.y } : s)) } : campaign;

  const point = (e: ReactPointerEvent): Point => {
    const r = stage.current!.getBoundingClientRect();
    return { x: ((e.clientX - r.left) / (r.width || 1)) * 100, y: ((e.clientY - r.top) / (r.height || 1)) * 100 };
  };
  const place = (e: ReactPointerEvent): { id: string } & Point => {
    const m = move.current!;
    const p = point(e);
    return { id: m.id, x: inside(m.at.x + p.x - m.from.x), y: inside(m.at.y + p.y - m.from.y) };
  };
  const near = (p: Point, not: string) =>
    stops.find((s) => s.id !== not && Math.abs(s.x - p.x) * 1.78 < s.size * 0.7 && Math.abs(s.y - p.y) < s.size * 0.7)?.id ?? null;
  const join = (from: string, to: string) => {
    const next = connect(stops, from, to);
    if (next) onChange(next);
    else onRefused("That path would lead in a circle, so nobody could enter it.");
  };
  const kinds: StopPiece[] = [...STOP_TYPES.map((t) => t.type), ...(packs ? (["pack"] as const) : [])];
  const full = disabled || stops.length >= 200;
  const spot = (x: number, y: number): Point | null => {
    const r = stage.current?.getBoundingClientRect();
    if (!r || x < r.left || x > r.right || y < r.top || y > r.bottom) return null;
    return { x: inside(((x - r.left) / r.width) * 100), y: inside(((y - r.top) / r.height) * 100) };
  };
  const pick = usePalette<StopPiece>({
    onMove: (piece, x, y) => setFlying({ piece, x, y }),
    onDrop: (piece, x, y) => {
      const at = spot(x, y);
      if (at) onAdd(piece, at);
    },
    onEnd: () => setFlying(null),
  });
  const keys = useRef<(e: KeyboardEvent) => void>(() => {});
  keys.current = (e) => {
    if ((e.target as HTMLElement)?.closest?.("input, textarea, select, [role=dialog]")) return;
    if (e.key === "Escape") setAsking(null);
    else if ((e.key === "Delete" || e.key === "Backspace") && selected && !disabled) {
      e.preventDefault();
      onRemove(selected);
    }
  };
  useEffect(() => {
    const h = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);
  const icon = (p: StopPiece) => (
    <svg viewBox="0 0 24 24" width={20} height={20} className="icon-svg" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d={pieceIcon(p)} />
    </svg>
  );
  const nudge = (s: Stop, dx: number, dy: number) => onChange(stops.map((x) => (x.id === s.id ? { ...x, x: inside(x.x + dx), y: inside(x.y + dy) } : x)));

  const overlay = (
    <div
      ref={stage}
      className="designer-overlay"
      onPointerDown={() => {
        onSelect(null);
        setAsking(null);
      }}
      onDoubleClick={(e) => {
        if (e.target !== e.currentTarget || full) return;
        const at = spot(e.clientX, e.clientY);
        if (at) setAsking({ at, from: null });
      }}
    >
      <Paths campaign={shown} all />
      {line && (
        <svg className="camp-draw" viewBox="0 0 1600 900" aria-hidden>
          <line x1={stops.find((s) => s.id === line.from)!.x * 16} y1={stops.find((s) => s.id === line.from)!.y * 9} x2={line.to.x * 16} y2={line.to.y * 9} />
        </svg>
      )}
      {(shown.stops ?? []).map((s) => (
        <div
          key={s.id}
          className={`camp-handle${selected === s.id ? " selected" : ""}${line?.over === s.id ? " target" : ""}`}
          style={stopStyle(s)}
          role="button"
          tabIndex={0}
          aria-label={`${s.name || "No name"}: ${stopType(s.does.type).label.toLowerCase()}`}
          aria-pressed={selected === s.id}
          onPointerDown={(e) => {
            e.stopPropagation();
            onSelect(s.id);
            if (disabled) return;
            move.current = { id: s.id, from: point(e), at: { x: s.x, y: s.y } };
            e.currentTarget.setPointerCapture?.(e.pointerId);
          }}
          onPointerMove={(e) => move.current && setDrag(place(e))}
          onPointerUp={(e) => {
            const m = move.current;
            if (!m) return;
            const p = place(e);
            move.current = null;
            setDrag(null);
            if (Math.hypot(p.x - m.at.x, p.y - m.at.y) > 0.6) onChange(stops.map((x) => (x.id === m.id ? { ...x, x: p.x, y: p.y } : x)));
          }}
          onDoubleClick={() => onOpen(s.id)}
          onKeyDown={(e) => {
            if (e.target !== e.currentTarget) return;
            const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
            if (by && selected === s.id && !disabled) {
              e.preventDefault();
              nudge(s, by[0], by[1]);
            } else if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              if (selected === s.id) onOpen(s.id);
              else onSelect(s.id);
            }
          }}
        >
          <StopFace stop={s} />
          <span className="camp-stop-name">{s.name || "No name"}</span>
          {problems.has(s.id) && (
            <span className="camp-warn" title={problems.get(s.id)!.join(" ")}>
              !
            </span>
          )}
          {selected === s.id && !disabled && (
            <span
              className="camp-link"
              title="Drag to another stop to make a path there, or take it away. Drag to an empty place for a new stop."
              aria-hidden
              onPointerDown={(e) => {
                e.stopPropagation();
                setLine({ from: s.id, to: point(e), over: null });
                e.currentTarget.setPointerCapture?.(e.pointerId);
              }}
              onPointerMove={(e) => line && setLine({ ...line, to: point(e), over: near(point(e), s.id) })}
              onPointerUp={(e) => {
                const p = point(e);
                const to = line && near(p, s.id);
                setLine(null);
                if (to) join(s.id, to);
                else if (line && !full && p.x > 0 && p.x < 100 && p.y > 0 && p.y < 100 && Math.hypot((p.x - s.x) * 1.78, p.y - s.y) > s.size) setAsking({ at: { x: inside(p.x), y: inside(p.y) }, from: s.id });
              }}
            >
              →
            </span>
          )}
        </div>
      ))}
      {asking && (
        <div className="camp-ask" role="menu" aria-label="New stop here" style={{ left: `${Math.min(74, asking.at.x)}%`, top: `${Math.min(62, asking.at.y)}%` }} onPointerDown={(e) => e.stopPropagation()}>
          {kinds.map((k) => (
            <button
              key={k}
              type="button"
              role="menuitem"
              onClick={() => {
                onAdd(k, asking.at, asking.from);
                setAsking(null);
              }}
            >
              {icon(k)} {pieceLabel(k)}
            </button>
          ))}
        </div>
      )}
    </div>
  );
  return (
    <div className="stack tight">
      <div className="pieces" role="toolbar" aria-label="Map tools">
        {kinds.map((k) => (
          <button key={k} type="button" className="piece" title={k === "pack" ? "A chest with card packs, opened right there." : stopType(k).about} aria-label={`Add ${pieceLabel(k).toLowerCase()}`} disabled={full} onPointerDown={pick(k)} onClick={() => onAdd(k)}>
            {icon(k)}
            <span>{pieceLabel(k)}</span>
          </button>
        ))}
      </div>
      <FrontRoot front={front} className="camp-root">
        <ScreenView screen={{ ...campaign.map, name: "Map" }} front={front} host={{ ...host, designing: true }} overlay={overlay} />
      </FrontRoot>
      {flying && (
        <span className="piece flying" style={{ left: flying.x, top: flying.y }}>
          {pieceLabel(flying.piece)}
        </span>
      )}
    </div>
  );
}
