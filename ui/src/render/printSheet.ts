// Print sheets: every card of a deck at real size on printer pages, with a
// small gap between cards for cutting them out. Templates are designed at
// 300 dpi (a 2.5 × 3.5 in card is 750 × 1050), so a card is drawn at its
// template's own pixel size and the PNG records 300 dpi; printed at "actual
// size" the cards come out at their real size.
import { api } from "../api/client";
import type { Card, DeckEntry, SetupSnapshot, TemplateData } from "../api/types";
import { cardSvgMarkup } from "./exportPng";
import { templateForCard } from "./resolve";

export const PRINT_DPI = 300;
const PX_PER_MM = PRINT_DPI / 25.4;
/**
 * Kept clear around the page: most printers cannot print the outer few
 * millimetres. 4 mm still fits nine standard cards on US Letter with a
 * 2 mm gap.
 */
export const PAGE_MARGIN_MM = 4;
/** The gap a new print sheet starts with. */
export const DEFAULT_GAP_MM = 2;

export type Paper = "letter" | "a4";
export const PAPERS: Record<Paper, { label: string; width: number; height: number }> = {
  letter: { label: "US Letter (8.5 × 11 in)", width: 2550, height: 3300 },
  a4: { label: "A4 (210 × 297 mm)", width: 2480, height: 3508 },
};

export interface SheetOptions {
  paper: Paper;
  /** Space between cards, in millimetres. */
  gapMm: number;
}

/** Letter for the Americas' Letter countries, A4 elsewhere. */
export function defaultPaper(locale = typeof navigator !== "undefined" ? navigator.language : "en-US"): Paper {
  return /-(US|CA|MX|PH|CL|CO|VE|GT|CR|PA|DO|PR|SV|NI|HN|BZ)$/i.test(locale) || locale.toLowerCase() === "en" ? "letter" : "a4";
}

export interface Placed {
  /** Index into the list of cards laid out. */
  index: number;
  x: number;
  y: number;
}

export interface SheetLayout {
  width: number;
  height: number;
  landscape: boolean;
  pages: Placed[][];
  /** Cards too large for the page, by index. */
  tooBig: number[];
}

function layoutOn(sizes: { width: number; height: number }[], pageW: number, pageH: number, gap: number, margin: number) {
  const pages: Placed[][] = [];
  const tooBig: number[] = [];
  const right = pageW - margin;
  const bottom = pageH - margin;
  let page: Placed[] = [];
  let rows: { items: Placed[]; width: number }[] = [];
  let x = margin;
  let y = margin;
  let rowH = 0;
  const finishPage = () => {
    if (page.length === 0) return;
    // Center the block of cards across the page so either side can be trimmed.
    const used = Math.max(...rows.map((r) => r.width));
    const shift = Math.floor((right - margin - used) / 2);
    for (const p of page) p.x += shift;
    pages.push(page);
    page = [];
    rows = [];
  };
  sizes.forEach((s, index) => {
    if (s.width > right - margin || s.height > bottom - margin) {
      tooBig.push(index);
      return;
    }
    if (x > margin && x + s.width > right) {
      // Next row.
      x = margin;
      y += rowH + gap;
      rowH = 0;
    }
    if (y + s.height > bottom) {
      finishPage();
      x = margin;
      y = margin;
      rowH = 0;
    }
    if (x === margin) rows.push({ items: [], width: 0 });
    const placed = { index, x, y };
    page.push(placed);
    const row = rows[rows.length - 1];
    row.items.push(placed);
    row.width = x + s.width - margin;
    x += s.width + gap;
    rowH = Math.max(rowH, s.height);
  });
  finishPage();
  return { pages, tooBig };
}

/**
 * Lay cards out in order, row by row, page by page. The page is turned
 * sideways when that needs fewer pages (landscape cards, for example).
 */
export function layoutSheets(sizes: { width: number; height: number }[], opts: SheetOptions): SheetLayout {
  const paper = PAPERS[opts.paper];
  const gap = Math.max(0, Math.round(opts.gapMm * PX_PER_MM));
  const margin = Math.round(PAGE_MARGIN_MM * PX_PER_MM);
  const portrait = layoutOn(sizes, paper.width, paper.height, gap, margin);
  const landscape = layoutOn(sizes, paper.height, paper.width, gap, margin);
  const better =
    landscape.tooBig.length < portrait.tooBig.length ||
    (landscape.tooBig.length === portrait.tooBig.length && landscape.pages.length < portrait.pages.length);
  return better
    ? { width: paper.height, height: paper.width, landscape: true, ...landscape }
    : { width: paper.width, height: paper.height, landscape: false, ...portrait };
}

export interface PrintCard {
  card: Card;
  template: TemplateData;
}

/**
 * One entry per printed card: the leader first, then every copy of every
 * card in deck order. Cards that are gone or have no template are listed in
 * `skipped` by name.
 */
export function deckPrintList(
  entries: DeckEntry[],
  leaderId: string | null | undefined,
  cards: Map<string, Card>,
  snap: SetupSnapshot,
): { items: PrintCard[]; skipped: string[] } {
  const items: PrintCard[] = [];
  const skipped: string[] = [];
  const add = (id: string, count: number) => {
    const card = cards.get(id);
    const t = card ? templateForCard(card, snap) : null;
    if (!card || !t) {
      skipped.push(card?.name ?? "A card that is no longer in the game");
      return;
    }
    for (let i = 0; i < count; i++) items.push({ card, template: t.data });
  };
  if (leaderId) add(leaderId, 1);
  for (const e of entries) add(e.cardId, e.count);
  return { items, skipped };
}

export async function loadImage(svg: string): Promise<HTMLImageElement> {
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  try {
    const img = new Image();
    img.decoding = "async";
    img.src = url;
    await img.decode();
    return img;
  } finally {
    URL.revokeObjectURL(url);
  }
}

export const safeName = (s: string) => (s.trim() || "deck").replace(/[\\/:*?"<>|]+/g, "_").slice(0, 80);

/**
 * Draw the sheets and write them into `folder` as
 * `<deck> - sheet 1 of 3.png`, never replacing a file. Returns the paths.
 */
export async function writePrintSheets(
  deckName: string,
  items: PrintCard[],
  snap: SetupSnapshot,
  folder: string,
  opts: SheetOptions,
  onProgress?: (done: number, total: number) => void,
): Promise<{ written: string[]; layout: SheetLayout }> {
  const layout = layoutSheets(
    items.map((i) => ({ width: i.template.width, height: i.template.height })),
    opts,
  );
  // Each different card is drawn once, whatever its number of copies.
  const drawn = new Map<string, HTMLImageElement>();
  const sep = folder.includes("\\") ? "\\" : "/";
  const base = safeName(deckName);
  const total = layout.pages.length;
  const written: string[] = [];
  for (let n = 0; n < total; n++) {
    onProgress?.(n, total);
    const canvas = document.createElement("canvas");
    canvas.width = layout.width;
    canvas.height = layout.height;
    const g = canvas.getContext("2d");
    if (!g) throw new Error("this system cannot draw images (no canvas)");
    g.fillStyle = "#ffffff";
    g.fillRect(0, 0, canvas.width, canvas.height);
    for (const p of layout.pages[n]) {
      const { card, template } = items[p.index];
      let img = drawn.get(card.id);
      if (!img) {
        img = await loadImage(await cardSvgMarkup(template, card, snap));
        drawn.set(card.id, img);
      }
      g.drawImage(img, p.x, p.y, template.width, template.height);
    }
    const png = canvas.toDataURL("image/png");
    const name = `${base} - sheet ${n + 1} of ${total}`;
    let path = `${folder}${sep}${name}.png`;
    for (let k = 2; ; k++) {
      try {
        written.push(await api.writePng(path, png, false, PRINT_DPI));
        break;
      } catch (e) {
        if ((e as { code?: string }).code !== "already_exists" || k > 99) throw e;
        path = `${folder}${sep}${name} (${k}).png`;
      }
    }
  }
  onProgress?.(total, total);
  return { written, layout };
}
