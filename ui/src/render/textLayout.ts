// Word wrapping and shrink-to-fit for card text. SVG text does not wrap, so
// lines are computed here with canvas text metrics (or an estimate where no
// canvas exists, such as unit tests) and drawn as separate <text> lines.
import type { Segment } from "./resolve";

export interface FontSpec {
  family: string;
  weight: number;
  italic: boolean;
}

export type Measure = (text: string, size: number, font: FontSpec, bold: boolean) => number;

let ctx: CanvasRenderingContext2D | null | undefined;

/** Canvas-based text width; falls back to an estimate without a canvas. */
export const measureText: Measure = (text, size, font, bold) => {
  if (ctx === undefined) {
    try {
      ctx = typeof document !== "undefined" ? document.createElement("canvas").getContext("2d") : null;
    } catch {
      ctx = null;
    }
  }
  if (!ctx) return estimate(text, size, bold);
  ctx.font = `${font.italic ? "italic " : ""}${bold ? 700 : font.weight} ${size}px ${font.family}`;
  return ctx.measureText(text).width;
};

/** Width estimate: average glyph widths for proportional fonts. */
export function estimate(text: string, size: number, bold: boolean): number {
  let w = 0;
  for (const ch of text) {
    if (ch === " ") w += 0.28;
    else if ("il.,:;'!|".includes(ch)) w += 0.28;
    else if ("mwMW".includes(ch)) w += 0.85;
    else if (ch >= "A" && ch <= "Z") w += 0.66;
    else w += 0.52;
  }
  return w * size * (bold ? 1.06 : 1);
}

export interface Line {
  segments: Segment[];
  width: number;
}

export interface TextLayout {
  size: number;
  lines: Line[];
  lineHeight: number;
  /** The text does not fit even at the smallest size. */
  overflow: boolean;
}

interface Word {
  text: string;
  bold: boolean;
  /** Space before this word. */
  space: boolean;
  /** Starts a new paragraph. */
  newline: boolean;
}

function words(segments: Segment[]): Word[] {
  const out: Word[] = [];
  let pendingSpace = false;
  let pendingNewline = false;
  for (const s of segments) {
    const parts = s.text.split(/(\s+)/);
    for (const p of parts) {
      if (!p) continue;
      if (/^\s+$/.test(p)) {
        if (p.includes("\n")) {
          // Each newline starts a paragraph; blank lines are kept.
          const n = (p.match(/\n/g) ?? []).length;
          for (let i = 0; i < n - 1; i++) out.push({ text: "", bold: false, space: false, newline: true });
          pendingNewline = true;
          pendingSpace = false;
        } else pendingSpace = true;
        continue;
      }
      // Glue to the previous word when there was no space (e.g. "{Ranged}." -> "Ranged" + ".").
      out.push({ text: p, bold: s.bold, space: pendingSpace, newline: pendingNewline });
      pendingSpace = false;
      pendingNewline = false;
    }
  }
  return out;
}

/** Break words into lines no wider than `width` at `size`. */
function wrap(ws: Word[], size: number, width: number, font: FontSpec, measure: Measure): Line[] {
  const lines: Line[] = [];
  let cur: Line = { segments: [], width: 0 };
  const spaceW = measure(" ", size, font, false);
  const push = () => {
    lines.push(cur);
    cur = { segments: [], width: 0 };
  };
  for (const w of ws) {
    if (w.newline && (cur.segments.length || lines.length)) push();
    if (!w.text) continue;
    const ww = measure(w.text, size, font, w.bold);
    const gap = w.space && cur.segments.length ? spaceW : 0;
    if (cur.segments.length && cur.width + gap + ww > width) {
      push();
      cur.segments.push({ text: w.text, bold: w.bold });
      cur.width = ww;
      continue;
    }
    const last = cur.segments[cur.segments.length - 1];
    const text = (gap ? " " : "") + w.text;
    if (last && last.bold === w.bold) last.text += text;
    else cur.segments.push({ text, bold: w.bold });
    cur.width += gap + ww;
  }
  if (cur.segments.length || lines.length === 0) push();
  return lines;
}

/**
 * Lay out text in a box. With `autoShrink`, the largest size from `size`
 * down to `minSize` whose lines fit the box is used.
 */
export function layoutText(
  segments: Segment[],
  opts: { size: number; minSize: number; autoShrink: boolean; lineHeight: number; width: number; height: number; font: FontSpec; uppercase?: boolean; letterSpacing?: number },
  measureFn: Measure = measureText,
): TextLayout {
  const spacing = opts.letterSpacing ?? 0;
  const measure: Measure = spacing ? (t, s, f, b) => measureFn(t, s, f, b) + spacing * [...t].length : measureFn;
  const segs = opts.uppercase ? segments.map((s) => ({ ...s, text: s.text.toUpperCase() })) : segments;
  const ws = words(segs);
  const width = Math.max(1, opts.width);
  const fits = (size: number) => {
    const lines = wrap(ws, size, width, opts.font, measure);
    const tooWide = lines.some((l) => l.width > width + 0.5);
    return { lines, ok: lines.length * size * opts.lineHeight <= opts.height + 0.5 && !tooWide };
  };
  let first = fits(opts.size);
  if (first.ok || !opts.autoShrink || opts.minSize >= opts.size) {
    return { size: opts.size, lines: first.lines, lineHeight: opts.size * opts.lineHeight, overflow: !first.ok };
  }
  // Binary search on half-pixel steps.
  let lo = Math.max(1, opts.minSize);
  let hi = opts.size;
  let best = fits(lo);
  if (!best.ok) return { size: lo, lines: best.lines, lineHeight: lo * opts.lineHeight, overflow: true };
  let bestSize = lo;
  while (hi - lo > 0.5) {
    const mid = Math.round(((lo + hi) / 2) * 2) / 2;
    const r = fits(mid);
    if (r.ok) {
      lo = mid;
      best = r;
      bestSize = mid;
    } else hi = mid;
  }
  first = best;
  return { size: bestSize, lines: first.lines, lineHeight: bestSize * opts.lineHeight, overflow: false };
}
