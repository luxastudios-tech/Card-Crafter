// The designer's card canvas: draws the template with a preview card and
// lets the user select, move and resize components with the mouse.
import { useRef, useState } from "react";
import type { Component, TemplateData } from "../api/types";
import { CardSvg } from "../render/CardSvg";
import { bounds } from "./arrange";
import type { CardLike, RenderContext } from "../render/resolve";

type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";
const HANDLES: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

interface Drag {
  mode: "move" | Handle;
  startX: number;
  startY: number;
  /** The component under the pointer (resized, or leading the move). */
  orig: Component;
  /** Everything that moves together. */
  origs: Component[];
  moved: boolean;
}

export interface CanvasProps {
  doc: TemplateData;
  card: CardLike;
  ctx: RenderContext;
  /** Selected component ids. */
  selection: string[];
  /**
   * A click on a component (or on nothing). `additive` adds or removes it
   * (Shift or Ctrl); `single` ignores its group (double-click).
   */
  onSelect: (id: string | null, opts: { additive: boolean; single: boolean }) => void;
  /** Live change while dragging (no undo step). */
  onPreview: (changed: Component[]) => void;
  /** Drag finished: record one undo step from `before`. */
  onCommit: (before: TemplateData) => void;
  zoom: number;
  snap: number;
  showGuides: boolean;
  /** Only look and select: `doc` is arranged for this card, not as designed. */
  fixed?: boolean;
}

function handlePos(c: Component, h: Handle): [number, number] {
  const x = h.includes("w") ? c.x : h.includes("e") ? c.x + c.w : c.x + c.w / 2;
  const y = h.includes("n") ? c.y : h.includes("s") ? c.y + c.h : c.y + c.h / 2;
  return [x, y];
}

const CURSORS: Record<Handle, string> = { nw: "nwse-resize", se: "nwse-resize", ne: "nesw-resize", sw: "nesw-resize", n: "ns-resize", s: "ns-resize", e: "ew-resize", w: "ew-resize" };

export function DesignerCanvas({ doc, card, ctx, selection, onSelect, onPreview, onCommit, zoom, snap, showGuides, fixed }: CanvasProps) {
  const svg = useRef<SVGSVGElement>(null);
  const drag = useRef<Drag | null>(null);
  const before = useRef<TemplateData | null>(null);
  const [, force] = useState(0);
  const chosen = doc.components.filter((c) => selection.includes(c.id));
  const selected = chosen.length === 1 ? chosen[0] : null;
  const inside = (c: Component, x: number, y: number) => x >= c.x && x <= c.x + c.w && y >= c.y && y <= c.y + c.h;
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
    const additive = e.shiftKey || e.ctrlKey || e.metaKey;
    let c: Component | null = null;
    let mode: Drag["mode"] = "move";
    let keep = false;
    if (handle && selected) {
      c = selected;
      mode = handle;
      keep = true;
    } else if (!e.altKey && !additive) {
      // Clicking inside a selected component keeps the selection, even if covered.
      const sel = [...chosen].reverse().find((s) => inside(s, x, y));
      if (sel) {
        c = sel;
        keep = true;
      }
    }
    if (!c) c = hit(x, y);
    if (!keep) onSelect(c?.id ?? null, { additive, single: false });
    if (!c || additive || fixed) return;
    // What moves: the current selection when the click was inside it, else the clicked component (and its group).
    const group = keep ? chosen : c.group ? doc.components.filter((x) => x.group === c!.group) : [c];
    const origs = mode === "move" ? group.filter((x) => !x.locked) : [c];
    if (!origs.length || (mode !== "move" && c.locked)) return;
    svg.current?.setPointerCapture(e.pointerId);
    drag.current = { mode, startX: x, startY: y, orig: c, origs, moved: false };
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
      // Snap the lead component, move the rest by the same amount.
      const sx = round(o.x + dx) - o.x;
      const sy = round(o.y + dy) - o.y;
      onPreview(d.origs.map((c) => ({ ...c, x: c.x + sx, y: c.y + sy })));
      return;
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
    onPreview([{ ...o, x: nx, y: ny, w: nw, h: nh }]);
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
      <CardSvg
        template={doc}
        card={card}
        ctx={ctx}
        width="100%"
        showHidden
        asDesigned
        svgRef={svg}
        onPointerDown={onPointerDown}
        onDoubleClick={(e) => {
          const [x, y] = toCard(e as unknown as React.PointerEvent);
          const c = e.altKey ? null : hit(x, y);
          if (c) onSelect(c.id, { additive: false, single: true });
        }}
        title="Template canvas"
      >
        {showGuides &&
          doc.components
            .filter((c) => !selection.includes(c.id) && !c.hidden)
            .map((c) => <rect key={c.id} x={c.x} y={c.y} width={c.w} height={c.h} fill="none" stroke="#6d4aff" strokeOpacity={0.35} strokeDasharray={`${6 * scale} ${4 * scale}`} strokeWidth={outline * 0.6} pointerEvents="none" />)}
        {chosen.length > 1 && (
          <g data-selection={selection.join(" ")} pointerEvents="none">
            {chosen.map((c) => (
              <rect key={c.id} x={c.x} y={c.y} width={c.w} height={c.h} fill="none" stroke="#6d4aff" strokeWidth={outline} />
            ))}
            {(() => {
              const b = bounds(chosen);
              return <rect x={b.x} y={b.y} width={b.w} height={b.h} fill="none" stroke="#6d4aff" strokeOpacity={0.6} strokeDasharray={`${8 * scale} ${5 * scale}`} strokeWidth={outline * 0.75} />;
            })()}
          </g>
        )}
        {selected && (
          <g data-selection={selected.id}>
            <rect x={selected.x} y={selected.y} width={selected.w} height={selected.h} fill="none" stroke="#6d4aff" strokeWidth={outline} pointerEvents="none" />
            {!selected.locked &&
              !fixed &&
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
