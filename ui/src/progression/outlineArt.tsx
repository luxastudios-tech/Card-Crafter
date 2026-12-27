// The outline around a player's picture, drawn over its edge. The box it is
// put in must be round, `position: relative` and as large as the picture.
import { useId, type CSSProperties, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import { motionOn } from "../frontend/motion";
import type { Look, Outline, OutlineShape } from "./goalTypes";
import { outlineOf } from "./goals";

const R = 50;
/** The drawing's own box, larger than the avatar (as `.outline-art`), so that a glow is not cut off. */
const BOX = 180;
const round = (n: number) => Math.round(n * 100) / 100;
/** `n` copies of a drawing made at the top of the circle. */
const around = (n: number, draw: (i: number) => ReactNode) => Array.from({ length: n }, (_, i) => <g key={i} transform={`rotate(${round((360 / n) * i)})`}>{draw(i)}</g>);
/** An even number of pieces, each about `size` long. */
const fit = (size: number) => Math.max(6, 2 * Math.round((Math.PI * R) / size));

/** What each shape draws around the middle, with the fills `a`, `b` and `metal`. */
function drawing(shape: OutlineShape, w: number, c: { a: string; b: string; metal: string; dark: string }): ReactNode {
  const ring = (r: number, width: number, stroke: string) => <circle r={round(r)} fill="none" stroke={stroke} strokeWidth={round(width)} />;
  const band = (r: number, width: number, stroke: string) => (
    <>
      {ring(r, width + 1.2, c.dark)}
      {ring(r, width, stroke)}
    </>
  );
  switch (shape) {
    case "solid":
      return band(R, w, c.a);
    case "metal":
      return (
        <>
          {band(R, w, c.metal)}
          {ring(R + w * 0.32, w * 0.1, "#fff8")}
          {ring(R - w * 0.36, w * 0.12, "#0006")}
        </>
      );
    case "double":
      return (
        <>
          {band(R + w * 0.32, w * 0.36, c.a)}
          {band(R - w * 0.32, w * 0.24, c.b)}
        </>
      );
    case "beads":
      return (
        <>
          {band(R, w * 0.3, c.a)}
          {around(fit(w * 1.08), (i) => (
            <>
              <circle cy={-R} r={round(w * (i % 2 ? 0.36 : 0.5))} fill={i % 2 ? c.a : c.b} stroke={c.dark} strokeWidth="0.5" />
              <circle cx={round(-w * 0.13)} cy={round(-R - w * 0.15)} r={round(w * 0.11)} fill="#fffc" />
            </>
          ))}
        </>
      );
    case "rope":
      return (
        <>
          {ring(R, w * 0.92, c.dark)}
          {around(fit(w * 0.56), (i) => (
            <ellipse cy={-R} rx={round(w * 0.6)} ry={round(w * 0.25)} transform={`rotate(-48 0 ${-R})`} fill={i % 2 ? c.b : c.a} stroke={c.dark} strokeWidth="0.4" />
          ))}
        </>
      );
    case "rays":
      return (
        <>
          {around(fit(w * 1.05), (i) => (
            <path d={`M${round(-w * 0.36)} ${-R} L0 ${round(-R - w * (i % 2 ? 0.85 : 1.6))} L${round(w * 0.36)} ${-R}Z`} fill={i % 2 ? c.b : c.a} stroke={c.dark} strokeWidth="0.5" />
          ))}
          {band(R - w * 0.1, w * 0.42, c.metal)}
        </>
      );
    case "flames":
      return (
        <>
          {around(fit(w * 1.35), (i) => {
            const h = w * [1.75, 1.05, 1.45, 0.85, 1.6, 1.2][i % 6];
            // A tongue leans to one side and curls back at its tip.
            const tongue = (k: number, fill: string) => {
              const x = (n: number) => round(n * w * k);
              const y = (n: number) => round(-R + w * 0.2 - n * h * k);
              return <path d={`M${x(-0.95)} ${y(0)} C${x(-0.95)} ${y(0.38)} ${x(-0.3)} ${y(0.5)} ${x(-0.42)} ${y(1)} C${x(0.15)} ${y(0.86)} ${x(0.42)} ${y(0.6)} ${x(0.36)} ${y(0.4)} C${x(0.56)} ${y(0.46)} ${x(0.62)} ${y(0.56)} ${x(0.6)} ${y(0.68)} C${x(0.98)} ${y(0.4)} ${x(0.95)} ${y(0.14)} ${x(0.95)} ${y(0)}Z`} fill={fill} />;
            };
            return (
              <>
                {tongue(1, c.a)}
                {tongue(0.6, c.b)}
              </>
            );
          })}
          {band(R - w * 0.12, w * 0.36, c.metal)}
        </>
      );
    case "laurel": {
      const leaf = `M0 0 C${round(-w * 0.62)} ${round(-w * 0.42)} ${round(-w * 0.45)} ${round(-w * 1.25)} 0 ${round(-w * 1.65)} C${round(w * 0.45)} ${round(-w * 1.25)} ${round(w * 0.62)} ${round(-w * 0.42)} 0 0Z`;
      // Two branches that rise from the bottom and leave the top open.
      const n = Math.max(6, Math.round(150 / (w * 1.25)));
      const branch = Array.from({ length: n }, (_, i) => {
        const at = 176 - (i * 146) / (n - 1);
        return (
          <g key={i} transform={`rotate(${round(at)}) translate(0 ${-R})`}>
            {[-28, -112].map((turn) => (
              <g key={turn} transform={`rotate(${turn})`}>
                <path d={leaf} fill={turn === -28 ? c.a : c.metal} stroke={c.dark} strokeWidth="0.45" />
                <path d={`M0 ${round(-w * 0.2)} V${round(-w * 1.3)}`} stroke="#fff7" strokeWidth="0.45" />
              </g>
            ))}
          </g>
        );
      });
      return (
        <>
          {band(R, w * 0.26, c.metal)}
          <g>{branch}</g>
          <g transform="scale(-1 1)">{branch}</g>
          <circle cy={R} r={round(w * 0.42)} fill={c.b} stroke={c.dark} strokeWidth="0.5" />
        </>
      );
    }
    case "gems":
      return (
        <>
          {band(R, w * 0.6, c.metal)}
          {ring(R + w * 0.17, w * 0.08, "#fff8")}
          {around(8, (i) => {
            const s = w * (i % 2 ? 0.55 : 0.95);
            return (
              <g transform={`translate(0 ${-R})`}>
                <path d={`M0 ${round(-s * 1.25)} L${round(s)} 0 L0 ${round(s * 1.25)} L${round(-s)} 0Z`} fill={c.metal} stroke={c.dark} strokeWidth="0.6" />
                <path d={`M0 ${round(-s * 0.95)} L${round(s * 0.74)} 0 L0 ${round(s * 0.95)} L${round(-s * 0.74)} 0Z`} fill={c.b} />
                <path d={`M0 ${round(-s * 0.95)} L0 0 L${round(-s * 0.74)} 0Z`} fill="#fff9" />
                <path d={`M0 ${round(s * 0.95)} L0 0 L${round(s * 0.74)} 0Z`} fill="#0005" />
              </g>
            );
          })}
        </>
      );
  }
}

export function OutlineArt({ look }: { look: Pick<Look, "color" | "outline" | "assetId"> }) {
  const id = useId().replace(/[^\w-]/g, "");
  const o: Outline = outlineOf(look);
  const moves = motionOn() && o.motion !== "none" ? ` ${o.motion}` : "";
  const cls = `outline-art${o.glow ? " glow" : ""}${moves}`;
  const style = { "--outline": look.color } as CSSProperties;
  if (look.assetId)
    return (
      <span className={cls} style={style} aria-hidden>
        <img src={assetUrl(look.assetId)} alt="" draggable={false} style={{ width: `${(o.scale / BOX) * 100}%`, height: `${(o.scale / BOX) * 100}%` }} />
      </span>
    );
  const url = (n: string) => `url(#${id}${n})`;
  const shade = (n: string, color: string) => (
    <linearGradient id={id + n} x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" style={{ stopColor: `color-mix(in srgb, ${color} 72%, #fff)` }} />
      <stop offset="0.5" style={{ stopColor: color }} />
      <stop offset="1" style={{ stopColor: `color-mix(in srgb, ${color} 72%, #000)` }} />
    </linearGradient>
  );
  return (
    <span className={cls} style={style} aria-hidden>
      <svg viewBox={`${-BOX / 2} ${-BOX / 2} ${BOX} ${BOX}`}>
        <defs>
          {shade("a", look.color)}
          {shade("b", o.color2)}
          {/* Light falls on it from two sides, as on a real ring. */}
          <linearGradient id={`${id}m`} gradientUnits="userSpaceOnUse" x1="-42" y1="-42" x2="42" y2="42">
            {[o.color2, look.color, `color-mix(in srgb, ${look.color} 55%, #000)`, o.color2, look.color, `color-mix(in srgb, ${look.color} 50%, #000)`, o.color2].map((color, i) => (
              <stop key={i} offset={round(i / 6)} style={{ stopColor: color }} />
            ))}
          </linearGradient>
        </defs>
        {drawing(o.shape, o.width, { a: o.shape === "solid" ? look.color : url("a"), b: url("b"), metal: url("m"), dark: "#0a0d12b0" })}
      </svg>
    </span>
  );
}
