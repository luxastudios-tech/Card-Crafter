// How a text component's text falls in its box: the same measuring the card
// drawing uses, for checks that need the answer without drawing.
import type { Component, SetupSnapshot, TemplateData } from "../api/types";
import { DEFAULT_TAG_SEPARATOR } from "../api/types";
import { componentText, fontFamily, isVisible, keywordNames, keywordSegments, type CardLike } from "./resolve";
import { layoutText, measureText, type Measure, type TextLayout } from "./textLayout";

/** Lay out `text` in the component's box, with the card's own text size when it has one. */
export function layoutInBox(c: Component, text: string, card: CardLike, snap: SetupSnapshot, measure: Measure, keywords: boolean): TextLayout {
  const f = c.font;
  const size = card.layout?.[c.id]?.fontSize ?? f.size;
  return layoutText(
    keywords ? keywordSegments(text, snap) : [{ text }],
    {
      size,
      minSize: Math.min(f.minSize, size),
      autoShrink: f.autoShrink,
      lineHeight: f.lineHeight,
      width: c.w - c.padding * 2,
      height: c.h - c.padding * 2,
      font: { family: fontFamily(f), weight: f.weight, italic: f.italic },
      uppercase: f.uppercase,
      letterSpacing: f.letterSpacing,
    },
    measure,
  );
}

/**
 * The shown text layers whose text runs out of their box, even at their
 * smallest size. Text that only runs into the padding still looks right.
 */
export function overflowing(t: TemplateData, card: CardLike, snap: SetupSnapshot, measure: Measure = measureText): Component[] {
  return t.components.filter((c) => {
    if ((c.kind !== "text" && c.kind !== "keywords") || !isVisible(c, card, snap)) return false;
    const text = c.kind === "text" ? componentText(c, card, snap, t.tagSeparator ?? DEFAULT_TAG_SEPARATOR) : keywordNames(card, c.field, snap).join(", ");
    if (!text) return false;
    const lay = layoutInBox(c, text, card, snap, measure, c.kind === "text");
    return lay.overflow && (lay.lines.length * lay.lineHeight > c.h + 0.5 || lay.lines.some((l) => l.width > c.w - c.padding + 0.5));
  });
}
