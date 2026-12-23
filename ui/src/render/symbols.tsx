// A number drawn as repeated symbols: four stars for Level 4. The symbol is
// the component's own shape (or icon) with its fill and border.
import type { ReactNode } from "react";
import { DEFAULT_SYMBOLS, type Component } from "../api/types";
import { fontFamily, resolvePaint, symbolCount, type CardLike, type RenderContext } from "./resolve";
import { ShapeOutline } from "./shapes";
import type { Measure } from "./textLayout";

export interface SymbolPlace {
  x: number;
  y: number;
  d: number;
}

/**
 * Where `count` symbols go in the component's box: in a line along its longer
 * side, as large as the shorter side allows, smaller when they would not fit.
 */
export function placeSymbols(c: Pick<Component, "x" | "y" | "w" | "h"> & { font: Pick<Component["font"], "align"> }, count: number, gap: number): SymbolPlace[] {
  if (count < 1) return [];
  const across = c.w >= c.h;
  const long = across ? c.w : c.h;
  const short = across ? c.h : c.w;
  const d = Math.min(short, long / (count + (count - 1) * gap));
  const step = d * (1 + gap);
  const total = d + step * (count - 1);
  const lead = c.font.align === "center" ? (long - total) / 2 : c.font.align === "end" ? long - total : 0;
  const side = (short - d) / 2;
  return Array.from({ length: count }, (_, i) => (across ? { x: c.x + lead + i * step, y: c.y + side, d } : { x: c.x + side, y: c.y + lead + i * step, d }));
}

export function SymbolRow({
  c,
  card,
  ctx,
  uid,
  fill,
  stroke,
  iconHref,
  measure,
}: {
  c: Component;
  card: CardLike;
  ctx: RenderContext;
  uid: string;
  fill: string | null;
  stroke: string | null;
  /** The symbol's picture when the shape is an uploaded icon ("" when it is missing), else null. */
  iconHref: string | null;
  measure: Measure;
}) {
  const value = symbolCount(card, c.field, ctx.snap);
  if (value === null) return null;
  const style = { ...DEFAULT_SYMBOLS, ...(c.symbols ?? {}) };
  const max = Math.max(1, style.max);

  const draw = (places: SymbolPlace[], paint: string | null, border: string | null, part: string): ReactNode => {
    if (!places.length) return null;
    if (iconHref !== null) {
      if (!iconHref) return null;
      const icons = places.map((p, i) => <image key={i} href={iconHref} x={p.x} y={p.y} width={p.d} height={p.d} preserveAspectRatio="xMidYMid meet" />);
      if (!paint) return <g key={part}>{icons}</g>;
      const id = `sym-${uid}-${c.id}-${part}`;
      return (
        <g key={part}>
          <mask id={id} maskUnits="userSpaceOnUse" x={c.x} y={c.y} width={c.w} height={c.h} style={{ maskType: "alpha" }}>
            {icons}
          </mask>
          <g mask={`url(#${id})`}>
            {places.map((p, i) => (
              <rect key={i} x={p.x} y={p.y} width={p.d} height={p.d} fill={paint} />
            ))}
          </g>
        </g>
      );
    }
    // Half of the border is outside the outline: draw inside it so
    // neighboring symbols and the edge of the box stay clear.
    return (
      <g key={part}>
        {places.map((p, i) => {
          const sw = border ? Math.min(c.strokeWidth, p.d / 4) : 0;
          return <ShapeOutline key={i} shape={c.shape} x={p.x + sw / 2} y={p.y + sw / 2} w={p.d - sw} h={p.d - sw} radius={Math.min(c.radius, p.d / 2)} fill={paint ?? "none"} stroke={border ?? undefined} strokeWidth={border ? sw : undefined} />;
        })}
      </g>
    );
  };

  if (value === "X" || value > max) {
    // One symbol and the number beside it.
    const text = String(value);
    const across = c.w >= c.h;
    const font = { family: fontFamily(c.font), weight: c.font.weight, italic: c.font.italic };
    const short = Math.min(c.w, c.h);
    const room = across ? c.w : c.h;
    const textW = (d: number) => measure(text, d * 0.8, font, false);
    // Beside the symbol in a row, under it in a column.
    let d = short;
    const need = across ? d * 1.15 + textW(d) : d * 2;
    if (need > room) d *= room / need;
    const total = across ? d * 1.15 + textW(d) : d * 2;
    const lead = c.font.align === "center" ? (room - total) / 2 : c.font.align === "end" ? room - total : 0;
    const p = across ? { x: c.x + lead, y: c.y + (c.h - d) / 2, d } : { x: c.x + (c.w - d) / 2, y: c.y + lead, d };
    return (
      <>
        {draw([p], fill, stroke, "on")}
        <text
          x={across ? p.x + d * 1.15 : c.x + c.w / 2}
          y={across ? p.y + d * 0.78 : p.y + d * 1.78}
          textAnchor={across ? "start" : "middle"}
          fontFamily={font.family}
          fontSize={d * 0.8}
          fontWeight={font.weight}
          fontStyle={font.italic ? "italic" : undefined}
          fill={resolvePaint(c.font.color, card, ctx.snap) ?? "#000000"}
        >
          {text}
        </text>
      </>
    );
  }

  const empty = style.empty ? resolvePaint(style.empty, card, ctx.snap) : null;
  const places = placeSymbols(c, empty ? max : value, style.gap);
  return (
    <>
      {empty && draw(places.slice(value), empty, stroke, "off")}
      {draw(places.slice(0, value), fill, stroke, "on")}
    </>
  );
}
