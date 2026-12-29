// Draws a card with a template as SVG. The same component is used by the
// template designer, the card editor preview, the card library and image
// export, so a card looks the same everywhere.
import { useEffect, useId, type ReactNode } from "react";
import { ensureFonts, fontAssets, useFontsLoaded } from "./fonts";
import { DEFAULT_TAG_SEPARATOR, MAX_PAINT_COLORS, type Component, type FoilKind, type Shadow, type TemplateData } from "../api/types";
import { gradientVector, ShapeOutline } from "./shapes";
import { SymbolRow } from "./symbols";
import { FoilLayer } from "./foil";
import {
  cardSetOf,
  componentText,
  costEntries,
  elementIds,
  fontFamily,
  imageAsset,
  inlineIcon,
  setCode,
  isVisible,
  keywordNames,
  paintColors,
  rarityIconAsset,
  resolvePaint,
  runFamily,
  type CardLike,
  type RenderContext,
} from "./resolve";
import { applyStyle } from "./gameStyle";
import { layerStyle, livingArt } from "./living";
import { CurvedText, CurvePaths } from "./curvedText";
import { arcOf, layoutInBox, placeText, selfArrange } from "./componentLayout";
import { ICON_GAP, ICON_SIZE, type Line, type Measure, measureText } from "./textLayout";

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
  onDoubleClick?: (e: React.MouseEvent<SVGSVGElement>) => void;
  /** A foil shine over the card (the copy a player owns). */
  foil?: FoilKind | null;
  /** Leave growing boxes at the size they were drawn (designer). */
  asDesigned?: boolean;
}

export function CardSvg({ template: designed, card, ctx, width, className, title, children, showHidden, measure = measureText, styleText, svgRef, onPointerDown, onDoubleClick, foil, asDesigned }: CardSvgProps) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  useFontsLoaded();
  const template = asDesigned ? applyStyle(designed, ctx.snap.rules?.style) : selfArrange(designed, card, ctx.snap, measure);
  useEffect(() => ensureFonts(fontAssets(applyStyle(designed, ctx.snap.rules?.style), card)), [designed, card, ctx.snap.rules?.style]);
  const bgColors = paintColors(template.background, card, ctx.snap);
  const bg = bgColors.length > 1 ? `url(#bg-${uid})` : (bgColors[0] ?? null);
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
      onDoubleClick={onDoubleClick}
      // Text keeps its proportions at every size: lines are broken for the card's full size, and a small card must not cut them off.
      textRendering="geometricPrecision"
      style={{ display: "block", height: "auto" }}
    >
      {styleText && <style>{styleText}</style>}
      <defs>
        {bgColors.length > 1 && <MultiGradient id={`bg-${uid}`} colors={bgColors} angle={90} sharp={false} />}
        <clipPath id={`card-${uid}`}>
          <rect x={0} y={0} width={template.width} height={template.height} rx={template.cornerRadius} />
        </clipPath>
      </defs>
      <g clipPath={`url(#card-${uid})`}>
        {bg && <rect x={0} y={0} width={template.width} height={template.height} fill={bg} />}
        {template.components.map((c) =>
          showHidden || isVisible(c, card, ctx.snap) ? (
            <ComponentView key={c.id} c={c} card={card} ctx={ctx} uid={uid} measure={measure} tagSeparator={template.tagSeparator ?? DEFAULT_TAG_SEPARATOR} dim={showHidden && !isVisible(c, card, ctx.snap)} />
          ) : null,
        )}
        {foil && <FoilLayer template={template} foil={foil} uid={uid} assetHref={ctx.assetHref} />}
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
  tagSeparator: string;
  dim?: boolean;
}

function ComponentView({ c, card, ctx, uid, measure, tagSeparator, dim }: ViewProps) {
  const ids = { grad: `g-${uid}-${c.id}`, strokeGrad: `sg-${uid}-${c.id}`, shadow: `s-${uid}-${c.id}`, mask: `m-${uid}-${c.id}` };
  const extra = c.gradient ? (c.gradient.stops?.length ? c.gradient.stops : c.gradient.to ? [c.gradient.to] : []) : [];
  const fillColors = c.fill ? [...paintColors(c.fill, card, ctx.snap), ...extra.flatMap((p) => paintColors(p, card, ctx.snap))].slice(0, MAX_PAINT_COLORS) : [];
  const angle = c.gradient?.angle ?? 90;
  const sharp = c.gradient?.sharp ?? false;
  const fill = fillColors.length > 1 ? `url(#${ids.grad})` : (fillColors[0] ?? null);
  // A rarity symbol may draw the card's rarity icon instead of its shape.
  const rarityIcon = rarityIconAsset(c, card, ctx.snap);
  const iconShape = c.shape === "custom" || !!rarityIcon;
  const strokeColors = c.strokeWidth > 0 && !iconShape ? paintColors(c.stroke, card, ctx.snap) : [];
  const stroke = strokeColors.length > 1 ? `url(#${ids.strokeGrad})` : (strokeColors[0] ?? null);
  const shadowColor = c.shadow ? resolvePaint(c.shadow.color, card, ctx.snap) : null;
  const cx = c.x + c.w / 2;
  const cy = c.y + c.h / 2;
  const set = c.kind === "setSymbol" ? cardSetOf(card, ctx.snap, c.field) : undefined;
  const iconId = c.kind === "setSymbol" ? (set?.data.iconAssetId ?? null) : (rarityIcon ?? (c.shape === "custom" ? c.shapeAssetId : null));
  const iconHref = iconId ? ctx.assetHref(iconId) : "";

  let box: ReactNode = null;
  if (c.kind === "symbols") {
    // The shape is the repeated symbol, drawn below, not a box around them.
  } else if (c.kind === "setSymbol") {
    // The set's symbol: its silhouette in the fill (for example the card's
    // rarity color), the symbol as it is, or its code when it has none.
    if (iconHref && fill) box = <rect x={c.x} y={c.y} width={c.w} height={c.h} fill={fill} mask={`url(#${ids.mask})`} />;
    else if (iconHref) box = <image href={iconHref} x={c.x} y={c.y} width={c.w} height={c.h} preserveAspectRatio="xMidYMid meet" />;
    else if (set) {
      const code = setCode(set);
      const size = Math.min(c.h * 0.7, (c.w / Math.max(code.length, 1)) * 1.5);
      box = (
        <text x={cx} y={cy} textAnchor="middle" dominantBaseline="central" fontFamily={fontFamily(c.font)} fontWeight={700} fontSize={size} fill={fill ?? set.data.color}>
          {code}
        </text>
      );
    }
  } else if (iconShape) {
    // An uploaded icon: its silhouette filled with the fill, or the icon as it is.
    if (iconHref && fill) box = <rect x={c.x} y={c.y} width={c.w} height={c.h} fill={fill} mask={`url(#${ids.mask})`} />;
    else if (iconHref && c.kind === "shape") box = <image href={iconHref} x={c.x} y={c.y} width={c.w} height={c.h} preserveAspectRatio="xMidYMid meet" />;
  } else if (fill || stroke) {
    box = <ShapeOutline shape={c.shape} x={c.x} y={c.y} w={c.w} h={c.h} radius={c.radius} fill={fill ?? "none"} stroke={stroke ?? undefined} strokeWidth={stroke ? c.strokeWidth : undefined} />;
  }

  let body: ReactNode = null;
  switch (c.kind) {
    case "text":
      body = <TextBlock c={c} text={componentText(c, card, ctx.snap, tagSeparator)} card={card} ctx={ctx} uid={uid} measure={measure} keywords />;
      break;
    case "keywords":
      body = <TextBlock c={c} text={keywordNames(card, c.field, ctx.snap).join(", ")} card={card} ctx={ctx} uid={uid} measure={measure} />;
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
    case "symbols":
      body = <SymbolRow c={c} card={card} ctx={ctx} uid={uid} fill={fill} stroke={stroke} iconHref={c.shape === "custom" ? iconHref : null} measure={measure} />;
      break;
    case "shape":
    case "setSymbol":
      break;
  }
  // The image draws its own frame on top so the border is not covered.
  const frameOnTop = c.kind === "image" && c.shape !== "custom";
  return (
    <g
      data-component={c.id}
      opacity={dim ? c.opacity * 0.35 : c.opacity}
      transform={c.rotation ? `rotate(${c.rotation} ${cx} ${cy})` : undefined}
      style={c.blend ? { mixBlendMode: c.blend } : undefined}
    >
      <defs>
        {fillColors.length > 1 && <MultiGradient id={ids.grad} colors={fillColors} angle={angle} sharp={sharp} />}
        {strokeColors.length > 1 && <MultiGradient id={ids.strokeGrad} colors={strokeColors} angle={angle} sharp={sharp} />}
        {c.shadow && shadowColor && <ShadowFilter id={ids.shadow} shadow={c.shadow} color={shadowColor} />}
        {iconHref && c.kind !== "symbols" && (
          <mask id={ids.mask} maskUnits="userSpaceOnUse" x={c.x} y={c.y} width={c.w} height={c.h} style={{ maskType: "alpha" }}>
            <image href={iconHref} x={c.x} y={c.y} width={c.w} height={c.h} preserveAspectRatio="xMidYMid meet" />
          </mask>
        )}
      </defs>
      <g filter={c.shadow && shadowColor ? `url(#${ids.shadow})` : undefined}>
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
    </g>
  );
}

/** A gradient through several colors: blended, or split into even bands. */
function MultiGradient({ id, colors, angle, sharp }: { id: string; colors: string[]; angle: number; sharp: boolean }) {
  const n = colors.length;
  return (
    <linearGradient id={id} {...gradientVector(angle)}>
      {sharp
        ? colors.flatMap((col, i) => [<stop key={`${i}a`} offset={i / n} stopColor={col} />, <stop key={`${i}b`} offset={(i + 1) / n} stopColor={col} />])
        : colors.map((col, i) => <stop key={i} offset={n === 1 ? 0 : i / (n - 1)} stopColor={col} />)}
    </linearGradient>
  );
}

function ShadowFilter({ id, shadow, color }: { id: string; shadow: Shadow; color: string }) {
  return (
    <filter id={id} x="-50%" y="-50%" width="200%" height="200%" colorInterpolationFilters="sRGB">
      <feDropShadow dx={shadow.x} dy={shadow.y} stdDeviation={shadow.blur / 2} floodColor={color} floodOpacity={shadow.opacity} />
    </filter>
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

function TextBlock({ c, text, card, ctx, uid, measure, keywords }: { c: Component; text: string; card: CardLike; ctx: RenderContext; uid: string; measure: Measure; keywords?: boolean }) {
  if (!text) return null;
  const f = c.font;
  const family = fontFamily(f);
  const lay = layoutInBox(c, text, card, ctx.snap, measure, !!keywords);
  const textColors = paintColors(f.color, card, ctx.snap);
  const textGradId = `tc-${uid}-${c.id}`;
  const color = textColors.length > 1 ? `url(#${textGradId})` : (textColors[0] ?? "#000000");
  const outline = f.outline && f.outlineWidth > 0 ? resolvePaint(f.outline, card, ctx.snap) : null;
  const shadowColor = f.shadow ? resolvePaint(f.shadow.color, card, ctx.snap) : null;
  const shadowId = `ts-${uid}-${c.id}`;
  const arc = arcOf(c);
  const anchor = f.align === "center" ? "middle" : f.align === "end" ? "end" : "start";
  const { x, baseline: lineBaseline, start: lineStart } = placeText(c, lay);
  const segmentSpan = (s: Line["segments"][number], key: number, at?: number) => {
    const deco = [s.underline && "underline", s.strike && "line-through"].filter(Boolean).join(" ");
    if (at === undefined && !s.bold && !s.italic && !deco && !s.font && !s.color) return s.text;
    return (
      <tspan
        key={key}
        x={at}
        fontWeight={s.bold ? 700 : undefined}
        fontStyle={s.italic ? "italic" : undefined}
        fontFamily={s.font ? runFamily(s.font, family) : undefined}
        fill={s.color}
        textDecoration={deco || undefined}
      >
        {s.text}
      </tspan>
    );
  };
  // Inline icons are drawn over the text, in the room the layout left for them.
  const icons = lay.lines.flatMap((line, i) => {
    if (!line.segments.some((sg) => sg.icon)) return [];
    const start = lineStart(line);
    const d = lay.size * ICON_SIZE;
    const y = lineBaseline(i) - lay.size * 0.8;
    return line.segments.flatMap((sg, j) => {
      const icon = sg.icon ? inlineIcon(sg.icon, ctx.snap) : null;
      if (!icon) return [];
      const ix = start + line.offsets[j] + lay.size * ICON_GAP;
      const key = `${i}-${j}`;
      if (icon.assetId) return [<image key={key} href={ctx.assetHref(icon.assetId)} x={ix} y={y} width={d} height={d} preserveAspectRatio="xMidYMid meet" />];
      return [
        <g key={key}>
          <circle cx={ix + d / 2} cy={y + d / 2} r={d / 2} fill={icon.color} />
          <text x={ix + d / 2} y={y + d / 2 + d * 0.19} textAnchor="middle" fontSize={d * 0.55} fontWeight={700} fontFamily={family} fill="#ffffff">
            {icon.label.slice(0, 1).toUpperCase()}
          </text>
        </g>,
      ];
    });
  });
  return (
    <>
    {textColors.length > 1 && (
      <defs>
        <MultiGradient id={textGradId} colors={textColors} angle={90} sharp={false} />
      </defs>
    )}
    {f.shadow && shadowColor && (
      <defs>
        <ShadowFilter id={shadowId} shadow={f.shadow} color={shadowColor} />
      </defs>
    )}
    {arc && <CurvePaths arc={arc} c={c} lay={lay} id={`arc-${uid}-${c.id}`} baseline={lineBaseline(0)} />}
    <text
      filter={f.shadow && shadowColor ? `url(#${shadowId})` : undefined}
      stroke={outline ?? undefined}
      strokeWidth={outline ? f.outlineWidth * 2 : undefined}
      strokeLinejoin={outline ? "round" : undefined}
      paintOrder={outline ? "stroke" : undefined}
      letterSpacing={f.letterSpacing || undefined}
      fontFamily={family}
      fontSize={lay.size}
      fontWeight={f.weight}
      fontStyle={f.italic ? "italic" : undefined}
      fill={color}
      textAnchor={anchor}
      xmlSpace="preserve"
    >
      {arc ? (
        <CurvedText c={c} lay={lay} id={`arc-${uid}-${c.id}`} segment={segmentSpan} />
      ) : (
        lay.lines.map((line, i) => {
        const baseline = lineBaseline(i);
        if (!line.segments.some((sg) => sg.icon)) {
          return (
            <tspan key={i} x={x} y={baseline}>
              {line.segments.map((sg, j) => segmentSpan(sg, j))}
            </tspan>
          );
        }
        // A line with icons is placed from its left end, and the text after
        // each icon starts where the layout measured it, leaving room for the icon.
        const start = lineStart(line);
        return (
          <tspan key={i} x={start} y={baseline} textAnchor="start">
            {line.segments.map((sg, j) => (sg.icon ? null : segmentSpan(sg, j, line.segments[j - 1]?.icon ? start + line.offsets[j] : undefined)))}
          </tspan>
        );
      })
      )}
    </text>
    {arc ? null : icons}
    </>
  );
}

/** What stands in for the artwork a card does not have, where the game's style brings one. */
function Painting({ c, card, painting, uid }: { c: Component; card: CardLike; painting: NonNullable<RenderContext["painting"]>; uid: string }) {
  const p = painting(card);
  const clip = `paint-${uid}-${c.id}`;
  const w = c.w * p.zoom;
  const h = c.h * p.zoom;
  return (
    <>
      <clipPath id={clip}>
        <ShapeOutline shape={c.shape === "custom" ? "rect" : c.shape} x={c.x} y={c.y} w={c.w} h={c.h} radius={c.radius} />
      </clipPath>
      <g clipPath={`url(#${clip})`}>
        <image href={p.url} x={c.x - (w - c.w) * p.x} y={c.y - (h - c.h) * p.y} width={w} height={h} preserveAspectRatio="xMidYMid slice" transform={p.flip ? `translate(${2 * c.x + c.w} 0) scale(-1 1)` : undefined} />
      </g>
    </>
  );
}

function ImageBlock({ c, card, ctx, uid }: { c: Component; card: CardLike; ctx: RenderContext; uid: string }) {
  const asset = imageAsset(c, card);
  if (!asset) return c.imageField && ctx.painting ? <Painting c={c} card={card} painting={ctx.painting} uid={uid} /> : null;
  const crop = card.layout?.[c.id]?.crop ?? c.crop;
  const clip = `img-${uid}-${c.id}`;
  // At most to the middle, so something of the picture always shows.
  const soft = c.shape === "custom" && !c.shapeAssetId ? 0 : Math.min(c.softEdge ?? 0, c.w * 0.4, c.h * 0.4);
  const zw = c.w * crop.zoom;
  const zh = c.h * crop.zoom;
  const x = c.x - (zw - c.w) * crop.x;
  const y = c.y - (zh - c.h) * crop.y;
  const align = `x${crop.x < 0.34 ? "Min" : crop.x > 0.66 ? "Max" : "Mid"}Y${crop.y < 0.34 ? "Min" : crop.y > 0.66 ? "Max" : "Mid"}`;
  const par = c.fit === "stretch" ? "none" : `${align} ${c.fit === "cover" ? "slice" : "meet"}`;
  const box = { x, y, width: zw, height: zh, preserveAspectRatio: par };
  const cut = {
    clipPath: c.shape !== "custom" && !soft ? `url(#${clip})` : undefined,
    mask: soft ? `url(#${clip}-soft)` : c.shape === "custom" && c.shapeAssetId ? `url(#m-${uid}-${c.id})` : undefined,
  };
  const living = livingArt(c, card);
  return (
    <>
      {soft > 0 && (
        <defs>
          <filter id={`${clip}-blur`} filterUnits="userSpaceOnUse" x={c.x - soft} y={c.y - soft} width={c.w + soft * 2} height={c.h + soft * 2}>
            <feGaussianBlur stdDeviation={soft / 2.5} />
          </filter>
          <mask id={`${clip}-soft`} maskUnits="userSpaceOnUse" x={c.x} y={c.y} width={c.w} height={c.h} style={{ maskType: "alpha" }}>
            <g filter={`url(#${clip}-blur)`}>
              {c.shape === "custom" ? (
                <image href={ctx.assetHref(c.shapeAssetId!)} x={c.x + soft} y={c.y + soft} width={c.w - soft * 2} height={c.h - soft * 2} preserveAspectRatio="xMidYMid meet" />
              ) : (
                <ShapeOutline shape={c.shape} x={c.x + soft} y={c.y + soft} w={c.w - soft * 2} h={c.h - soft * 2} radius={Math.max(0, c.radius - soft)} fill="#ffffff" />
              )}
            </g>
          </mask>
        </defs>
      )}
      {c.shape !== "custom" && !soft && (
        <clipPath id={clip}>
          <ShapeOutline shape={c.shape} x={c.x} y={c.y} w={c.w} h={c.h} radius={c.radius} />
        </clipPath>
      )}
      {living ? (
        <g {...cut}>
          {[{ assetId: asset, move: living.move }, ...living.layers].map((l, i) => (
            <g key={i} className="living-layer" style={layerStyle(c, l.move)}>
              <image href={ctx.assetHref(l.assetId)} {...box} />
            </g>
          ))}
        </g>
      ) : (
        <image href={ctx.assetHref(asset)} {...box} {...cut} />
      )}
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
  // Repeat: one symbol per point for every cost (up to 10); Number: always one symbol with the amount.
  const style = c.costStyle ?? "auto";
  const maxRepeat = style === "repeat" ? 10 : style === "number" ? 0 : 4;
  for (const e of entries) {
    if (typeof e.amount === "string") {
      // X: one symbol with the X in it (grey for "any", like a generic cost).
      symbols.push({ key: e.key, color: e.color, icon: null, label: `${e.label} X`, text: "X" });
    } else if ((style === "repeat" || elemental) && e.key !== "any" && e.amount >= 1 && e.amount <= maxRepeat) {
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
