// Files for a print shop (or careful printing at home): cards with bleed,
// cut marks, and a page of matching backs behind every page of fronts.
// Sizes are in millimetres; templates are designed at 300 dpi.
import { looksApi } from "../api/looks";
import type { SetupSnapshot, TemplateData } from "../api/types";
import { backSideCard } from "./back";
import { cardBackSvg } from "./cardBack";
import { cardSvgMarkup } from "./exportPng";
import { safeName, writeNew } from "./files";
import { fromDataUrl, PT_PER_MM, toBase64, writePdf, type PdfImage, type PdfPage, type PdfRect } from "./pdf";
import { loadSvg, PRINT_DPI, type PrintCard } from "./printSheet";
import { templateForCard, type CardLike } from "./resolve";

export type ShopPaper = "letter" | "a4" | "tabloid" | "a3" | "sra3";
export const SHOP_PAPERS: Record<ShopPaper, { label: string; w: number; h: number }> = {
  letter: { label: "US Letter (8.5 × 11 in)", w: 215.9, h: 279.4 },
  a4: { label: "A4 (210 × 297 mm)", w: 210, h: 297 },
  tabloid: { label: "Tabloid (11 × 17 in)", w: 279.4, h: 431.8 },
  a3: { label: "A3 (297 × 420 mm)", w: 297, h: 420 },
  sra3: { label: "SRA3 (320 × 450 mm)", w: 320, h: 450 },
};

/** Sheets of many cards, a PDF page per card, or a picture per card. */
export type ShopFormat = "sheets" | "pages" | "images";

export interface ShopOptions {
  format: ShopFormat;
  paper: ShopPaper;
  bleedMm: number;
  cutMarks: boolean;
  backs: boolean;
  /** The edge a two-sided printer turns the paper on. */
  turn: "long" | "short";
  dpi: 300 | 600;
}
export const DEFAULT_SHOP: Omit<ShopOptions, "paper"> = { format: "sheets", bleedMm: 3, cutMarks: true, backs: true, turn: "long", dpi: 300 };

/** Kept clear at the edge of a sheet. */
const EDGE = 4;
const MARK = 4;
const MARK_GAP = 0.6;
const mm = (px: number) => (px / PRINT_DPI) * 25.4;

export interface ShopSheets {
  w: number;
  h: number;
  /** Cut rectangles, by index into the sizes laid out. */
  pages: (PdfRect & { index: number })[][];
  tooBig: number[];
}

function flow(sizes: { w: number; h: number }[], w: number, h: number, bleed: number): ShopSheets {
  const room = { w: w - EDGE * 2, h: h - EDGE * 2 };
  const pages: ShopSheets["pages"] = [];
  const tooBig: number[] = [];
  let rows: { items: { index: number; w: number; h: number }[]; w: number; h: number }[] = [];
  const height = () => rows.reduce((a, r) => a + r.h, 0);
  const finish = () => {
    if (!rows.length) return;
    // The block is centered, so the backs land behind the fronts.
    let y = (h - height()) / 2;
    const left = (w - Math.max(...rows.map((r) => r.w))) / 2;
    const page: ShopSheets["pages"][number] = [];
    for (const r of rows) {
      let x = left;
      for (const it of r.items) {
        page.push({ index: it.index, x: x + bleed, y: y + bleed, w: it.w - bleed * 2, h: it.h - bleed * 2 });
        x += it.w;
      }
      y += r.h;
    }
    pages.push(page);
    rows = [];
  };
  sizes.forEach((s, index) => {
    const it = { index, w: s.w + bleed * 2, h: s.h + bleed * 2 };
    if (it.w > room.w + 0.01 || it.h > room.h + 0.01) {
      tooBig.push(index);
      return;
    }
    let row = rows[rows.length - 1];
    if (!row || row.w + it.w > room.w + 0.01) {
      if (height() + it.h > room.h + 0.01) finish();
      rows.push((row = { items: [], w: 0, h: 0 }));
    } else if (it.h > row.h && height() - row.h + it.h > room.h + 0.01) {
      finish();
      rows.push((row = { items: [], w: 0, h: 0 }));
    }
    row.items.push(it);
    row.w += it.w;
    row.h = Math.max(row.h, it.h);
  });
  finish();
  return { w, h, pages, tooBig };
}

/** Lay cards out with their bleeds touching, on whichever way round of the paper needs fewer sheets. */
export function layoutShop(sizes: { w: number; h: number }[], paper: ShopPaper, bleed: number): ShopSheets {
  const p = SHOP_PAPERS[paper];
  const upright = flow(sizes, p.w, p.h, bleed);
  const sideways = flow(sizes, p.h, p.w, bleed);
  const better = sideways.tooBig.length < upright.tooBig.length || (sideways.tooBig.length === upright.tooBig.length && sideways.pages.length < upright.pages.length);
  return better ? sideways : upright;
}

/** Short lines at the card corners, only where they do not run over another card. */
export function cutMarks(page: PdfRect[], w: number, h: number, bleed: number): { x1: number; y1: number; x2: number; y2: number }[] {
  const out = new Map<string, { x1: number; y1: number; x2: number; y2: number }>();
  const hits = (x1: number, y1: number, x2: number, y2: number) =>
    page.some((r) => Math.max(x1, x2) > r.x - bleed + 0.05 && Math.min(x1, x2) < r.x + r.w + bleed - 0.05 && Math.max(y1, y2) > r.y - bleed + 0.05 && Math.min(y1, y2) < r.y + r.h + bleed - 0.05);
  const add = (x1: number, y1: number, x2: number, y2: number) => {
    const l = { x1: Math.max(0, Math.min(w, x1)), y1: Math.max(0, Math.min(h, y1)), x2: Math.max(0, Math.min(w, x2)), y2: Math.max(0, Math.min(h, y2)) };
    if (Math.abs(l.x1 - l.x2) + Math.abs(l.y1 - l.y2) < 0.5 || hits(l.x1, l.y1, l.x2, l.y2)) return;
    out.set([l.x1, l.y1, l.x2, l.y2].map((v) => v.toFixed(1)).join(), l);
  };
  const near = bleed + MARK_GAP;
  const far = near + MARK;
  for (const r of page) {
    for (const x of [r.x, r.x + r.w]) {
      add(x, r.y - far, x, r.y - near);
      add(x, r.y + r.h + near, x, r.y + r.h + far);
    }
    for (const y of [r.y, r.y + r.h]) {
      add(r.x - far, y, r.x - near, y);
      add(r.x + r.w + near, y, r.x + r.w + far, y);
    }
  }
  return [...out.values()];
}

/** Where a card's back goes on the page behind it, and whether it must be upside down. */
export function behind<T extends PdfRect>(r: T, w: number, h: number, turn: "long" | "short"): T & { upsideDown: boolean } {
  // Turning over the left or right edge swaps left and right; over the top or
  // bottom edge it swaps top and bottom, which also turns the backs around.
  const sideways = (w < h) === (turn === "long");
  return sideways ? { ...r, x: w - r.x - r.w, upsideDown: false } : { ...r, y: h - r.y - r.h, upsideDown: true };
}

/** The back of a card: its own back side, or the back every card shares. */
export function backFor(p: PrintCard, snap: SetupSnapshot): { key: string; side: { card: CardLike; template: TemplateData } | null } {
  const side = backSideCard(p.card, snap);
  const t = side ? templateForCard(side, snap) : null;
  if (side && t) return { key: `back ${p.card.id}`, side: { card: side, template: t.data } };
  return { key: `back ${p.template.width}x${p.template.height}`, side: null };
}

/**
 * Fill the see-through corners a rounded frame leaves on a card: every row
 * continues the color where the frame begins. A card whose edge is see-through
 * on purpose, so that the frame never reaches it, stays as it is.
 */
export function squareCorners(d: { data: Uint8ClampedArray; width: number; height: number }): boolean {
  const { data, width, height } = d;
  const reachX = Math.floor(width / 4);
  const reachY = Math.floor(height / 4);
  const solid = (x: number, y: number) => data[(y * width + x) * 4 + 3] >= 250;
  let changed = false;
  for (const right of [false, true])
    for (const bottom of [false, true]) {
      const col = (n: number) => (right ? width - 1 - n : n);
      const row = (n: number) => (bottom ? height - 1 - n : n);
      let rows = 0;
      while (rows < reachY && !solid(col(0), row(rows))) rows++;
      if (rows === reachY) continue;
      for (let y = 0; y < rows; y++) {
        let x = 0;
        while (x < reachX && !solid(col(x), row(y))) x++;
        if (x === reachX) continue;
        // Past the frame's soft edge, to its full color.
        const alpha = (n: number) => data[(row(y) * width + col(n)) * 4 + 3];
        while (alpha(x + 1) > alpha(x)) x++;
        const from = (row(y) * width + col(x)) * 4;
        for (let i = 0; i < x; i++) data.copyWithin((row(y) * width + col(i)) * 4, from, from + 4);
        changed = true;
      }
    }
  return changed;
}

/**
 * Draw a card with square corners and continue it past its edges: the bleed
 * mirrors the outermost part of the card, so a cut that is slightly off
 * never shows paper.
 */
async function drawWithBleed(svgs: { frame: string; whole?: string; under?: string; corner?: number }, width: number, height: number, bleedPx: number, scale: number): Promise<HTMLCanvasElement> {
  const img = await loadSvg(svgs.frame);
  const card = document.createElement("canvas");
  card.width = Math.round(width * scale);
  card.height = Math.round(height * scale);
  const g0 = card.getContext("2d", { willReadFrequently: true });
  const out = document.createElement("canvas");
  const b = Math.min(Math.round(bleedPx * scale), card.width, card.height);
  out.width = card.width + b * 2;
  out.height = card.height + b * 2;
  const g = out.getContext("2d");
  if (!g0 || !g) throw new Error("this system cannot draw images (no canvas)");
  g0.drawImage(img, 0, 0, card.width, card.height);
  const pixels = g0.getImageData(0, 0, card.width, card.height);
  if (squareCorners(pixels)) g0.putImageData(pixels, 0, 0);
  // What shows inside the rounded corners stays exactly as designed.
  // Drawn flat first: clipping the layered picture softens every layer on its
  // own, which lets the background show through as a pale line.
  if (svgs.whole) {
    const whole = document.createElement("canvas");
    whole.width = card.width;
    whole.height = card.height;
    whole.getContext("2d")?.drawImage(await loadSvg(svgs.whole), 0, 0, card.width, card.height);
    g0.save();
    g0.beginPath();
    g0.roundRect(0, 0, card.width, card.height, (svgs.corner ?? 0) * scale);
    g0.clip();
    g0.drawImage(whole, 0, 0);
    g0.restore();
  }
  g0.globalCompositeOperation = "destination-over";
  if (svgs.under) g0.drawImage(await loadSvg(svgs.under), 0, 0, card.width, card.height);
  g0.fillStyle = "#ffffff";
  g0.fillRect(0, 0, card.width, card.height);
  // Mirrored copies around the card; only their edges fall on the canvas.
  for (const ix of b ? [-1, 0, 1] : [0])
    for (const iy of b ? [-1, 0, 1] : [0]) {
      g.save();
      g.translate(b + ix * card.width + (ix ? card.width : 0), b + iy * card.height + (iy ? card.height : 0));
      g.scale(ix ? -1 : 1, iy ? -1 : 1);
      g.drawImage(card, 0, 0);
      g.restore();
    }
  return out;
}

export interface ShopResult {
  written: string[];
  tooBig: number[];
}

/** Write the files into `folder`, never replacing one. */
export async function writeShopFiles(name: string, items: PrintCard[], snap: SetupSnapshot, folder: string, o: ShopOptions, onProgress?: (done: number, total: number) => void): Promise<ShopResult> {
  const bleedPx = (o.bleedMm / 25.4) * PRINT_DPI;
  const scale = o.dpi / PRINT_DPI;
  const fronts = new Map(items.map((p) => [p.card.id, p]));
  const backs = new Map(o.backs ? items.map((p) => [backFor(p, snap).key, p] as const) : []);
  const total = fronts.size + backs.size;
  let done = 0;
  const step = () => onProgress?.(done++, total);
  // The card without its background color, so that the corners a rounded frame
  // leaves open can be told apart and filled, then the card itself on top.
  // That one is cut a little rounder, to leave out the frame's own soft edge.
  const drawn = async (t: TemplateData, card: CardLike) => ({
    frame: await cardSvgMarkup({ ...t, cornerRadius: 0, background: null }, card, snap),
    ...(t.background ? { whole: await cardSvgMarkup({ ...t, cornerRadius: 0 }, card, snap), corner: t.cornerRadius ? t.cornerRadius + 12 : 0, under: await cardSvgMarkup({ ...t, cornerRadius: 0, components: [] }, card, snap) } : {}),
  });
  const front = async (p: PrintCard) => drawWithBleed(await drawn(p.template, p.card), p.template.width, p.template.height, bleedPx, scale);
  const back = async (p: PrintCard) => {
    const { side } = backFor(p, snap);
    const { width, height } = p.template;
    return drawWithBleed(side ? await drawn(side.template, side.card) : { frame: await cardBackSvg(snap, width, height) }, width, height, bleedPx, scale);
  };
  const base = safeName(name);

  if (o.format === "images") {
    const written: string[] = [];
    const save = async (label: string, c: HTMLCanvasElement) => {
      const data = c.toDataURL("image/png");
      written.push(await writeNew(folder, safeName(label), "png", (path) => looksApi.writeExport(path, data, false)));
    };
    for (const p of fronts.values()) {
      step();
      const count = items.filter((x) => x.card.id === p.card.id).length;
      await save(`${count > 1 ? `${count}x ` : ""}${p.card.name}`, await front(p));
    }
    for (const p of backs.values()) {
      step();
      await save(backFor(p, snap).side ? `${p.card.name} (back)` : backs.size > 1 ? `Card back ${p.template.width}x${p.template.height}` : "Card back", await back(p));
    }
    return { written, tooBig: [] };
  }

  const size = (p: PrintCard) => ({ w: mm(p.template.width), h: mm(p.template.height) });
  const sheets = o.format === "sheets" ? layoutShop(items.map(size), o.paper, o.bleedMm) : null;
  const left = new Set(sheets?.tooBig ?? []);
  const kept = items.filter((_, i) => !left.has(i));
  if (!kept.length) throw new Error("No card fits this paper.");
  const images = new Map<string, PdfImage>();
  const store = (key: string, c: HTMLCanvasElement) => images.set(key, { data: fromDataUrl(c.toDataURL("image/jpeg", 0.95)), width: c.width, height: c.height });
  for (const p of kept) {
    if (!images.has(p.card.id)) {
      step();
      store(p.card.id, await front(p));
    }
    const key = backFor(p, snap).key;
    if (o.backs && !images.has(key)) {
      step();
      store(key, await back(p));
    }
  }
  const pages = sheets ? sheetPages(sheets, items, snap, o) : cardPages(items, snap, o, size);
  const pdf = toBase64(writePdf(name, images, pages));
  const path = await writeNew(folder, `${base} - print`, "pdf", (to) => looksApi.writeExport(to, pdf, false));
  return { written: [path], tooBig: sheets?.tooBig ?? [] };
}

const pt = (r: PdfRect, grow: number): PdfRect => ({ x: (r.x - grow) * PT_PER_MM, y: (r.y - grow) * PT_PER_MM, w: (r.w + grow * 2) * PT_PER_MM, h: (r.h + grow * 2) * PT_PER_MM });

export function sheetPages(sheets: ShopSheets, items: PrintCard[], snap: SetupSnapshot, o: ShopOptions): PdfPage[] {
  const page = (cards: (PdfRect & { image: string; upsideDown?: boolean })[]): PdfPage => ({
    width: sheets.w * PT_PER_MM,
    height: sheets.h * PT_PER_MM,
    images: cards.map((c) => ({ ...pt(c, o.bleedMm), image: c.image, upsideDown: c.upsideDown })),
    lines: o.cutMarks ? cutMarks(cards, sheets.w, sheets.h, o.bleedMm).map((l) => ({ x1: l.x1 * PT_PER_MM, y1: l.y1 * PT_PER_MM, x2: l.x2 * PT_PER_MM, y2: l.y2 * PT_PER_MM })) : [],
  });
  return sheets.pages.flatMap((cards) => [
    page(cards.map((c) => ({ ...c, image: items[c.index].card.id }))),
    ...(o.backs ? [page(cards.map((c) => ({ ...behind(c, sheets.w, sheets.h, o.turn), image: backFor(items[c.index], snap).key })))] : []),
  ]);
}

function cardPages(items: PrintCard[], snap: SetupSnapshot, o: ShopOptions, size: (p: PrintCard) => { w: number; h: number }): PdfPage[] {
  return items.flatMap((p) => {
    const { w, h } = size(p);
    const full = pt({ x: o.bleedMm, y: o.bleedMm, w, h }, o.bleedMm);
    const page = (image: string): PdfPage => ({ width: full.w, height: full.h, images: [{ ...full, image }], trim: pt({ x: o.bleedMm, y: o.bleedMm, w, h }, 0) });
    return [page(p.card.id), ...(o.backs ? [page(backFor(p, snap).key)] : [])];
  });
}
