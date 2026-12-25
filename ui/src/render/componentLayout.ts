// How a text component's text falls in its box: the same measuring the card
// drawing uses, for checks that need the answer without drawing.
import type { Component, SetupSnapshot, TemplateData } from "../api/types";
import { DEFAULT_TAG_SEPARATOR } from "../api/types";
import { componentText, fontFamily, isVisible, keywordNames, keywordSegments, type CardLike } from "./resolve";
import { applyStyle } from "./gameStyle";
import { layoutText, measureText, type Line, type Measure, type TextLayout } from "./textLayout";

/** The circle a curved text follows: its ends sit at the box's sides. */
export interface Arc {
  radius: number;
  /** Up in the middle. */
  up: boolean;
  /** Half the angle it spans, in radians. */
  half: number;
  /** How much lower (or higher) the ends are than the middle. */
  sag: number;
  length: number;
}
export function arcOf(c: Component): Arc | null {
  const curve = c.font.curve ?? 0;
  const width = c.w - c.padding * 2;
  if (Math.abs(curve) < 1 || width <= 0) return null;
  const half = (Math.abs(curve) * Math.PI) / 360;
  const radius = width / 2 / Math.sin(half);
  return { radius, up: curve > 0, half, sag: radius * (1 - Math.cos(half)), length: radius * half * 2 };
}

/** Lay out `text` in the component's box, with the card's own text size when it has one. */
export function layoutInBox(c: Component, text: string, card: CardLike, snap: SetupSnapshot, measure: Measure, keywords: boolean): TextLayout {
  const f = c.font;
  const arc = arcOf(c);
  const size = card.layout?.[c.id]?.fontSize ?? f.size;
  return layoutText(
    keywords ? keywordSegments(text, snap) : [{ text }],
    {
      size,
      minSize: Math.min(f.minSize, size),
      autoShrink: f.autoShrink,
      lineHeight: f.lineHeight,
      width: arc ? arc.length : c.w - c.padding * 2,
      height: c.h - c.padding * 2,
      font: { family: fontFamily(f), weight: f.weight, italic: f.italic },
      uppercase: f.uppercase,
      letterSpacing: f.letterSpacing,
    },
    measure,
  );
}

/** Where laid out text stands in the component's box, before any rotation. */
export function placeText(c: Component, lay: TextLayout) {
  const { align, valign } = c.font;
  const pad = c.padding;
  const room = c.h - pad * 2;
  const total = lay.lines.length * lay.lineHeight + (arcOf(c)?.sag ?? 0);
  const top = c.y + pad + (valign === "center" ? (room - total) / 2 : valign === "end" ? room - total : 0);
  /** The point every line is aligned to. */
  const x = align === "center" ? c.x + c.w / 2 : align === "end" ? c.x + c.w - pad : c.x + pad;
  return {
    x,
    baseline: (line: number) => top + line * lay.lineHeight + (lay.lineHeight - lay.size) / 2 + lay.size * 0.8,
    /** The left end of a line. */
    start: (line: Line) => (align === "center" ? x - line.width / 2 : align === "end" ? x - line.width : x),
  };
}

/** The text a text or keywords component draws. */
export const textOf = (c: Component, card: CardLike, snap: SetupSnapshot, tagSeparator: string) =>
  c.kind === "text" ? componentText(c, card, snap, tagSeparator) : keywordNames(card, c.field, snap).join(", ");

/** The height a growing box takes for this card. */
export function grownHeight(c: Component, card: CardLike, snap: SetupSnapshot, tagSeparator: string, measure: Measure): number {
  const g = c.grow!;
  const text = isVisible(c, card, snap) ? textOf(c, card, snap, tagSeparator) : "";
  if (!text) return g.min;
  const lay = layoutInBox({ ...c, h: g.max }, text, card, snap, measure, c.kind === "text");
  return Math.min(g.max, Math.max(g.min, lay.lines.length * lay.lineHeight + (arcOf(c)?.sag ?? 0) + c.padding * 2));
}

/**
 * The template as it is drawn: its style colors and fonts filled in, and
 * every growing text box as high as this card's text, and
 * the components beside it moved, shrunk or stretched to make room. Templates
 * that use neither come back as they are.
 */
export function selfArrange(doc: TemplateData, card: CardLike, snap: SetupSnapshot, measure: Measure = measureText): TemplateData {
  const t = applyStyle(doc, snap.rules?.style);
  const boxes = t.components.filter((c) => c.grow && (c.kind === "text" || c.kind === "keywords"));
  if (!boxes.length) return t;
  const separator = t.tagSeparator ?? DEFAULT_TAG_SEPARATOR;
  const columns = columnsOf(boxes);
  const edges = new Map(t.components.map((c) => [c.id, { top: new EdgeMove(), bottom: new EdgeMove() }]));
  for (const c of boxes) {
    const by = grownHeight(c, card, snap, separator, measure) - c.h;
    const down = c.grow!.direction !== "up";
    const far = down ? "bottom" : "top";
    const near = down ? "top" : "bottom";
    const column = columns.get(c.id)!;
    edges.get(c.id)![far].add(down, column, by);
    for (const o of c.grow!.others ?? []) {
      const e = edges.get(o.id);
      if (!e || o.id === c.id) continue;
      if (o.how !== "stretch") e[near].add(down, column, by);
      if (o.how !== "shrink") e[far].add(down, column, by);
    }
  }
  return {
    ...t,
    components: t.components.map((c) => {
      const e = edges.get(c.id)!;
      const top = e.top.total();
      const bottom = e.bottom.total();
      return top || bottom ? { ...c, y: c.y + top, h: Math.max(0, c.h - top + bottom) } : c;
    }),
  };
}

/**
 * How far one edge moves. Boxes above one another add up; of boxes side by
 * side, only the one that grows the most counts.
 */
class EdgeMove {
  private down = new Map<number, number>();
  private up = new Map<number, number>();
  add(down: boolean, column: number, by: number) {
    const m = down ? this.down : this.up;
    m.set(column, (m.get(column) ?? 0) + by);
  }
  total() {
    const most = (m: Map<number, number>) => (m.size ? Math.max(...m.values()) : 0);
    return most(this.down) - most(this.up);
  }
}

/** Boxes that lie above one another share a column number. */
function columnsOf(boxes: Component[]): Map<string, number> {
  const out = new Map<string, number>();
  let right = -Infinity;
  let column = 0;
  for (const c of [...boxes].sort((a, b) => a.x - b.x)) {
    if (c.x >= right - 1) column++;
    right = Math.max(right, c.x + c.w);
    out.set(c.id, column);
  }
  return out;
}

/**
 * The shown text layers whose text runs out of their box, even at their
 * smallest size. Text that only runs into the padding still looks right.
 */
export function overflowing(doc: TemplateData, card: CardLike, snap: SetupSnapshot, measure: Measure = measureText): Component[] {
  const t = selfArrange(doc, card, snap, measure);
  return t.components.filter((c) => {
    if ((c.kind !== "text" && c.kind !== "keywords") || !isVisible(c, card, snap)) return false;
    const text = textOf(c, card, snap, t.tagSeparator ?? DEFAULT_TAG_SEPARATOR);
    if (!text) return false;
    const lay = layoutInBox(c, text, card, snap, measure, c.kind === "text");
    return lay.overflow && (lay.lines.length * lay.lineHeight > c.h + 0.5 || lay.lines.some((l) => l.width > (arcOf(c)?.length ?? c.w - c.padding) + 0.5));
  });
}
