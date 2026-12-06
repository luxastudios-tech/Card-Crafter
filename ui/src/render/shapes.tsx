// Shape outlines for components: rectangles, ellipses, polygons and badge
// silhouettes, all scaled to the component's box.
import type { SVGProps } from "react";
import type { ShapeKind } from "../api/types";

export const SHAPE_LABELS: Record<ShapeKind, string> = {
  rect: "Rectangle",
  ellipse: "Ellipse",
  triangle: "Triangle",
  diamond: "Diamond",
  hexagon: "Hexagon",
  octagon: "Octagon",
  star: "Star",
  shield: "Shield",
  heart: "Heart",
  banner: "Banner",
  custom: "Custom icon",
};

const pts = (p: [number, number][]) => `M${p.map(([a, b]) => `${round(a)},${round(b)}`).join(" L")} Z`;
const round = (n: number) => Math.round(n * 100) / 100;

/** SVG path data for polygon and badge shapes; null for rect, ellipse and custom. */
export function shapePath(shape: ShapeKind, x: number, y: number, w: number, h: number): string | null {
  const cx = x + w / 2;
  const cy = y + h / 2;
  switch (shape) {
    case "triangle":
      return pts([[cx, y], [x + w, y + h], [x, y + h]]);
    case "diamond":
      return pts([[cx, y], [x + w, cy], [cx, y + h], [x, cy]]);
    case "hexagon":
      return pts([[cx, y], [x + w, y + h / 4], [x + w, y + (3 * h) / 4], [cx, y + h], [x, y + (3 * h) / 4], [x, y + h / 4]]);
    case "octagon": {
      const kx = w * 0.29;
      const ky = h * 0.29;
      return pts([[x + kx, y], [x + w - kx, y], [x + w, y + ky], [x + w, y + h - ky], [x + w - kx, y + h], [x + kx, y + h], [x, y + h - ky], [x, y + ky]]);
    }
    case "star": {
      const p: [number, number][] = [];
      for (let i = 0; i < 10; i++) {
        const a = -Math.PI / 2 + (i * Math.PI) / 5;
        const r = i % 2 === 0 ? 0.5 : 0.2;
        p.push([cx + Math.cos(a) * w * r, y + h * 0.53 + Math.sin(a) * h * r * 1.05]);
      }
      return pts(p);
    }
    case "shield":
      return `M${x},${y} H${x + w} V${round(y + h * 0.45)} Q${x + w},${round(y + h * 0.82)} ${cx},${y + h} Q${x},${round(y + h * 0.82)} ${x},${round(y + h * 0.45)} Z`;
    case "heart": {
      const X = (u: number) => round(x + u * w);
      const Y = (v: number) => round(y + v * h);
      return `M${X(0.5)},${Y(1)} C${X(0.18)},${Y(0.78)} ${X(0)},${Y(0.56)} ${X(0)},${Y(0.3)} C${X(0)},${Y(0.12)} ${X(0.14)},${Y(0)} ${X(0.28)},${Y(0)} C${X(0.39)},${Y(0)} ${X(0.47)},${Y(0.07)} ${X(0.5)},${Y(0.16)} C${X(0.53)},${Y(0.07)} ${X(0.61)},${Y(0)} ${X(0.72)},${Y(0)} C${X(0.86)},${Y(0)} ${X(1)},${Y(0.12)} ${X(1)},${Y(0.3)} C${X(1)},${Y(0.56)} ${X(0.82)},${Y(0.78)} ${X(0.5)},${Y(1)} Z`;
    }
    case "banner": {
      const n = Math.min(h * 0.35, w * 0.2);
      return pts([[x, y], [x + w, y], [x + w - n, cy], [x + w, y + h], [x, y + h], [x + n, cy]]);
    }
    default:
      return null;
  }
}

/** The outline as an SVG element, for drawing or clipping. Custom shapes fall back to a rectangle. */
export function ShapeOutline({ shape, x, y, w, h, radius, ...rest }: { shape: ShapeKind; x: number; y: number; w: number; h: number; radius: number } & SVGProps<SVGElement>) {
  const props = rest as Record<string, unknown>;
  if (shape === "ellipse") return <ellipse cx={x + w / 2} cy={y + h / 2} rx={w / 2} ry={h / 2} {...props} />;
  const d = shapePath(shape, x, y, w, h);
  if (d) return <path d={d} strokeLinejoin="round" {...props} />;
  return <rect x={x} y={y} width={w} height={h} rx={radius} {...props} />;
}

/** Gradient end points (objectBoundingBox units) for an angle in degrees. */
export function gradientVector(angle: number) {
  const a = (angle * Math.PI) / 180;
  const dx = Math.cos(a) / 2;
  const dy = Math.sin(a) / 2;
  return { x1: round(0.5 - dx), y1: round(0.5 - dy), x2: round(0.5 + dx), y2: round(0.5 + dy) };
}
