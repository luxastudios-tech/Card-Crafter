// Foil shine drawn on top of a card. Foil belongs to the copy a player owns
// (pulled from a pack), never to the card itself, so the same card can be
// drawn plain, as an art foil (over the picture), a full-art foil (over the
// whole card) or a frame foil (over everything except the picture).
// Display only: SVG gradients and patterns, animated with SMIL when the
// foil has a speed and the person allows motion.
import { createContext, useContext } from "react";
import type { FoilKind, TemplateData } from "../api/types";
import { gradientVector } from "./shapes";

/** Which foil a card on the table shows: by card id and owner seat. */
export type FoilLookup = (cardId: string, owner: number | null) => FoilKind | undefined;
export const FoilContext = createContext<FoilLookup | null>(null);
export const useFoilLookup = () => useContext(FoilContext);

/** The picture windows of a template: image components bound to a card field. */
export function artWindows(t: TemplateData) {
  return t.components.filter((c) => c.kind === "image" && !!c.imageField);
}

const reducedMotion = () => typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export function FoilLayer({ template, foil, uid, assetHref }: { template: TemplateData; foil: FoilKind; uid: string; assetHref: (id: string) => string }) {
  const { width: W, height: H } = template;
  const look = foil.look;
  const colors = look.colors.length ? look.colors : ["#ffffff"];
  const id = (k: string) => `foil-${k}-${uid}`;
  const v = gradientVector(look.angle);
  const moving = look.speed > 0 && !reducedMotion();
  const dur = `${look.speed}s`;
  const windows = artWindows(template);
  // Rainbow stops, repeated so the sweep wraps smoothly. It moves one whole
  // gradient along its own direction, so it neither stands still nor jumps.
  const stops = [...colors, ...colors, colors[0]];
  const sweep = (
    <linearGradient id={id("sweep")} x1={v.x1} y1={v.y1} x2={v.x2} y2={v.y2} spreadMethod="repeat" gradientUnits="objectBoundingBox">
      {stops.map((c, i) => (
        <stop key={i} offset={i / (stops.length - 1)} stopColor={c} />
      ))}
      {moving && <animateTransform attributeName="gradientTransform" type="translate" from="0 0" to={`${v.x2 - v.x1} ${v.y2 - v.y1}`} dur={dur} repeatCount="indefinite" />}
    </linearGradient>
  );
  const spacing = Math.max(6, Math.round(Math.min(W, H) / 40));
  const lines = (
    <pattern id={id("lines")} width={spacing} height={spacing} patternUnits="userSpaceOnUse" patternTransform={`rotate(${look.angle})`}>
      <rect width={spacing} height={spacing} fill="transparent" />
      <rect width={Math.max(1, spacing / 4)} height={spacing} fill="#ffffff" opacity={0.9} />
    </pattern>
  );
  const dots = Array.from({ length: 14 }, (_, i) => ({ x: ((i * 37) % 100) / 100, y: ((i * 61) % 100) / 100, r: 1 + (i % 3) }));
  const cell = Math.max(40, Math.round(Math.min(W, H) / 5));
  const sparkle = (
    <pattern id={id("sparkle")} width={cell} height={cell} patternUnits="userSpaceOnUse">
      {dots.map((d, i) => (
        <circle key={i} cx={d.x * cell} cy={d.y * cell} r={d.r * (cell / 60)} fill={colors[i % colors.length]}>
          {moving && <animate attributeName="opacity" values="0;1;0" dur={dur} begin={`${(i / dots.length) * look.speed}s`} repeatCount="indefinite" />}
        </circle>
      ))}
    </pattern>
  );
  const texture = look.textureAssetId ? (
    <pattern id={id("tex")} width={cell * 2} height={cell * 2} patternUnits="userSpaceOnUse">
      <image href={assetHref(look.textureAssetId)} width={cell * 2} height={cell * 2} preserveAspectRatio="xMidYMid slice" />
    </pattern>
  ) : null;
  // Where the shine goes: the picture, the whole card, or all but the picture.
  const area = foil.area;
  const clip =
    area === "art" && windows.length > 0 ? (
      <clipPath id={id("clip")}>
        {windows.map((c) => (
          <rect key={c.id} x={c.x} y={c.y} width={c.w} height={c.h} rx={c.radius} />
        ))}
      </clipPath>
    ) : null;
  const mask =
    area === "frame" && windows.length > 0 ? (
      <mask id={id("mask")} maskUnits="userSpaceOnUse" x={0} y={0} width={W} height={H}>
        <rect x={0} y={0} width={W} height={H} fill="#fff" />
        {windows.map((c) => (
          <rect key={c.id} x={c.x} y={c.y} width={c.w} height={c.h} rx={c.radius} fill="#000" />
        ))}
      </mask>
    ) : null;
  const layer = (fill: string, opacity: number, blend: string) => <rect x={0} y={0} width={W} height={H} fill={fill} opacity={opacity} style={{ mixBlendMode: blend as React.CSSProperties["mixBlendMode"] }} />;
  const o = Math.max(0, Math.min(1, look.intensity));
  return (
    <g className={`foil foil-${area} foil-${look.pattern}`} data-foil={foil.id} pointerEvents="none" clipPath={clip ? `url(#${id("clip")})` : undefined} mask={mask ? `url(#${id("mask")})` : undefined}>
      <defs>
        {sweep}
        {lines}
        {sparkle}
        {texture}
        {clip}
        {mask}
      </defs>
      {(look.pattern === "rainbow" || look.pattern === "holo") && layer(`url(#${id("sweep")})`, o, "color-dodge")}
      {look.pattern === "holo" && layer(`url(#${id("lines")})`, o * 0.35, "overlay")}
      {look.pattern === "lines" && (
        <>
          {layer(`url(#${id("sweep")})`, o * 0.5, "soft-light")}
          {layer(`url(#${id("lines")})`, o * 0.6, "overlay")}
        </>
      )}
      {look.pattern === "sparkle" && (
        <>
          {layer(`url(#${id("sweep")})`, o * 0.3, "soft-light")}
          {layer(`url(#${id("sparkle")})`, Math.min(1, o * 1.6), "screen")}
        </>
      )}
      {texture && layer(`url(#${id("tex")})`, o * 0.6, "overlay")}
    </g>
  );
}

export const FOIL_AREA_LABELS: Record<FoilKind["area"], string> = {
  art: "Art foil (over the picture)",
  full: "Full-art foil (the whole card)",
  frame: "Frame foil (all but the picture)",
};

export const FOIL_PATTERN_LABELS: Record<FoilKind["look"]["pattern"], string> = {
  rainbow: "Rainbow sheen",
  sparkle: "Sparkle",
  lines: "Lines",
  holo: "Holo",
};

export function newFoilKind(area: FoilKind["area"] = "art"): FoilKind {
  const id = typeof crypto !== "undefined" && "randomUUID" in crypto ? crypto.randomUUID() : `foil-${Date.now().toString(36)}`;
  return {
    id,
    name: area === "art" ? "Art foil" : area === "full" ? "Full-art foil" : "Frame foil",
    area,
    weight: 1,
    look: { pattern: "rainbow", colors: ["#ff6b6b", "#ffd43b", "#69db7c", "#4dabf7", "#b197fc"], intensity: 0.45, angle: 120, speed: 4, textureAssetId: null },
  };
}
