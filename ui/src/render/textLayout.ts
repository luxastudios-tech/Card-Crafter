// Word wrapping and shrink-to-fit for card text. SVG text does not wrap, so
// lines are computed here with canvas text metrics (or an estimate where no
// canvas exists, such as unit tests) and drawn as separate <text> lines.
import { runFamily, type Segment } from "./resolve";
import { sameStyle, type TextStyle } from "./markup";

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
  /** Where each segment starts, from the start of the line. */
  offsets: number[];
  width: number;
}

/** An inline icon is a square as tall as the text, with a little room either side. */
export const ICON_SIZE = 1;
export const ICON_GAP = 0.08;
/** The space an inline icon takes in a line of text at `size`. */
export const iconAdvance = (size: number) => size * (ICON_SIZE + ICON_GAP * 2);

export interface TextLayout {
  size: number;
  lines: Line[];
  lineHeight: number;
  /** The text does not fit even at the smallest size. */
  overflow: boolean;
}

interface Word {
  text: string;
  style: TextStyle & { icon?: string };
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
    if (s.icon) {
      const { text: _t, ...style } = s;
      out.push({ text: "", style, space: pendingSpace, newline: pendingNewline });
      pendingSpace = false;
      pendingNewline = false;
      continue;
    }
    const parts = s.text.split(/(\s+)/);
    for (const p of parts) {
      if (!p) continue;
      if (/^\s+$/.test(p)) {
        if (p.includes("\n")) {
          // Each newline starts a paragraph; blank lines are kept.
          const n = (p.match(/\n/g) ?? []).length;
          for (let i = 0; i < n - 1; i++) out.push({ text: "", style: {}, space: false, newline: true });
          pendingNewline = true;
          pendingSpace = false;
        } else pendingSpace = true;
        continue;
      }
      // Glue to the previous word when there was no space (e.g. "{Ranged}." -> "Ranged" + ".").
      const { text: _t, ...style } = s;
      out.push({ text: p, style, space: pendingSpace, newline: pendingNewline });
      pendingSpace = false;
      pendingNewline = false;
    }
  }
  return out;
}

/** The font a styled run is measured in. */
function runFont(font: FontSpec, style: TextStyle): FontSpec {
  if (!style.font && !style.italic) return font;
  return { ...font, family: runFamily(style.font, font.family), italic: font.italic || !!style.italic };
}

/** Break words into lines no wider than `width` at `size`. */
function wrap(ws: Word[], size: number, width: number, font: FontSpec, measure: Measure): Line[] {
  const lines: Line[] = [];
  let cur: Line = { segments: [], offsets: [], width: 0 };
  const spaceW = measure(" ", size, font, false);
  const push = () => {
    lines.push(cur);
    cur = { segments: [], offsets: [], width: 0 };
  };
  for (const w of ws) {
    if (w.newline && (cur.segments.length || lines.length)) push();
    if (!w.text && !w.style.icon) continue;
    const ww = w.style.icon ? iconAdvance(size) : measure(w.text, size, runFont(font, w.style), !!w.style.bold);
    const gap = w.space && cur.segments.length ? spaceW : 0;
    if (cur.segments.length && cur.width + gap + ww > width) {
      push();
      cur.segments.push({ ...w.style, text: w.text });
      cur.offsets.push(0);
      cur.width = ww;
      continue;
    }
    const last = cur.segments[cur.segments.length - 1];
    if (last && sameStyle(last, w.style)) last.text += (gap ? " " : "") + w.text;
    else {
      // The space between two styles is drawn plain, so underlines and
      // strikethroughs stop at the word.
      const plain = sameStyle(w.style, {});
      if (gap && !plain) {
        if (sameStyle(last, {})) last.text += " ";
        else {
          cur.segments.push({ text: " " });
          cur.offsets.push(cur.width);
        }
      }
      cur.segments.push({ ...w.style, text: (gap && plain ? " " : "") + w.text });
      cur.offsets.push(gap && plain ? cur.width : cur.width + gap);
    }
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
