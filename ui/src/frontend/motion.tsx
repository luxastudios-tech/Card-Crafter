// Draws movement in the front end: moving backgrounds, particles, block
// entrances and loops, sprite sheets, scattered copies and built-in scenery.
// Everything is display only and stands still for players who turn
// animations off or whose system asks for less motion.
import { createContext, useContext, useEffect, useMemo, useRef, type CSSProperties, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { BackgroundFit, ButtonStyle, TableBox } from "../api/types";
import { prefersReducedMotion } from "../vfx/play";
import { animationsEnabled } from "../vfx/useTableVisuals";
import type { Anchor, Backdrop, BlockMotion, ParticleKind, Particles, Scatter, SceneryKind, SpriteSheet } from "./motionTypes";

export const motionOn = () => animationsEnabled() && !prefersReducedMotion();

/** The theme's button look, for the movement a button takes from it. */
export const ThemeButton = createContext<ButtonStyle | undefined>(undefined);

/** The classes for a button's movement: its own, else the theme's. */
export function useButtonMotion(style: ButtonStyle | undefined): string {
  const theme = useContext(ThemeButton);
  const hover = style?.hoverMotion ?? theme?.hoverMotion ?? "none";
  const press = style?.pressMotion ?? theme?.pressMotion ?? "none";
  return `${hover !== "none" ? ` fm-hover-${hover}` : ""}${press !== "none" ? ` fm-press-${press}` : ""}`;
}

/** Evenly spread numbers from 0 to 1 that are the same on every draw. */
export function spread(i: number, salt = 0): number {
  const x = Math.sin((i + 1) * 12.9898 + (salt + 1) * 78.233) * 43758.5453;
  return x - Math.floor(x);
}

const vars = (v: Record<string, string | number>) => v as CSSProperties;

// ------------------------------------------------------------ background

const PARTICLE: Record<ParticleKind, { size: number; seconds: number; color: string; way: "fall" | "rise" | "stay" }> = {
  snow: { size: 1.1, seconds: 14, color: "#ffffff", way: "fall" },
  rain: { size: 0.28, seconds: 1.1, color: "#a5d8ff", way: "fall" },
  embers: { size: 0.8, seconds: 9, color: "#ff922b", way: "rise" },
  leaves: { size: 2.4, seconds: 13, color: "#e8890c", way: "fall" },
  petals: { size: 1.7, seconds: 15, color: "#ffc9de", way: "fall" },
  fireflies: { size: 0.8, seconds: 11, color: "#ffe066", way: "stay" },
  bubbles: { size: 2.2, seconds: 12, color: "#c5f6fa", way: "rise" },
  stars: { size: 0.55, seconds: 5, color: "#ffffff", way: "stay" },
};

function ParticlesView({ value: p }: { value: Particles }) {
  const k = PARTICLE[p.kind];
  const count = Math.max(1, Math.min(200, p.count));
  const speed = (p.speed ?? 100) / 100;
  const size = (p.size ?? 100) / 100;
  return (
    <div className={`fm-particles fm-${p.kind} ${k.way}`} aria-hidden style={{ color: p.color ?? k.color }}>
      {Array.from({ length: count }, (_, i) => {
        const seconds = (k.seconds * (0.7 + spread(i, 1) * 0.6)) / speed;
        return (
          <span
            key={i}
            style={vars({
              left: `${spread(i, 2) * 100}%`,
              top: `${k.way === "stay" ? spread(i, 3) * 100 : k.way === "fall" ? -6 : 106}%`,
              "--s": `${(k.size * size * (0.6 + spread(i, 4) * 0.8)).toFixed(2)}cqh`,
              "--sx": `${((spread(i, 5) - 0.5) * 24).toFixed(1)}cqw`,
              animationDuration: `${seconds.toFixed(2)}s`,
              // A negative delay: the scene is already under way when it opens.
              animationDelay: `-${(spread(i, 6) * seconds).toFixed(2)}s`,
              ...(p.assetId ? { backgroundImage: `url("${assetUrl(p.assetId)}")` } : {}),
            })}
            className={p.assetId ? "picture" : undefined}
          />
        );
      })}
    </div>
  );
}

/** What moves behind a screen's blocks: its picture and its particles. */
export function BackdropView({ value, assetId, scene, fit = "cover" }: { value: Backdrop | undefined; assetId?: string; /** The address of a picture Homebrew brings. */ scene?: string; fit?: BackgroundFit }) {
  if (!value) return null;
  const motion = value.motion ?? "none";
  const scroll = motion === "scrollLeft" || motion === "scrollRight";
  const url = scene ? `url("${scene}")` : assetId ? `url("${assetUrl(assetId)}")` : undefined;
  const look: CSSProperties = { backgroundImage: url, backgroundSize: fit === "tile" ? "auto" : fit, backgroundRepeat: fit === "tile" ? "repeat" : "no-repeat" };
  return (
    <div className="fm-backdrop" aria-hidden>
      {url && motion !== "none" && (
        <div className={`fm-back fm-back-${motion}`} style={vars({ "--t": `${value.seconds}s` })}>
          {/* A picture that runs by without end is drawn twice, side by side; the second is turned around so the edges meet. */}
          <div style={look} />
          {scroll && <div style={{ ...look, transform: fit === "tile" ? undefined : "scaleX(-1)" }} />}
        </div>
      )}
      {value.particles && <ParticlesView value={value.particles} />}
    </div>
  );
}

// ------------------------------------------------------------ blocks

const ANCHOR: Record<Anchor, [number, number]> = { center: [0.5, 0.5], top: [0.5, 0], bottom: [0.5, 1], left: [0, 0.5], right: [1, 0.5] };
export const anchorOf = (m: BlockMotion): Anchor => m.anchor ?? (m.loop === "sway" ? "bottom" : "center");

function loopStyle(m: BlockMotion): Record<string, string | number> {
  return { "--t": `${m.loopSeconds ?? 4}s`, "--a": (m.loopAmount ?? 100) / 100 };
}

/** Wraps a block that appears or keeps moving; a block without movement is drawn as it is. */
export function Moving({ motion: m, box, each, children }: { motion: BlockMotion | undefined; box: TableBox; /** The copies inside move by themselves. */ each?: boolean; children: ReactNode }) {
  if (!m) return children;
  const at = (a: Anchor) => `${box.x + box.w * ANCHOR[a][0]}% ${box.y + box.h * ANCHOR[a][1]}%`;
  let out = children;
  if (m.loop && m.loop !== "none" && !each)
    out = (
      <div className={`fm-layer fm-loop-${m.loop}`} style={vars({ ...loopStyle(m), transformOrigin: at(anchorOf(m)) })}>
        {out}
      </div>
    );
  if (m.enter && m.enter !== "none")
    out = (
      <div className={`fm-layer fm-enter fm-enter-${m.enter}`} style={vars({ animationDuration: `${m.enterMs ?? 500}ms`, animationDelay: `${m.enterDelay ?? 0}ms`, transformOrigin: at("center") })}>
        {out}
      </div>
    );
  return out;
}

/** Where frame `i` of a sprite sheet sits, as a background position. */
export function framePosition(s: SpriteSheet, i: number): string {
  const x = i % s.columns;
  const y = Math.floor(i / s.columns);
  return `${s.columns > 1 ? (x / (s.columns - 1)) * 100 : 0}% ${s.rows > 1 ? (y / (s.rows - 1)) * 100 : 0}%`;
}

/** Plays a sprite sheet on an element. `phase` (0 to 1): how far in it starts. */
function useSheet(sheet: SpriteSheet | undefined, phase: number) {
  const ref = useRef<HTMLDivElement>(null);
  const { columns = 1, rows = 1, frames, fps = 12 } = sheet ?? {};
  const on = !!sheet;
  useEffect(() => {
    const el = ref.current;
    if (!on || !el) return;
    const s = { columns, rows, fps };
    const total = Math.max(1, Math.min(frames ?? columns * rows, columns * rows));
    let i = Math.floor(phase * total) % total;
    el.style.backgroundPosition = framePosition(s, i);
    if (total < 2 || !motionOn()) return;
    const timer = setInterval(() => {
      i = (i + 1) % total;
      el.style.backgroundPosition = framePosition(s, i);
    }, 1000 / fps);
    return () => clearInterval(timer);
  }, [on, columns, rows, frames, fps, phase]);
  return ref;
}

/** One picture: still, or playing its sprite sheet. */
function Picture({ assetId, fit, sheet, phase = 0, label, className, style }: { assetId: string; fit: BackgroundFit; sheet?: SpriteSheet; phase?: number; label?: string; className?: string; style?: CSSProperties }) {
  const ref = useSheet(sheet, phase);
  return (
    <div
      ref={ref}
      className={className}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      style={{
        backgroundImage: assetId ? `url("${assetUrl(assetId)}")` : undefined,
        backgroundSize: sheet ? `${sheet.columns * 100}% ${sheet.rows * 100}%` : fit === "tile" ? "auto" : fit,
        backgroundRepeat: !sheet && fit === "tile" ? "repeat" : "no-repeat",
        ...(sheet ? {} : { backgroundPosition: "center" }),
        ...style,
      }}
    />
  );
}

/** An image block: one picture, or many copies moving each at its own moment. */
export function ImageView({ assetId, fit = "cover", sheet, scatter, motion, label, style }: { assetId: string; fit?: BackgroundFit; sheet?: SpriteSheet; scatter?: Scatter; motion?: BlockMotion; label: string; style: CSSProperties }) {
  if (!scatter) return <Picture assetId={assetId} fit={fit} sheet={sheet} label={label} className="front-block" style={style} />;
  const loop = motion?.loop && motion.loop !== "none" ? motion.loop : null;
  const [ax, ay] = ANCHOR[motion ? anchorOf(motion) : "bottom"];
  const n = Math.max(1, Math.min(100, scatter.count));
  return (
    <div className="front-block fm-scatter" role="img" aria-label={label} style={style}>
      {Array.from({ length: n }, (_, i) => {
        const scale = 1 - spread(i, 11) * (scatter.vary / 100);
        const w = scatter.width * scale;
        const along = scatter.anywhere ? spread(i, 12) : n > 1 ? Math.min(1, Math.max(0, (i + (spread(i, 12) - 0.5) * 0.9) / (n - 1))) : 0.5;
        return (
          <div
            key={i}
            className={`fm-copy${loop ? ` fm-loop-${loop}` : ""}`}
            style={vars({
              width: `${w}%`,
              left: `${along * (100 - w)}%`,
              ...(scatter.anywhere ? { height: `${w}%`, top: `${spread(i, 13) * (100 - w)}%` } : { height: `${scale * 100}%`, bottom: 0 }),
              transformOrigin: `${ax * 100}% ${ay * 100}%`,
              ...(motion ? { ...loopStyle(motion), animationDelay: `-${(spread(i, 14) * (motion.loopSeconds ?? 4)).toFixed(2)}s` } : {}),
            })}
          >
            <Picture assetId={assetId} fit="contain" sheet={sheet} phase={spread(i, 15)} className="fm-copy-picture" style={{ backgroundPosition: sheet ? undefined : "bottom", transform: scatter.mirror && spread(i, 16) < 0.5 ? "scaleX(-1)" : undefined }} />
          </div>
        );
      })}
    </div>
  );
}

// ------------------------------------------------------------ scenery

export const SCENERY_COLORS: Record<SceneryKind, [string, string]> = {
  grass: ["#4c9a2a", "#1e5128"],
  trees: ["#2f6b3f", "#153a26"],
  clouds: ["#ffffff", "#d0dcea"],
  water: ["#339af0", "#1864ab"],
  fire: ["#ffd43b", "#f03e3e"],
  fog: ["#dfe6ee", "#aab6c4"],
};

/** Animated scenery drawn as shapes, so it fits any size and needs no picture. */
export function Scenery({ scene, color, color2, amount = 100, speed = 100 }: { scene: SceneryKind; color?: string; color2?: string; amount?: number; speed?: number }) {
  const c1 = color ?? SCENERY_COLORS[scene][0];
  const c2 = color2 ?? SCENERY_COLORS[scene][1];
  const many = (n: number) => Math.max(1, Math.round((n * amount) / 100));
  const slow = 100 / speed;
  const parts = useMemo(() => {
    const move = (cls: string, i: number, seconds: number, a: number, more: Record<string, string | number> = {}) => ({
      className: cls,
      style: vars({ "--t": `${(seconds * slow).toFixed(2)}s`, "--a": a, animationDelay: `-${(spread(i, 21) * seconds * slow).toFixed(2)}s`, ...more }),
    });
    const mix = (i: number, salt: number) => `color-mix(in srgb, ${c1} ${Math.round(spread(i, salt) * 100)}%, ${c2})`;
    switch (scene) {
      case "grass":
        // Back rows first, darker and taller.
        return Array.from({ length: many(120) }, (_, i, ) => {
          const n = many(120);
          const x = (i / n) * 100 + (spread(i, 22) - 0.5) * 3;
          const h = 45 + spread(i, 23) * 50;
          const w = 0.7 + spread(i, 24) * 0.8;
          const lean = (spread(i, 25) - 0.5) * 6;
          return { z: h, el: <path key={i} d={`M${x - w} 101 Q${x + lean * 0.3} ${100 - h * 0.6} ${x + lean} ${100 - h} Q${x + lean * 0.3 + w} ${100 - h * 0.5} ${x + w} 101Z`} fill={mix(i, 26)} {...move("fm-loop-sway", i, 3 + spread(i, 27) * 2, 0.7 + spread(i, 28) * 0.8, { transformOrigin: `${x}px 100px` })} /> };
        })
          .sort((a, b) => b.z - a.z)
          .map((p) => p.el);
      case "trees":
        return Array.from({ length: many(9) }, (_, i) => {
          const n = many(9);
          const x = ((i + 0.5) / n) * 100 + (spread(i, 22) - 0.5) * (60 / n);
          const h = 55 + spread(i, 23) * 42;
          const w = h * 0.16;
          const top = 100 - h;
          const tier = (t: number, k: number) => `M${x} ${top + h * t} L${x + w * k} ${top + h * (t + 0.36)} L${x - w * k} ${top + h * (t + 0.36)}Z`;
          return { z: h, el: (
            <g key={i} fill={mix(i, 26)} {...move("fm-loop-sway", i, 5 + spread(i, 27) * 3, 0.18 + spread(i, 28) * 0.14, { transformOrigin: `${x}px 100px` })}>
              <rect x={x - w * 0.09} y={top + h * 0.8} width={w * 0.18} height={h * 0.22} fill="#4a3426" />
              <path d={tier(0, 0.55) + tier(0.22, 0.8) + tier(0.46, 1)} />
            </g>
          ) };
        })
          .sort((a, b) => b.z - a.z)
          .map((p) => p.el);
      case "clouds":
        return Array.from({ length: many(6) }, (_, i) => {
          const y = 15 + spread(i, 23) * 60;
          const s = 0.6 + spread(i, 24) * 0.8;
          return (
            <g key={i} fill={mix(i, 26)} opacity={0.85} {...move("fm-cross", i, 60 + spread(i, 27) * 50, 1)}>
              <g transform={`translate(0 ${y}) scale(${s})`}>
                <ellipse cx={12} cy={4} rx={12} ry={4.5} />
                <ellipse cx={8} cy={0} rx={5.5} ry={5.5} />
                <ellipse cx={15} cy={-1.5} rx={6.5} ry={7} />
              </g>
            </g>
          );
        });
      case "water":
        return Array.from({ length: Math.min(8, many(4)) }, (_, i, ) => {
          const rows = Math.min(8, many(4));
          const y = (i / rows) * 70 + 6;
          const wave = Array.from({ length: 12 }, (_, k) => `q6.25 -6 12.5 0 t12.5 0${k < 11 ? " " : ""}`).join("");
          return <path key={i} d={`M-50 ${y} ${wave} V101 H-50Z`} fill={`color-mix(in srgb, ${c1} ${Math.round((1 - i / Math.max(1, rows - 1)) * 100)}%, ${c2})`} opacity={0.75} {...move(i % 2 ? "fm-wave back" : "fm-wave", i, 6 + spread(i, 27) * 4, 1)} />;
        });
      case "fire":
        return Array.from({ length: many(14) }, (_, i) => {
          const n = many(14);
          const x = ((i + 0.5) / n) * 100 + (spread(i, 22) - 0.5) * 4;
          const h = 45 + spread(i, 23) * 50;
          const w = Math.max(3, 60 / n) * (0.8 + spread(i, 24) * 0.6);
          return { z: h, el: <path key={i} d={`M${x - w} 101 C${x - w * 1.2} ${100 - h * 0.4} ${x - w * 0.2} ${100 - h * 0.5} ${x} ${100 - h} C${x + w * 0.3} ${100 - h * 0.55} ${x + w * 1.2} ${100 - h * 0.4} ${x + w} 101Z`} fill={`color-mix(in srgb, ${c1} ${Math.round(100 - (h - 45) * 2)}%, ${c2})`} opacity={0.85} {...move("fm-flame", i, 0.7 + spread(i, 27) * 0.7, 1, { transformOrigin: `${x}px 100px` })} /> };
        })
          .sort((a, b) => b.z - a.z)
          .map((p) => p.el);
      case "fog":
        return Array.from({ length: many(7) }, (_, i) => (
          <ellipse key={i} cx={spread(i, 22) * 100} cy={25 + spread(i, 23) * 60} rx={30 + spread(i, 24) * 25} ry={10 + spread(i, 25) * 14} fill={mix(i, 26)} opacity={0.22} {...move("fm-loop-drift", i, 14 + spread(i, 27) * 12, 5)} />
        ));
    }
  }, [scene, c1, c2, amount, slow]);
  return (
    <svg className={`fm-scenery fm-scene-${scene}`} viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
      {parts}
    </svg>
  );
}
