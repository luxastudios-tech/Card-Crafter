// Touching up a picture: crop, turn, straighten, brighten and take out a
// plain background. Works on pixels only, so it draws the same everywhere;
// the original file is never changed.

export interface PictureEdits {
  /** Quarter turns to the right. */
  turns: 0 | 1 | 2 | 3;
  flip: boolean;
  /** Degrees to the right, -45 to 45. The picture is enlarged to leave no empty corners. */
  straighten: number;
  /** The part kept, as shares of the turned picture. */
  crop: { x: number; y: number; w: number; h: number };
  /** -100 to 100. */
  brightness: number;
  contrast: number;
  saturation: number;
  background: BackgroundEdit | null;
}

export interface BackgroundEdit {
  /** The background's color; null: the most common one along the edges. */
  color: string | null;
  /** How different a color may be and still count as background, 0 to 100. */
  tolerance: number;
  /** Also take out areas of that color which do not touch the edges. */
  inside: boolean;
}

export const NO_EDITS: PictureEdits = {
  turns: 0,
  flip: false,
  straighten: 0,
  crop: { x: 0, y: 0, w: 1, h: 1 },
  brightness: 0,
  contrast: 0,
  saturation: 0,
  background: null,
};

/** The longest side of a saved picture: enough for print, small enough to edit. */
export const MAX_PICTURE = 4096;

const num = (v: unknown, min: number, max: number, or: number) => (typeof v === "number" && Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : or);

/** Stored edits, with anything unreadable put back to "no change". */
export function readEdits(v: unknown): PictureEdits {
  const e = (v && typeof v === "object" ? v : {}) as Partial<PictureEdits>;
  const c = (e.crop ?? {}) as Partial<PictureEdits["crop"]>;
  const x = num(c.x, 0, 0.99, 0);
  const y = num(c.y, 0, 0.99, 0);
  const b = e.background;
  return {
    turns: (Math.round(num(e.turns, 0, 3, 0)) as PictureEdits["turns"]) ?? 0,
    flip: e.flip === true,
    straighten: num(e.straighten, -45, 45, 0),
    crop: { x, y, w: num(c.w, 0.01, 1 - x, 1 - x), h: num(c.h, 0.01, 1 - y, 1 - y) },
    brightness: num(e.brightness, -100, 100, 0),
    contrast: num(e.contrast, -100, 100, 0),
    saturation: num(e.saturation, -100, 100, 0),
    background: b && typeof b === "object" ? { color: typeof b.color === "string" && /^#[0-9a-f]{6}$/i.test(b.color) ? b.color : null, tolerance: num(b.tolerance, 0, 100, 20), inside: b.inside === true } : null,
  };
}

export const isUnchanged = (e: PictureEdits) => JSON.stringify(readEdits(e)) === JSON.stringify(NO_EDITS);

/** Pixels in the layout of a canvas's ImageData. */
export interface Pixels {
  data: Uint8ClampedArray;
  width: number;
  height: number;
}

export function parseHex(hex: string): [number, number, number] {
  return [parseInt(hex.slice(1, 3), 16), parseInt(hex.slice(3, 5), 16), parseInt(hex.slice(5, 7), 16)];
}
const toHex = (r: number, g: number, b: number) => `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;

/** The most common color along the edges, or null when the edges are see-through already. */
export function edgeColor({ data, width, height }: Pixels): string | null {
  const bins = new Map<number, [number, number, number, number]>();
  let solid = 0;
  let seen = 0;
  const add = (x: number, y: number) => {
    const i = (y * width + x) * 4;
    seen++;
    if (data[i + 3] < 128) return;
    solid++;
    const key = ((data[i] >> 4) << 8) | ((data[i + 1] >> 4) << 4) | (data[i + 2] >> 4);
    const b = bins.get(key) ?? [0, 0, 0, 0];
    b[0]++;
    b[1] += data[i];
    b[2] += data[i + 1];
    b[3] += data[i + 2];
    bins.set(key, b);
  };
  for (let x = 0; x < width; x++) {
    add(x, 0);
    add(x, height - 1);
  }
  for (let y = 0; y < height; y++) {
    add(0, y);
    add(width - 1, y);
  }
  if (solid < seen / 4) return null;
  const top = [...bins.values()].sort((a, b) => b[0] - a[0])[0];
  return top ? toHex(top[1] / top[0], top[2] / top[0], top[3] / top[0]) : null;
}

/** How far beyond the tolerance an edge pixel may be and still be partly background. */
const SOFT = 90;

/** Make the background see-through, in place, with soft edges and its color taken out of them. */
export function removeBackground(p: Pixels, bg: BackgroundEdit): void {
  const color = bg.color ?? edgeColor(p);
  if (!color) return;
  const [r, g, b] = parseHex(color);
  const { data, width: w, height: h } = p;
  const limit = (bg.tolerance / 100) * 255;
  const dist = (i: number) => {
    const o = i * 4;
    return data[o + 3] < 8 ? 0 : Math.max(Math.abs(data[o] - r), Math.abs(data[o + 1] - g), Math.abs(data[o + 2] - b));
  };
  const n = w * h;
  // 1: background. 2 and 3: the two rows of pixels next to it.
  const mark = new Uint8Array(n);
  if (bg.inside) {
    for (let i = 0; i < n; i++) if (dist(i) <= limit) mark[i] = 1;
  } else {
    const stack: number[] = [];
    const visit = (i: number) => {
      if (!mark[i] && dist(i) <= limit) {
        mark[i] = 1;
        stack.push(i);
      }
    };
    for (let x = 0; x < w; x++) {
      visit(x);
      visit(n - 1 - x);
    }
    for (let y = 0; y < h; y++) {
      visit(y * w);
      visit(y * w + w - 1);
    }
    while (stack.length) {
      const i = stack.pop()!;
      const x = i % w;
      if (x > 0) visit(i - 1);
      if (x < w - 1) visit(i + 1);
      if (i >= w) visit(i - w);
      if (i < n - w) visit(i + w);
    }
  }
  for (let ring = 1; ring <= 2; ring++) {
    for (let i = 0; i < n; i++) {
      // A plain area that is closed off stays whole.
      if (mark[i] || dist(i) <= limit) continue;
      const x = i % w;
      if ((x > 0 && mark[i - 1] === ring) || (x < w - 1 && mark[i + 1] === ring) || (i >= w && mark[i - w] === ring) || (i < n - w && mark[i + w] === ring)) mark[i] = ring + 1;
    }
  }
  for (let i = 0; i < n; i++) {
    if (!mark[i]) continue;
    const o = i * 4;
    if (mark[i] === 1) {
      data[o + 3] = 0;
      continue;
    }
    const a = Math.min(1, (dist(i) - limit) / SOFT);
    if (a >= 1) continue;
    if (a <= 0) {
      data[o + 3] = 0;
      continue;
    }
    data[o] = (data[o] - r * (1 - a)) / a;
    data[o + 1] = (data[o + 1] - g * (1 - a)) / a;
    data[o + 2] = (data[o + 2] - b * (1 - a)) / a;
    data[o + 3] = data[o + 3] * a;
  }
}

/** Brightness, contrast and color strength, in place. */
export function adjustColors({ data }: Pixels, e: Pick<PictureEdits, "brightness" | "contrast" | "saturation">): void {
  if (!e.brightness && !e.contrast && !e.saturation) return;
  // Brighter and darker bend the middle tones, so white and black stay.
  const gamma = 2 ** (-e.brightness / 60);
  const slope = e.contrast >= 0 ? 1 + e.contrast / 50 : 1 + e.contrast / 125;
  const tone = new Float32Array(256);
  for (let i = 0; i < 256; i++) tone[i] = Math.min(255, Math.max(0, ((i / 255) ** gamma - 0.5) * slope * 255 + 127.5));
  const sat = 1 + e.saturation / 100;
  for (let i = 0; i < data.length; i += 4) {
    const r = tone[data[i]];
    const g = tone[data[i + 1]];
    const b = tone[data[i + 2]];
    const grey = 0.299 * r + 0.587 * g + 0.114 * b;
    data[i] = grey + (r - grey) * sat;
    data[i + 1] = grey + (g - grey) * sat;
    data[i + 2] = grey + (b - grey) * sat;
  }
}

/** Size after the quarter turns. */
export const turnedSize = (w: number, h: number, turns: number) => (turns % 2 ? { w: h, h: w } : { w, h });

/** How much a picture must grow for its corners to stay covered when tilted. */
export function coverScale(w: number, h: number, degrees: number): number {
  const a = (Math.abs(degrees) * Math.PI) / 180;
  return Math.cos(a) + Math.sin(a) * Math.max(w / h, h / w);
}

function canvasOf(w: number, h: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(w));
  c.height = Math.max(1, Math.round(h));
  const g = c.getContext("2d", { willReadFrequently: true });
  if (!g) throw new Error("this system cannot draw images (no canvas)");
  g.imageSmoothingQuality = "high";
  return [c, g];
}

/** A picture ready to edit, no larger than `max` on its longest side. Drawings (SVG) are drawn large. */
export async function loadPicture(dataUrl: string, max = MAX_PICTURE): Promise<HTMLCanvasElement> {
  const img = new Image();
  img.src = dataUrl;
  await img.decode();
  const w = img.naturalWidth || 1024;
  const h = img.naturalHeight || 1024;
  const longest = Math.max(w, h);
  const scale = dataUrl.startsWith("data:image/svg") ? Math.min(max, Math.max(longest, 1600)) / longest : Math.min(1, max / longest);
  const [c, g] = canvasOf(w * scale, h * scale);
  g.drawImage(img, 0, 0, c.width, c.height);
  return c;
}

/** A smaller copy to work on while editing. */
export function smaller(src: HTMLCanvasElement, max: number): HTMLCanvasElement {
  const scale = Math.min(1, max / Math.max(src.width, src.height));
  if (scale === 1) return src;
  const [c, g] = canvasOf(src.width * scale, src.height * scale);
  g.drawImage(src, 0, 0, c.width, c.height);
  return c;
}

/** The picture without its background (or itself, when there is nothing to take out). */
export function withoutBackground(src: HTMLCanvasElement, bg: BackgroundEdit | null): HTMLCanvasElement {
  if (!bg) return src;
  const [c, g] = canvasOf(src.width, src.height);
  g.drawImage(src, 0, 0);
  const px = g.getImageData(0, 0, c.width, c.height);
  removeBackground(px, bg);
  g.putImageData(px, 0, 0);
  return c;
}

/** Turn, straighten, crop and color `src` (its background already taken out). `whole`: leave the crop out. */
export function drawEdited(src: HTMLCanvasElement, e: PictureEdits, whole = false): HTMLCanvasElement {
  const size = turnedSize(src.width, src.height, e.turns);
  const crop = whole ? NO_EDITS.crop : e.crop;
  const [c, g] = canvasOf(size.w * crop.w, size.h * crop.h);
  g.save();
  g.translate(size.w / 2 - size.w * crop.x, size.h / 2 - size.h * crop.y);
  g.rotate((e.straighten * Math.PI) / 180);
  if (e.flip) g.scale(-1, 1);
  const grow = coverScale(size.w, size.h, e.straighten);
  g.scale(grow, grow);
  g.rotate((e.turns * Math.PI) / 2);
  g.drawImage(src, -src.width / 2, -src.height / 2);
  g.restore();
  if (e.brightness || e.contrast || e.saturation) {
    const px = g.getImageData(0, 0, c.width, c.height);
    adjustColors(px, e);
    g.putImageData(px, 0, 0);
  }
  return c;
}

/** The finished picture: a photo stays a JPEG unless part of it is see-through. */
export function finishPicture(src: HTMLCanvasElement, e: PictureEdits, mime: string): { data: string; extension: "jpg" | "png" } {
  const out = drawEdited(withoutBackground(src, e.background), e);
  const photo = (mime === "image/jpeg" || mime === "image/webp") && !e.background && isOpaque(out);
  return photo ? { data: out.toDataURL("image/jpeg", 0.95), extension: "jpg" } : { data: out.toDataURL("image/png"), extension: "png" };
}

function isOpaque(c: HTMLCanvasElement): boolean {
  const { data } = c.getContext("2d")!.getImageData(0, 0, c.width, c.height);
  for (let i = 3; i < data.length; i += 4) if (data[i] < 250) return false;
  return true;
}

export type CropHandle = "move" | "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

/**
 * The crop after dragging a handle by (dx, dy) shares of the picture.
 * `ratio`: width / height the kept part must have, in shares; null is free.
 */
export function dragCrop(start: PictureEdits["crop"], handle: CropHandle, dx: number, dy: number, ratio: number | null): PictureEdits["crop"] {
  const MIN = 0.03;
  const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), hi);
  if (handle === "move") return { ...start, x: clamp(start.x + dx, 0, 1 - start.w), y: clamp(start.y + dy, 0, 1 - start.h) };
  const right = start.x + start.w;
  const bottom = start.y + start.h;
  const west = handle.includes("w");
  const north = handle.includes("n");
  let w = handle.includes("e") ? clamp(start.w + dx, MIN, 1 - start.x) : west ? clamp(start.w - dx, MIN, right) : start.w;
  let h = handle.includes("s") ? clamp(start.h + dy, MIN, 1 - start.y) : north ? clamp(start.h - dy, MIN, bottom) : start.h;
  if (ratio) {
    if (handle === "n" || handle === "s") w = h * ratio;
    else if (handle === "e" || handle === "w") h = w / ratio;
    else if (w / h > ratio) h = w / ratio;
    else w = h * ratio;
    // Fit the shape into the room on the side it grows to.
    const roomW = west ? right : 1 - start.x;
    const roomH = north ? bottom : 1 - start.y;
    const k = Math.min(1, roomW / w, roomH / h);
    w *= k;
    h *= k;
  }
  return { x: west ? right - w : start.x, y: north ? bottom - h : start.y, w, h };
}

/** The largest crop of a shape, around the middle of the current one. */
export function cropToRatio(crop: PictureEdits["crop"], ratio: number): PictureEdits["crop"] {
  const w = Math.min(1, ratio);
  const h = w / ratio;
  const place = (mid: number, size: number) => Math.min(1 - size, Math.max(0, mid - size / 2));
  return { x: place(crop.x + crop.w / 2, w), y: place(crop.y + crop.h / 2, h), w, h };
}
