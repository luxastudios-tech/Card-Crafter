// The design checker: looks for cards that are hard to read or would print
// badly. It measures with the same layout the drawing uses and works out the
// colors behind a text from the layers below it, so nothing has to be drawn.
// Warnings only: what is a mistake is for the creator to say.
import { DEFAULT_TAG_SEPARATOR, MAX_PAINT_COLORS, type Card, type Component, type SetupSnapshot, type TemplateData } from "../api/types";
import { backOf, backSideCard } from "../render/back";
import { arcOf, layoutInBox, overflowing, placeText, selfArrange, textOf } from "../render/componentLayout";
import { livingArt } from "../render/living";
import { costEntries, elementIds, imageAsset, isVisible, paintColors, resolvePaint, templateForCard, type CardLike } from "../render/resolve";
import { gradientVector } from "../render/shapes";
import { measureText, type Measure, type TextLayout } from "../render/textLayout";
import { versionCard, versionsOf } from "../render/versions";

export type DesignKind = "small" | "cut" | "contrast" | "empty" | "edge";

/** Card units to an inch: a 750 × 1050 card prints 2.5 × 3.5 inches large. */
const PER_INCH = 300;
export const points = (size: number) => (size * 72) / PER_INCH;
/** Closer to the edge than 2 mm: a cut that is a little off takes text away. */
const EDGE = (2 / 25.4) * PER_INCH;
/** Light against dark, 1 to 21. Below 3 even large letters are hard to read. */
const MIN_CONTRAST = 3;

export interface DesignProblem {
  kind: DesignKind;
  component: Component;
  /** small: the text's size in points. contrast: how far apart the colors are (1 to 21). edge: the distance in millimeters. */
  value?: number;
}

// ------------------------------------------------------------ colors

export type Rgb = [number, number, number];
type Rgba = [number, number, number, number];

export function parseColor(s: string): Rgba | null {
  const m = /^#([0-9a-f]{3,8})$/i.exec(s.trim());
  if (!m || ![3, 4, 6, 8].includes(m[1].length)) return null;
  const h = m[1].length < 6 ? [...m[1]].map((x) => x + x).join("") : m[1];
  const at = (i: number) => parseInt(h.slice(i, i + 2), 16);
  return [at(0), at(2), at(4), h.length === 8 ? at(6) / 255 : 1];
}

function luminance([r, g, b]: Rgb): number {
  const f = (v: number) => {
    const x = v / 255;
    return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

/** How far apart two colors are in lightness: 1 (the same) to 21 (black on white). */
export function contrast(a: Rgb, b: Rgb): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

const mix = (a: number, b: number, t: number) => a + (b - a) * t;
const lay = (under: Rgb, [r, g, b, a]: Rgba): Rgb => [mix(under[0], r, a), mix(under[1], g, a), mix(under[2], b, a)];

/** The color of a fill at a point of its box (0 to 1 each way). */
function fillAt(colors: string[], angle: number, sharp: boolean, u: number, v: number): Rgba | null {
  const list = colors.map(parseColor);
  if (list.some((c) => !c)) return null;
  const all = list as Rgba[];
  if (all.length === 1) return all[0];
  const { x1, y1, x2, y2 } = gradientVector(angle);
  const t = Math.max(0, Math.min(1, (u - x1) * (x2 - x1) + (v - y1) * (y2 - y1)));
  if (sharp) return all[Math.min(all.length - 1, Math.floor(t * all.length))];
  const at = t * (all.length - 1);
  const i = Math.min(all.length - 2, Math.floor(at));
  return all[i].map((c, k) => mix(c, all[i + 1][k], at - i)) as Rgba;
}

// ------------------------------------------------------------ pictures

/** A picture made small, to read colors from. */
export interface Swatch {
  /** The real picture's size. */
  width: number;
  height: number;
  /** The small copy's size and its pixels, four numbers each. */
  w: number;
  h: number;
  data: ArrayLike<number>;
}
export type Swatches = Map<string, Swatch | null>;

/** The color of a picture drawn like `ImageBlock` draws it, at a point of the card. */
function pictureAt(c: Component, card: CardLike, s: Swatch, x: number, y: number): Rgba {
  const crop = card.layout?.[c.id]?.crop ?? c.crop;
  const [zw, zh] = [c.w * crop.zoom, c.h * crop.zoom];
  let [left, top, w, h] = [c.x - (zw - c.w) * crop.x, c.y - (zh - c.h) * crop.y, zw, zh];
  if (c.fit !== "stretch") {
    const k = c.fit === "cover" ? Math.max(zw / s.width, zh / s.height) : Math.min(zw / s.width, zh / s.height);
    const side = (p: number) => (p < 0.34 ? 0 : p > 0.66 ? 1 : 0.5);
    [w, h] = [s.width * k, s.height * k];
    left += (zw - w) * side(crop.x);
    top += (zh - h) * side(crop.y);
  }
  const [u, v] = [(x - left) / w, (y - top) / h];
  if (u < 0 || u >= 1 || v < 0 || v >= 1) return [0, 0, 0, 0];
  const i = (Math.floor(v * s.h) * s.w + Math.floor(u * s.w)) * 4;
  return [s.data[i], s.data[i + 1], s.data[i + 2], s.data[i + 3] / 255];
}

// ------------------------------------------------------------ what lies where

type Point = [number, number];

/** A point turned with a component (or, with `back`, into its own upright box). */
function turned(c: Component, [x, y]: Point, back = false): Point {
  if (!c.rotation) return [x, y];
  const a = ((back ? -c.rotation : c.rotation) * Math.PI) / 180;
  const [cx, cy] = [c.x + c.w / 2, c.y + c.h / 2];
  const [dx, dy] = [x - cx, y - cy];
  return [cx + dx * Math.cos(a) - dy * Math.sin(a), cy + dx * Math.sin(a) + dy * Math.cos(a)];
}

/** Whether a point is in a component's shape. Badge shapes count as their middle part. */
function inside(c: Component, x: number, y: number): boolean {
  const [u, v] = [(x - c.x) / c.w, (y - c.y) / c.h];
  if (!(u >= 0 && u <= 1 && v >= 0 && v <= 1)) return false;
  const [dx, dy] = [Math.abs(u - 0.5) * 2, Math.abs(v - 0.5) * 2];
  switch (c.shape) {
    case "ellipse":
      return dx * dx + dy * dy <= 1;
    case "diamond":
      return dx + dy <= 1;
    case "triangle":
      return dx <= v;
    case "hexagon":
      return dy <= 1 - dx / 2;
    case "octagon":
      return dx + dy <= 1.42;
    case "star":
      return dx * dx + dy * dy <= 0.25;
    case "shield":
    case "heart":
      return v < 0.5 || dx <= 1.6 * (1 - v) + 0.1;
    default:
      return true;
  }
}

const fillColors = (c: Component, card: CardLike, snap: SetupSnapshot): string[] => {
  if (!c.fill) return [];
  const extra = c.gradient ? (c.gradient.stops?.length ? c.gradient.stops : c.gradient.to ? [c.gradient.to] : []) : [];
  return [...paintColors(c.fill, card, snap), ...extra.flatMap((p) => paintColors(p, card, snap))].slice(0, MAX_PAINT_COLORS);
};

/** Pictures that draw a component's layers, from back to front. */
function picturesOf(c: Component, card: CardLike): string[] {
  const a = c.kind === "image" ? imageAsset(c, card) : null;
  return a ? [a, ...(livingArt(c, card)?.layers ?? []).map((l) => l.assetId)] : [];
}

/** Layers whose color behind a text can not be told without drawing them. */
const unclear = (c: Component) => !!c.blend || c.shape === "custom" || (c.kind === "shape" && !!c.rarityIcon);

/**
 * The color behind a point, made by `layers` (from the bottom up). Null when
 * it can not be told: a picture that is not known, or a layer that blends.
 */
function behind(t: TemplateData, layers: Component[], card: CardLike, snap: SetupSnapshot, pictures: Swatches, p: Point): Rgb | null {
  const back = paintColors(t.background, card, snap);
  let color: Rgb = [255, 255, 255];
  if (back.length) {
    const c = fillAt(back, 90, false, p[0] / t.width, p[1] / t.height);
    if (!c) return null;
    color = lay(color, c);
  }
  for (const c of layers) {
    const [x, y] = turned(c, p, true);
    if (c.kind === "symbols" || c.kind === "setSymbol" || !inside(c, x, y)) continue;
    const fill = fillColors(c, card, snap);
    const pics = picturesOf(c, card);
    if (unclear(c)) {
      if (fill.length || pics.length || c.shapeAssetId) return null;
      continue;
    }
    if (fill.length) {
      const f = fillAt(fill, c.gradient?.angle ?? 90, c.gradient?.sharp ?? false, (x - c.x) / c.w, (y - c.y) / c.h);
      if (!f) return null;
      color = lay(color, [f[0], f[1], f[2], f[3] * c.opacity]);
    }
    for (const id of pics) {
      const s = pictures.get(id);
      if (!s) return null;
      const q = pictureAt(c, card, s, x, y);
      color = lay(color, [q[0], q[1], q[2], q[3] * c.opacity]);
    }
  }
  return color;
}

// ------------------------------------------------------------ one side

interface Drawn {
  c: Component;
  text: string;
  lay: TextLayout;
}

/** The text layers a card shows, laid out, and every layer it shows. */
function drawn(designed: TemplateData, card: CardLike, snap: SetupSnapshot, measure: Measure) {
  const t = selfArrange(designed, card, snap, measure);
  const shown = t.components.filter((c) => c.opacity > 0 && isVisible(c, card, snap));
  const texts = shown.flatMap((c): Drawn[] => {
    if (c.kind !== "text" && c.kind !== "keywords") return [];
    const text = textOf(c, card, snap, t.tagSeparator ?? DEFAULT_TAG_SEPARATOR);
    return text.trim() ? [{ c, text, lay: layoutInBox(c, text, card, snap, measure, c.kind === "text") }] : [];
  });
  return { t, shown, texts };
}

const overlap = (a: Component, b: Component) => {
  // Turned boxes are taken by the circle around them.
  const box = (c: Component) => {
    const r = Math.hypot(c.w, c.h) / 2;
    return c.rotation ? { x: c.x + c.w / 2 - r, y: c.y + c.h / 2 - r, w: r * 2, h: r * 2 } : c;
  };
  const [p, q] = [box(a), box(b)];
  return p.x < q.x + q.w && q.x < p.x + p.w && p.y < q.y + q.h && q.y < p.y + p.h;
};

/** The pictures that lie behind a text, whose colors `checkSide` needs. */
export function picturesNeeded(designed: TemplateData, card: CardLike, snap: SetupSnapshot, measure: Measure = measureText): string[] {
  const { shown, texts } = drawn(designed, card, snap, measure);
  const out = new Set<string>();
  shown.forEach((c, i) => {
    const pics = picturesOf(c, card);
    if (pics.length && texts.some((x) => shown.indexOf(x.c) > i && overlap(x.c, c))) pics.forEach((p) => out.add(p));
  });
  return [...out];
}

/** Points in the middle of the letters, with the color those letters have. */
function letterPoints({ c, lay }: Drawn, own: string[]): { at: Point; colors: string[] }[] {
  const place = placeText(c, lay);
  return lay.lines.flatMap((line, i) => {
    const start = place.start(line);
    const y = place.baseline(i) - lay.size * 0.3;
    return line.segments.flatMap((s, j) => {
      const width = (line.offsets[j + 1] ?? line.width) - line.offsets[j];
      if (s.icon || !s.text.trim() || width <= 0) return [];
      const n = Math.max(1, Math.min(8, Math.ceil(width / (lay.size * 2))));
      return Array.from({ length: n }, (_, k) => ({ at: turned(c, [start + line.offsets[j] + (width * (k + 0.5)) / n, y]), colors: s.color ? [s.color] : own }));
    });
  });
}

/** The contrast of a text that is hard to read, else null. */
function poorContrast(d: Drawn, t: TemplateData, below: Component[], card: CardLike, snap: SetupSnapshot, pictures: Swatches): number | null {
  const { c } = d;
  // Curved text runs beside its lines; a see-through one shows what is behind it anyway.
  if (arcOf(c) || c.blend) return null;
  const f = c.font;
  const own = paintColors(f.color, card, snap);
  const best = (colors: string[], other: Rgb) => Math.max(...colors.map((x) => parseColor(x)).map((x) => (x ? contrast(lay(other, [x[0], x[1], x[2], x[3] * c.opacity]), other) : 21)));
  // A line or a strong shadow around the letters sets them apart from anything.
  const halo = [f.outline && f.outlineWidth > 0 ? resolvePaint(f.outline, card, snap) : null, f.shadow && f.shadow.opacity >= 0.5 ? resolvePaint(f.shadow.color, card, snap) : null];
  for (const h of halo) {
    const rgb = h ? parseColor(h) : null;
    if (rgb && best(own, [rgb[0], rgb[1], rgb[2]]) >= MIN_CONTRAST) return null;
  }
  const seen = letterPoints(d, own).flatMap(({ at, colors }) => {
    if (at[0] < 0 || at[1] < 0 || at[0] > t.width || at[1] > t.height) return [];
    const under = behind(t, below, card, snap, pictures, at);
    return under ? [best(colors.length ? colors : ["#000000"], under)] : [];
  });
  const poor = seen.filter((x) => x < MIN_CONTRAST);
  // A few letters over a bright spot of a picture are no trouble.
  if (!poor.length || poor.length < seen.length * 0.4) return null;
  return poor.reduce((a, b) => a + b, 0) / poor.length;
}

/** How close a text comes to the card's edge (below zero: over it). */
function edgeDistance({ c, lay }: Drawn, t: TemplateData): number {
  const place = placeText(c, lay);
  const arc = arcOf(c);
  const corners = lay.lines.flatMap((line, i): Point[] => {
    if (!line.segments.length) return [];
    const [x, w] = arc ? [c.x + c.padding, c.w - c.padding * 2] : [place.start(line), line.width];
    const y = place.baseline(i);
    return [y - lay.size * 0.7, y + (arc?.sag ?? 0)].flatMap((v): Point[] => [
      [x, v],
      [x + w, v],
    ]);
  });
  return Math.min(...corners.map((p) => turned(c, p)).map(([x, y]) => Math.min(x, y, t.width - x, t.height - y)));
}

/** A box that is drawn around something this card does not have. */
function isEmptyBox(c: Component, card: CardLike, snap: SetupSnapshot, texts: Drawn[]): boolean {
  if (c.kind === "image") return !imageAsset(c, card);
  if (!c.fill && !(c.stroke && c.strokeWidth > 0)) return false;
  switch (c.kind) {
    case "text":
    case "keywords":
      return !texts.some((x) => x.c === c);
    case "cost":
      return !costEntries(card, c.field, snap).length;
    case "elementIcons":
      return !elementIds(card, snap, c.field).length;
    default:
      return false;
  }
}

export interface CheckOptions {
  /** Text smaller than this many points is reported. */
  minPoints: number;
  /** Colors of the pictures behind texts; what is missing is not judged. */
  pictures?: Swatches;
  measure?: Measure;
}

/** What looks wrong with a card drawn with a template. */
export function checkSide(designed: TemplateData, card: CardLike, snap: SetupSnapshot, { minPoints, pictures = new Map(), measure = measureText }: CheckOptions): DesignProblem[] {
  const { t, shown, texts } = drawn(designed, card, snap, measure);
  const out: DesignProblem[] = [];
  const cut = new Set(overflowing(designed, card, snap, measure).map((c) => c.id));
  for (const d of texts) {
    const { c } = d;
    if (points(d.lay.size) < minPoints - 0.01) out.push({ kind: "small", component: c, value: points(d.lay.size) });
    if (cut.has(c.id)) out.push({ kind: "cut", component: c });
    // Its own box is behind it too.
    const ratio = poorContrast(d, t, shown.slice(0, shown.indexOf(c) + 1), card, snap, pictures);
    if (ratio !== null) out.push({ kind: "contrast", component: c, value: ratio });
    const near = edgeDistance(d, t);
    if (near < EDGE - 0.5) out.push({ kind: "edge", component: c, value: (Math.max(0, near) / PER_INCH) * 25.4 });
  }
  for (const c of shown) if (isEmptyBox(c, card, snap, texts)) out.push({ kind: "empty", component: c });
  return out;
}

// ------------------------------------------------------------ every card

export interface DrawnSide {
  cardId: string;
  cardName: string;
  /** "back side" or a version's name; missing for the front. */
  side?: string;
  card: CardLike;
  templateId: string;
  data: TemplateData;
  /** Drawn with an earlier version of its template. */
  older: boolean;
}

/** Everything a list of cards is drawn as: fronts, versions with a look of their own and back sides. */
export function sidesOf(cards: Card[], snap: SetupSnapshot): { sides: DrawnSide[]; without: Card[] } {
  const sides: DrawnSide[] = [];
  const without: Card[] = [];
  for (const c of cards) {
    const add = (card: Card, side?: string) => {
      const t = templateForCard(card, snap);
      const latest = snap.templateInfo.find((i) => i.id === t?.templateId)?.latestVersion ?? 0;
      if (t) sides.push({ cardId: c.id, cardName: c.name, side, card, templateId: t.templateId, data: t.data, older: t.version < latest });
      return !!t;
    };
    if (!add(c)) without.push(c);
    for (const v of versionsOf(c.values)) add(versionCard(c, v), v.name);
    const back = backOf(c.values) && backSideCard(c, snap);
    if (back) add(back, "back side");
  }
  return { sides, without };
}

export interface Affected {
  cardId: string;
  cardName: string;
  side?: string;
  value?: number;
  older: boolean;
}
export interface DesignFinding {
  /** Names it for good: the same template, layer and kind of problem. */
  key: string;
  kind: DesignKind;
  templateId: string;
  componentId: string;
  layer: string;
  /** Worst first. */
  cards: Affected[];
}

/** Problems by template and layer, so one fix in a template is one line. */
export function group(found: { side: DrawnSide; problems: DesignProblem[] }[]): DesignFinding[] {
  const out = new Map<string, DesignFinding>();
  for (const { side, problems } of found) {
    for (const p of problems) {
      const key = `${side.templateId}|${p.component.id}|${p.kind}`;
      const f = out.get(key) ?? { key, kind: p.kind, templateId: side.templateId, componentId: p.component.id, layer: p.component.name || p.component.id, cards: [] };
      f.cards.push({ cardId: side.cardId, cardName: side.cardName, side: side.side, value: p.value, older: side.older });
      out.set(key, f);
    }
  }
  const order: DesignKind[] = ["cut", "contrast", "small", "edge", "empty"];
  const list = [...out.values()];
  for (const f of list) f.cards.sort((a, b) => (a.value ?? 0) - (b.value ?? 0) || a.cardName.localeCompare(b.cardName));
  return list.sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind) || b.cards.length - a.cards.length);
}

const n1 = (v: number | undefined) => String(Math.round((v ?? 0) * 10) / 10);
/** What is wrong, in words. */
export function findingText(f: DesignFinding): { title: string; help: string } {
  const worst = f.cards[0]?.value;
  switch (f.kind) {
    case "cut":
      return { title: `${f.layer}: text does not fit`, help: "It runs out of its box even at its smallest size. Make the box larger or let the text shrink more." };
    case "contrast":
      return { title: `${f.layer}: hard to read against what is behind it`, help: `The colors are too close in lightness (${n1(worst)} to 1; 3 to 1 or more reads well). Change the text color, put a box behind it, or give the text an outline.` };
    case "small":
      return { title: `${f.layer}: very small text`, help: `Down to ${n1(worst)} points when printed. Shorten the text, make the box larger or raise the smallest text size.` };
    case "edge":
      return { title: `${f.layer}: text close to the card's edge`, help: `${worst ? `${n1(worst)} mm from the edge` : "On the edge or over it"}. A cut that is a little off can take part of it away; 2 mm is safe.` };
    case "empty":
      return { title: `${f.layer}: an empty box`, help: "These cards have nothing to show there. Fill it in, or set the layer to show only when the field has a value." };
  }
}

