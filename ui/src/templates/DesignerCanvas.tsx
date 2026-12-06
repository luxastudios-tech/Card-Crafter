// The designer's card canvas: draws the template with a preview card and
// lets the user select, move and resize components with the mouse.
import { useRef, useState } from "react";
import type { Component, TemplateData } from "../api/types";
import { CardSvg } from "../render/CardSvg";
import type { CardLike, RenderContext } from "../render/resolve";

type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";
const HANDLES: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

interface Drag {
  id: string;
  mode: "move" | Handle;
  startX: number;
  startY: number;
  orig: Component;
  moved: boolean;
}

export interface CanvasProps {
  doc: TemplateData;
  card: CardLike;
  ctx: RenderContext;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  /** Live change while dragging (no undo step). */
  onPreview: (c: Component) => void;
  /** Drag finished: record one undo step from `before`. */
  onCommit: (before: TemplateData) => void;
  zoom: number;
  snap: number;
  showGuides: boolean;
}

function handlePos(c: Component, h: Handle): [number, number] {
  const x = h.includes("w") ? c.x : h.includes("e") ? c.x + c.w : c.x + c.w / 2;
  const y = h.includes("n") ? c.y : h.includes("s") ? c.y + c.h : c.y + c.h / 2;
  return [x, y];
}

const CURSORS: Record<Handle, string> = { nw: "nwse-resize", se: "nwse-resize", ne: "nesw-resize", sw: "nesw-resize", n: "ns-resize", s: "ns-resize", e: "ew-resize", w: "ew-resize" };

export function DesignerCanvas({ doc, card, ctx, selectedId, onSelect, onPreview, onCommit, zoom, snap, showGuides }: CanvasProps) {
  const svg = useRef<SVGSVGElement>(null);
  const drag = useRef<Drag | null>(null);
  const before = useRef<TemplateData | null>(null);
  const [, force] = useState(0);
  const selected = doc.components.find((c) => c.id === selectedId) ?? null;
  const scale = doc.width / Math.max(1, (svg.current?.getBoundingClientRect().width ?? doc.width));
  const handleSize = Math.max(10, 12 * scale);

  const toCard = (e: React.PointerEvent): [number, number] => {
    const el = svg.current;
    const m = el?.getScreenCTM();
    if (!el || !m) return [0, 0];
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
    return [p.x, p.y];
  };
  const round = (v: number) => (snap > 1 ? Math.round(v / snap) * snap : Math.round(v));

  function hit(x: number, y: number): Component | null {
    for (let i = doc.components.length - 1; i >= 0; i--) {
      const c = doc.components[i];
      if (c.hidden) continue;
      if (x >= c.x && x <= c.x + c.w && y >= c.y && y <= c.y + c.h) return c;
    }
    return null;
  }

  function onPointerDown(e: React.PointerEvent<SVGSVGElement>) {
    if (e.button !== 0) return;
    const [x, y] = toCard(e);
    const target = e.target as Element;
    const handle = target.getAttribute("data-handle") as Handle | null;
    let c: Component | null = null;
    let mode: Drag["mode"] = "move";
    if (handle && selected) {
      c = selected;
      mode = handle;
    } else {
      // Clicking inside the selected component keeps it, even if covered.
      c = selected && x >= selected.x && x <= selected.x + selected.w && y >= selected.y && y <= selected.y + selected.h && !e.altKey ? selected : hit(x, y);
    }
    onSelect(c?.id ?? null);
    if (!c || c.locked) return;
    svg.current?.setPointerCapture(e.pointerId);
    drag.current = { id: c.id, mode, startX: x, startY: y, orig: c, moved: false };
    before.current = doc;
    e.preventDefault();
  }

  function onPointerMove(e: React.PointerEvent<SVGSVGElement>) {
    const d = drag.current;
    if (!d) return;
    const [x, y] = toCard(e);
    const dx = x - d.startX;
    const dy = y - d.startY;
    if (!d.moved && Math.abs(dx) < 2 && Math.abs(dy) < 2) return;
    d.moved = true;
    const o = d.orig;
    let { x: nx, y: ny, w: nw, h: nh } = o;
    if (d.mode === "move") {
      nx = round(o.x + dx);
      ny = round(o.y + dy);
    } else {
      const m = d.mode;
      if (m.includes("e")) nw = Math.max(4, round(o.x + o.w + dx) - o.x);
      if (m.includes("s")) nh = Math.max(4, round(o.y + o.h + dy) - o.y);
      if (m.includes("w")) {
        const left = Math.min(round(o.x + dx), o.x + o.w - 4);
        nw = o.x + o.w - left;
        nx = left;
      }
      if (m.includes("n")) {
        const top = Math.min(round(o.y + dy), o.y + o.h - 4);
        nh = o.y + o.h - top;
        ny = top;
      }
      if (e.shiftKey && (m.length === 2)) {
        // Keep proportions from the corner.
        const ratio = o.w / o.h;
        if (nw / nh > ratio) nw = Math.round(nh * ratio);
        else nh = Math.round(nw / ratio);
        if (m.includes("w")) nx = o.x + o.w - nw;
        if (m.includes("n")) ny = o.y + o.h - nh;
      }
    }
    onPreview({ ...o, x: nx, y: ny, w: nw, h: nh });
  }

  function onPointerUp(e: React.PointerEvent<SVGSVGElement>) {
    const d = drag.current;
    drag.current = null;
    if (svg.current?.hasPointerCapture(e.pointerId)) svg.current.releasePointerCapture(e.pointerId);
    if (d?.moved && before.current) onCommit(before.current);
    before.current = null;
    force((n) => n + 1);
  }

  const outline = Math.max(1.5, 2 * scale);
  return (
    <div className="designer-canvas" style={zoom === 1 ? { width: "100%", maxWidth: `min(560px, calc((100vh - 270px) * ${doc.width / doc.height}))` } : { width: `${Math.round(560 * zoom)}px`, maxWidth: "none" }} onPointerMove={(e) => onPointerMove(e as unknown as React.PointerEvent<SVGSVGElement>)} onPointerUp={(e) => onPointerUp(e as unknown as React.PointerEvent<SVGSVGElement>)}>
      <CardSvg template={doc} card={card} ctx={ctx} width="100%" showHidden svgRef={svg} onPointerDown={onPointerDown} title="Template canvas">
        {showGuides &&
          doc.components
            .filter((c) => c.id !== selectedId && !c.hidden)
            .map((c) => <rect key={c.id} x={c.x} y={c.y} width={c.w} height={c.h} fill="none" stroke="#6d4aff" strokeOpacity={0.35} strokeDasharray={`${6 * scale} ${4 * scale}`} strokeWidth={outline * 0.6} pointerEvents="none" />)}
        {selected && (
          <g data-selection={selected.id}>
            <rect x={selected.x} y={selected.y} width={selected.w} height={selected.h} fill="none" stroke="#6d4aff" strokeWidth={outline} pointerEvents="none" />
            {!selected.locked &&
              HANDLES.map((h) => {
                const [hx, hy] = handlePos(selected, h);
                return (
                  <rect
                    key={h}
                    data-handle={h}
                    x={hx - handleSize / 2}
                    y={hy - handleSize / 2}
                    width={handleSize}
                    height={handleSize}
                    fill="#ffffff"
                    stroke="#6d4aff"
                    strokeWidth={outline * 0.75}
                    style={{ cursor: CURSORS[h] }}
                  />
                );
              })}
          </g>
        )}
      </CardSvg>
    </div>
  );
}
