// The map in the studio: drag stops where they belong, and drag from a
// stop's arrow to another to make a path.
import { useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import type { FrontEnd } from "../api/types";
import { FrontRoot, ScreenView, type FrontHost } from "../frontend/ScreenRenderer";
import { Paths, StopFace, stopStyle } from "./CampaignMap";
import { connect, stopType } from "./model";
import type { Campaign, Stop } from "./types";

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
}) {
  const stops = campaign.stops ?? [];
  const stage = useRef<HTMLDivElement>(null);
  const move = useRef<{ id: string; from: Point; at: Point } | null>(null);
  const [drag, setDrag] = useState<{ id: string } & Point | null>(null);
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
  const nudge = (s: Stop, dx: number, dy: number) => onChange(stops.map((x) => (x.id === s.id ? { ...x, x: inside(x.x + dx), y: inside(x.y + dy) } : x)));

  const overlay = (
    <div ref={stage} className="designer-overlay" onPointerDown={() => onSelect(null)}>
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
              title="Drag to another stop to make a path there, or take it away"
              aria-hidden
              onPointerDown={(e) => {
                e.stopPropagation();
                setLine({ from: s.id, to: point(e), over: null });
                e.currentTarget.setPointerCapture?.(e.pointerId);
              }}
              onPointerMove={(e) => line && setLine({ ...line, to: point(e), over: near(point(e), s.id) })}
              onPointerUp={(e) => {
                const to = line && near(point(e), s.id);
                setLine(null);
                if (to) join(s.id, to);
              }}
            >
              →
            </span>
          )}
        </div>
      ))}
    </div>
  );
  return (
    <FrontRoot front={front} className="camp-root">
      <ScreenView screen={{ ...campaign.map, name: "Map" }} front={front} host={{ ...host, designing: true }} overlay={overlay} />
    </FrontRoot>
  );
}
