// Draws a card with a template as SVG. The same component is used by the
// template designer, the card editor preview, the card library and image
// export, so a card looks the same everywhere.
import { useEffect, useId, type ReactNode } from "react";
import { ensureFonts, fontAssets, useFontsLoaded } from "./fonts";
import type { Component, TemplateData } from "../api/types";
import {
  componentText,
  costEntries,
  elementIds,
  fontFamily,
  imageAsset,
  isVisible,
  keywordNames,
  keywordSegments,
  resolvePaint,
  type CardLike,
  type RenderContext,
} from "./resolve";
import { layoutText, type Measure, measureText } from "./textLayout";

export interface CardSvgProps {
  template: TemplateData;
  card: CardLike;
  ctx: RenderContext;
  /** CSS width; the height follows the template's proportions. */
  width?: number | string;
  className?: string;
  title?: string;
  /** Drawn on top, in template coordinates (designer selection handles). */
  children?: ReactNode;
  /** Show components hidden by their own setting or rules (designer). */
  showHidden?: boolean;
  measure?: Measure;
  /** Extra <style> content (embedded fonts when exporting). */
  styleText?: string;
  svgRef?: React.Ref<SVGSVGElement>;
  onPointerDown?: (e: React.PointerEvent<SVGSVGElement>) => void;
}

export function CardSvg({ template, card, ctx, width, className, title, children, showHidden, measure = measureText, styleText, svgRef, onPointerDown }: CardSvgProps) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  useFontsLoaded();
  useEffect(() => ensureFonts(fontAssets(template)), [template]);
  const bg = resolvePaint(template.background, card, ctx.snap);
  return (
    <svg
      ref={svgRef}
      xmlns="http://www.w3.org/2000/svg"
      xmlnsXlink="http://www.w3.org/1999/xlink"
      viewBox={`0 0 ${template.width} ${template.height}`}
      width={width}
      className={className}
      role="img"
      aria-label={title ?? card.name}
      onPointerDown={onPointerDown}
      style={{ display: "block", height: "auto" }}
    >
      {styleText && <style>{styleText}</style>}
      <defs>
        <clipPath id={`card-${uid}`}>
          <rect x={0} y={0} width={template.width} height={template.height} rx={template.cornerRadius} />
        </clipPath>
      </defs>
      <g clipPath={`url(#card-${uid})`}>
        {bg && <rect x={0} y={0} width={template.width} height={template.height} fill={bg} />}
        {template.components.map((c) =>
          showHidden || isVisible(c, card, ctx.snap) ? (
            <ComponentView key={c.id} c={c} card={card} ctx={ctx} uid={uid} measure={measure} dim={showHidden && !isVisible(c, card, ctx.snap)} />
          ) : null,
        )}
      </g>
      {children}
    </svg>
  );
}

interface ViewProps {
  c: Component;
  card: CardLike;
  ctx: RenderContext;
  uid: string;
  measure: Measure;
  dim?: boolean;
}

function ComponentView({ c, card, ctx, uid, measure, dim }: ViewProps) {
  const fill = resolvePaint(c.fill, card, ctx.snap);
  const stroke = c.strokeWidth > 0 ? resolvePaint(c.stroke, card, ctx.snap) : null;
  const cx = c.x + c.w / 2;
  const cy = c.y + c.h / 2;
  const box =
    fill || stroke ? (
      c.shape === "ellipse" ? (
        <ellipse cx={cx} cy={cy} rx={c.w / 2} ry={c.h / 2} fill={fill ?? "none"} stroke={stroke ?? undefined} strokeWidth={stroke ? c.strokeWidth : undefined} />
      ) : (
        <rect x={c.x} y={c.y} width={c.w} height={c.h} rx={c.radius} fill={fill ?? "none"} stroke={stroke ?? undefined} strokeWidth={stroke ? c.strokeWidth : undefined} />
      )
    ) : null;

  let body: ReactNode = null;
  switch (c.kind) {
    case "text":
      body = <TextBlock c={c} text={componentText(c, card, ctx.snap)} card={card} ctx={ctx} measure={measure} keywords />;
      break;
    case "keywords":
      body = <TextBlock c={c} text={keywordNames(card, c.field, ctx.snap).join(", ")} card={card} ctx={ctx} measure={measure} />;
      break;
    case "image":
      body = <ImageBlock c={c} card={card} ctx={ctx} uid={uid} />;
      break;
    case "elementIcons":
      body = <IconRow c={c} card={card} ctx={ctx} />;
      break;
    case "cost":
      body = <CostRow c={c} card={card} ctx={ctx} />;
      break;
    case "shape":
      break;
  }
  // The image draws its own frame on top so the border is not covered.
  const frameOnTop = c.kind === "image";
  return (
    <g
      data-component={c.id}
      opacity={dim ? c.opacity * 0.35 : c.opacity}
      transform={c.rotation ? `rotate(${c.rotation} ${cx} ${cy})` : undefined}
    >
      {frameOnTop ? (
        <>
          {fill && box && <g>{withoutStroke(box)}</g>}
          {body}
          {stroke && box && <g>{withoutFill(box)}</g>}
        </>
      ) : (
        <>
          {box}
          {body}
        </>
      )}
    </g>
  );
}

function withoutStroke(el: ReactNode): ReactNode {
  const e = el as React.ReactElement<Record<string, unknown>>;
  return { ...e, props: { ...e.props, stroke: undefined, strokeWidth: undefined } } as ReactNode;
}
function withoutFill(el: ReactNode): ReactNode {
  const e = el as React.ReactElement<Record<string, unknown>>;
  return { ...e, props: { ...e.props, fill: "none" } } as ReactNode;
}

function TextBlock({ c, text, card, ctx, measure, keywords }: { c: Component; text: string; card: CardLike; ctx: RenderContext; measure: Measure; keywords?: boolean }) {
  if (!text) return null;
  const f = c.font;
  const size = card.layout?.[c.id]?.fontSize ?? f.size;
  const family = fontFamily(f);
  const pad = c.padding;
  const w = c.w - pad * 2;
  const h = c.h - pad * 2;
  const segments = keywords ? keywordSegments(text, ctx.snap) : [{ text, bold: false }];
  const lay = layoutText(
    segments,
    { size, minSize: Math.min(f.minSize, size), autoShrink: f.autoShrink, lineHeight: f.lineHeight, width: w, height: h, font: { family, weight: f.weight, italic: f.italic }, uppercase: f.uppercase },
    measure,
  );
  const color = resolvePaint(f.color, card, ctx.snap) ?? "#000000";
  const total = lay.lines.length * lay.lineHeight;
  const top = c.y + pad + (f.valign === "center" ? (h - total) / 2 : f.valign === "end" ? h - total : 0);
  const anchor = f.align === "center" ? "middle" : f.align === "end" ? "end" : "start";
  const x = f.align === "center" ? c.x + c.w / 2 : f.align === "end" ? c.x + c.w - pad : c.x + pad;
  return (
    <text
      fontFamily={family}
      fontSize={lay.size}
      fontWeight={f.weight}
      fontStyle={f.italic ? "italic" : undefined}
      fill={color}
      textAnchor={anchor}
      xmlSpace="preserve"
    >
      {lay.lines.map((line, i) => (
        <tspan key={i} x={x} y={top + i * lay.lineHeight + (lay.lineHeight - lay.size) / 2 + lay.size * 0.8}>
          {line.segments.map((s, j) =>
            s.bold ? (
              <tspan key={j} fontWeight={700}>
                {s.text}
              </tspan>
            ) : (
              s.text
            ),
          )}
        </tspan>
      ))}
    </text>
  );
}

function ImageBlock({ c, card, ctx, uid }: { c: Component; card: CardLike; ctx: RenderContext; uid: string }) {
  const asset = imageAsset(c, card);
  if (!asset) return null;
  const crop = card.layout?.[c.id]?.crop ?? c.crop;
  const clip = `img-${uid}-${c.id}`;
  const zw = c.w * crop.zoom;
  const zh = c.h * crop.zoom;
  const x = c.x - (zw - c.w) * crop.x;
  const y = c.y - (zh - c.h) * crop.y;
  const align = `x${crop.x < 0.34 ? "Min" : crop.x > 0.66 ? "Max" : "Mid"}Y${crop.y < 0.34 ? "Min" : crop.y > 0.66 ? "Max" : "Mid"}`;
  const par = c.fit === "stretch" ? "none" : `${align} ${c.fit === "cover" ? "slice" : "meet"}`;
  return (
    <>
      <clipPath id={clip}>
        {c.shape === "ellipse" ? <ellipse cx={c.x + c.w / 2} cy={c.y + c.h / 2} rx={c.w / 2} ry={c.h / 2} /> : <rect x={c.x} y={c.y} width={c.w} height={c.h} rx={c.radius} />}
      </clipPath>
      <image href={ctx.assetHref(asset)} x={x} y={y} width={zw} height={zh} preserveAspectRatio={par} clipPath={`url(#${clip})`} />
    </>
  );
}

function rowStart(c: Component, total: number): number {
  return c.font.align === "center" ? c.x + (c.w - total) / 2 : c.font.align === "end" ? c.x + c.w - total : c.x;
}

function Symbol({ x, y, d, color, icon, label, ctx, text, textColor, family }: { x: number; y: number; d: number; color: string; icon: string | null; label: string; ctx: RenderContext; text?: string; textColor: string; family: string }) {
  return (
    <g>
      {icon ? (
        <image href={ctx.assetHref(icon)} x={x} y={y} width={d} height={d} preserveAspectRatio="xMidYMid meet">
          <title>{label}</title>
        </image>
      ) : (
        <circle cx={x + d / 2} cy={y + d / 2} r={d / 2} fill={color} stroke="#ffffff" strokeWidth={Math.max(1, d * 0.06)}>
          <title>{label}</title>
        </circle>
      )}
      {(text ?? (!icon ? label.slice(0, 1).toUpperCase() : "")) && (
        <text x={x + d / 2} y={y + d / 2 + d * 0.19} textAnchor="middle" fontSize={d * 0.55} fontWeight={700} fontFamily={family} fill={textColor} stroke={icon ? "#000000" : undefined} strokeWidth={icon ? d * 0.03 : undefined}>
          {text ?? label.slice(0, 1).toUpperCase()}
        </text>
      )}
    </g>
  );
}

function IconRow({ c, card, ctx }: { c: Component; card: CardLike; ctx: RenderContext }) {
  const ids = elementIds(card, ctx.snap, c.field);
  const els = ids.map((id) => ctx.snap.elements.find((e) => e.id === id)).filter((e) => !!e);
  if (!els.length) return null;
  const d = c.h;
  const gap = d * 0.2;
  const total = els.length * d + (els.length - 1) * gap;
  const x0 = rowStart(c, total);
  const family = fontFamily(c.font);
  const tc = resolvePaint(c.font.color, card, ctx.snap) ?? "#ffffff";
  return (
    <>
      {els.map((e, i) => (
        <Symbol key={e.id} x={x0 + i * (d + gap)} y={c.y} d={d} color={e.data.color} icon={e.data.iconAssetId} label={e.name} ctx={ctx} textColor={tc} family={family} />
      ))}
    </>
  );
}

function CostRow({ c, card, ctx }: { c: Component; card: CardLike; ctx: RenderContext }) {
  const entries = costEntries(card, c.field, ctx.snap);
  if (!entries.length) return null;
  const d = c.h;
  const gap = d * 0.12;
  const family = fontFamily(c.font);
  const tc = resolvePaint(c.font.color, card, ctx.snap) ?? "#ffffff";
  // Element costs repeat the element's symbol (up to 4); larger amounts and
  // the generic amount show one symbol with the number.
  const symbols: { key: string; color: string; icon: string | null; label: string; text?: string }[] = [];
  const elemental = c.field ? ctx.snap.cardTypes.find((t) => t.id === card.cardTypeId)?.data.fields.find((f) => f.id === c.field)?.kind === "elementCost" : entries.some((e) => e.key === "any") || entries.every((e) => ctx.snap.elements.some((x) => x.id === e.key));
  for (const e of entries) {
    if (elemental && e.key !== "any" && e.amount >= 1 && e.amount <= 4) {
      for (let i = 0; i < e.amount; i++) symbols.push({ key: `${e.key}-${i}`, color: e.color, icon: e.iconAssetId, label: e.label, text: e.iconAssetId ? "" : undefined });
    } else {
      symbols.push({ key: e.key, color: e.color, icon: e.iconAssetId, label: e.label, text: String(e.amount) });
    }
  }
  const total = symbols.length * d + (symbols.length - 1) * gap;
  const x0 = rowStart(c, total);
  return (
    <>
      {symbols.map((s, i) => (
        <Symbol key={s.key} x={x0 + i * (d + gap)} y={c.y} d={d} color={s.color} icon={s.icon} label={s.label} text={s.text} ctx={ctx} textColor={tc} family={family} />
      ))}
    </>
  );
}
