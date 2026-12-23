// Text lines along a circle, inside the <text> element of a text layer.
import type { ReactNode } from "react";
import type { Component } from "../api/types";
import type { Arc } from "./componentLayout";
import type { Line, TextLayout } from "./textLayout";

/** The path of a line's baseline, left to right. Lines share the circle's middle. */
export function arcPath(arc: Arc, cx: number, firstBaseline: number, offset: number): string {
  // The first line's highest point (or lowest, when bent down) is on its baseline.
  const middle = arc.up ? firstBaseline + arc.radius : firstBaseline + arc.sag - arc.radius;
  const r = Math.max(1, arc.up ? arc.radius - offset : arc.radius + offset);
  const dx = r * Math.sin(arc.half);
  const y = middle + (arc.up ? -1 : 1) * r * Math.cos(arc.half);
  return `M ${round(cx - dx)} ${round(y)} A ${round(r)} ${round(r)} 0 0 ${arc.up ? 1 : 0} ${round(cx + dx)} ${round(y)}`;
}
const round = (v: number) => Math.round(v * 100) / 100;

/** The paths the lines follow. They stand before the <text>. */
export function CurvePaths({ arc, c, lay, id, baseline }: { arc: Arc; c: Component; lay: TextLayout; id: string; baseline: number }) {
  return (
    <defs>
      {lay.lines.map((_, i) => (
        <path key={i} id={`${id}-${i}`} d={arcPath(arc, c.x + c.w / 2, baseline, i * lay.lineHeight)} fill="none" />
      ))}
    </defs>
  );
}

/** The lines, inside a <text>. Inline icons are left out: they cannot follow a curve. */
export function CurvedText({ c, lay, id, segment }: { c: Component; lay: TextLayout; id: string; segment: (s: Line["segments"][number], key: number) => ReactNode }) {
  const start = c.font.align === "center" ? "50%" : c.font.align === "end" ? "100%" : "0%";
  return (
    <>
      {lay.lines.map((line, i) => (
        <textPath key={i} href={`#${id}-${i}`} startOffset={start}>
          {line.segments.map((s, j) => (s.icon ? " " : segment(s, j)))}
        </textPath>
      ))}
    </>
  );
}
