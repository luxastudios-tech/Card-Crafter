// Where a dragged or stretched block comes to rest: lined up with the screen
// and the other blocks, else on the grid. Boxes are percent of a 16:9 screen.
import type { TableBox } from "../api/types";
import { clampBox, snapBox } from "./model";

/** "move", or the sides being pulled: any of n, s, e, w. */
export type Grip = "move" | "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";
export interface Guides {
  x: number[];
  y: number[];
}

/** How near counts as lined up, percent of the width. */
const NEAR = 0.9;
const TALL = 16 / 9;

const lines = (from: number, size: number) => [from, from + size / 2, from + size];

function nearest(edges: number[], targets: number[], near: number): { by: number; at: number } | null {
  let best: { by: number; at: number } | null = null;
  for (const e of edges)
    for (const t of targets) {
      const by = t - e;
      if (Math.abs(by) <= near && (!best || Math.abs(by) < Math.abs(best.by))) best = { by, at: t };
    }
  return best;
}

/** `free`: neither grid nor lines (Alt held). */
export function rest(b: TableBox, grip: Grip, others: TableBox[], grid: number, free = false): { box: TableBox; guides: Guides } {
  const none = { x: [], y: [] };
  if (free) return { box: clampBox(b), guides: none };
  const xs = [0, 50, 100, ...others.flatMap((o) => lines(o.x, o.w))];
  const ys = [0, 50, 100, ...others.flatMap((o) => lines(o.y, o.h))];
  if (grip === "move") {
    const x = nearest(lines(b.x, b.w), xs, NEAR);
    const y = nearest(lines(b.y, b.h), ys, NEAR * TALL);
    const g = snapBox(b, grid);
    return { box: clampBox({ ...b, x: x ? b.x + x.by : g.x, y: y ? b.y + y.by : g.y }), guides: { x: x ? [x.at] : [], y: y ? [y.at] : [] } };
  }
  const step = (v: number) => (grid > 0 ? Math.round(v / grid) * grid : v);
  const out = { l: b.x, r: b.x + b.w, t: b.y, b: b.y + b.h };
  const guides: Guides = { x: [], y: [] };
  const pull = (side: "l" | "r" | "t" | "b", targets: number[], near: number, axis: "x" | "y") => {
    const hit = nearest([out[side]], targets, near);
    out[side] = hit ? hit.at : step(out[side]);
    if (hit) guides[axis].push(hit.at);
  };
  if (grip.includes("w")) pull("l", xs, NEAR, "x");
  if (grip.includes("e")) pull("r", xs, NEAR, "x");
  if (grip.includes("n")) pull("t", ys, NEAR * TALL, "y");
  if (grip.includes("s")) pull("b", ys, NEAR * TALL, "y");
  return { box: between(out, grip), guides };
}

const MIN = 2;
/** A box from its sides; a side pulled past the other stops there. */
function between(o: { l: number; r: number; t: number; b: number }, grip: Grip): TableBox {
  let { l, r, t, b } = o;
  if (grip.includes("w")) l = Math.max(0, Math.min(l, r - MIN));
  else r = Math.min(100, Math.max(r, l + MIN));
  if (grip.includes("n")) t = Math.max(0, Math.min(t, b - MIN));
  else b = Math.min(100, Math.max(b, t + MIN));
  return clampBox({ x: l, y: t, w: r - l, h: b - t });
}

/** The box while a grip is pulled by dx and dy; `keep` holds its shape at a corner. */
export function pulled(b: TableBox, grip: Grip, dx: number, dy: number, keep = false): TableBox {
  if (grip === "move") return { ...b, x: b.x + dx, y: b.y + dy };
  const out = { ...b };
  if (keep && grip.length === 2) {
    const grow = Math.max(((grip.includes("w") ? -dx : dx) / b.w), ((grip.includes("n") ? -dy : dy) / b.h));
    dx = (grip.includes("w") ? -1 : 1) * grow * b.w;
    dy = (grip.includes("n") ? -1 : 1) * grow * b.h;
  }
  if (grip.includes("e")) out.w += dx;
  if (grip.includes("s")) out.h += dy;
  if (grip.includes("w")) {
    out.x += dx;
    out.w -= dx;
  }
  if (grip.includes("n")) {
    out.y += dy;
    out.h -= dy;
  }
  return out;
}
