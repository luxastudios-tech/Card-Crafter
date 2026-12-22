// One picture of a whole deck: its name, leader, cost curve and every card
// with its number of copies.
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";
import { cardSvgMarkup } from "../render/exportPng";
import { loadImage } from "../render/printSheet";
import { templateForCard } from "../render/resolve";
import { CURVE_CAP, costOf, deckStats } from "../routes/DeckStats";

export const PICTURE_WIDTH = 1600;
const MARGIN = 40;
const GAP = 16;
const HEADER = 190;

export interface PictureCard {
  card: Card;
  /** 0 for the leader. */
  count: number;
}

/** The deck's cards in picture order: the leader, then by card type, cost and name. */
export function pictureCards(entries: DeckEntry[], leaderId: string | null, cards: Map<string, Card>, snap: SetupSnapshot): PictureCard[] {
  const order = new Map(snap.cardTypes.map((t, i) => [t.id, i]));
  const cost = (c: Card) => Object.values(costOf(c, snap.cardTypes.find((t) => t.id === c.cardTypeId)).amounts).reduce((a, b) => a + b, 0);
  const list = entries
    .filter((e) => e.count > 0 && cards.has(e.cardId))
    .map((e) => ({ card: cards.get(e.cardId)!, count: e.count }))
    .sort((a, b) => (order.get(a.card.cardTypeId) ?? 99) - (order.get(b.card.cardTypeId) ?? 99) || cost(a.card) - cost(b.card) || a.card.name.localeCompare(b.card.name));
  const leader = leaderId ? cards.get(leaderId) : undefined;
  return leader ? [{ card: leader, count: 0 }, ...list] : list;
}

/** Columns and tile size for `n` cards of a width to height `ratio`, so the picture stays near a screen's shape. */
export function pictureGrid(n: number, ratio: number): { columns: number; width: number; height: number; rows: number } {
  const inner = PICTURE_WIDTH - 2 * MARGIN;
  let best = { columns: 1, width: inner, height: inner / ratio, rows: n };
  let score = Infinity;
  for (let columns = 4; columns <= 12; columns++) {
    const width = Math.floor((inner - (columns - 1) * GAP) / columns);
    const height = Math.round(width / ratio);
    const rows = Math.ceil(n / columns);
    const total = HEADER + rows * (height + GAP) + MARGIN;
    // Prefer about 3:2, and never a tall strip.
    const s = Math.abs(total - PICTURE_WIDTH * 0.66);
    if (s < score) {
      score = s;
      best = { columns, width, height, rows };
    }
  }
  return best;
}

export interface PictureLook {
  dark: boolean;
}

/** Draw the picture; returns a PNG data URL and the names of cards without a template (drawn as a plain tile). */
export async function drawDeckPicture(name: string, items: PictureCard[], entries: DeckEntry[], cards: Map<string, Card>, snap: SetupSnapshot, leaderLabel: string, look: PictureLook): Promise<string> {
  const drawn: { item: PictureCard; img: HTMLImageElement | null; ratio: number }[] = [];
  for (const item of items) {
    const t = templateForCard(item.card, snap)?.data;
    const img = t ? await loadImage(await cardSvgMarkup(t, item.card, snap)).catch(() => null) : null;
    drawn.push({ item, img, ratio: t ? t.width / t.height : 5 / 7 });
  }
  // Tiles have the shape most cards have; others are fitted inside.
  const ratios = drawn.map((d) => d.ratio).sort((a, b) => a - b);
  const ratio = ratios[Math.floor(ratios.length / 2)] ?? 5 / 7;
  const grid = pictureGrid(items.length, ratio);
  const canvas = document.createElement("canvas");
  canvas.width = PICTURE_WIDTH;
  canvas.height = HEADER + grid.rows * (grid.height + GAP) - GAP + MARGIN;
  const g = canvas.getContext("2d");
  if (!g) throw new Error("this system cannot draw images (no canvas)");
  const [bg, ink, soft, accent] = look.dark ? ["#161a17", "#f1f3ee", "#a0a89f", "#6fb08a"] : ["#f5f4f0", "#1e2420", "#5f6660", "#2f6b4f"];
  const body = '"IBM Plex Sans", "Segoe UI", sans-serif';
  g.fillStyle = bg;
  g.fillRect(0, 0, canvas.width, canvas.height);
  const stats = deckStats(entries, cards, snap);
  const curveW = stats.costed > 0 ? 420 : 0;
  g.fillStyle = ink;
  g.textBaseline = "alphabetic";
  g.font = `600 54px "Fraunces", Georgia, serif`;
  g.fillText(name || "Deck", MARGIN, 92, PICTURE_WIDTH - 2 * MARGIN - curveW - 30);
  g.fillStyle = soft;
  g.font = `28px ${body}`;
  const leader = items.find((i) => i.count === 0)?.card;
  const line = [`${stats.copies} cards`, ...(leader ? [`${leaderLabel}: ${leader.name}`] : []), ...(stats.average !== null ? [`average cost ${stats.average.toFixed(1)}`] : [])].join("  ·  ");
  g.fillText(line, MARGIN, 138, PICTURE_WIDTH - 2 * MARGIN - curveW - 30);
  if (curveW) {
    const last = stats.curve.reduce((m, n, i) => (n > 0 ? i : m), 0);
    const bars = stats.curve.slice(0, Math.max(last, 5) + 1);
    const peak = Math.max(1, ...bars);
    const step = curveW / bars.length;
    const left = PICTURE_WIDTH - MARGIN - curveW;
    g.textAlign = "center";
    bars.forEach((n, i) => {
      const h = (n / peak) * 84;
      g.fillStyle = accent;
      g.fillRect(left + i * step + step * 0.14, 138 - h, step * 0.72, h);
      g.font = `20px ${body}`;
      g.fillStyle = soft;
      g.fillText(i === CURVE_CAP ? `${CURVE_CAP}+` : String(i), left + i * step + step / 2, 162);
      if (n > 0) {
        g.fillStyle = ink;
        g.fillText(String(n), left + i * step + step / 2, 132 - h);
      }
    });
    g.textAlign = "left";
  }
  drawn.forEach(({ item, img, ratio: r }, i) => {
    const x = MARGIN + (i % grid.columns) * (grid.width + GAP);
    const y = HEADER + Math.floor(i / grid.columns) * (grid.height + GAP);
    const w = Math.min(grid.width, grid.height * r);
    const h = w / r;
    const dx = x + (grid.width - w) / 2;
    const dy = y + (grid.height - h) / 2;
    if (img) g.drawImage(img, dx, dy, w, h);
    else {
      g.fillStyle = look.dark ? "#262c27" : "#ffffff";
      g.fillRect(dx, dy, w, h);
      g.fillStyle = ink;
      g.font = `22px ${body}`;
      g.textAlign = "center";
      g.fillText(item.card.name, dx + w / 2, dy + h / 2, w - 16);
      g.textAlign = "left";
    }
    const label = item.count === 0 ? leaderLabel : `×${item.count}`;
    g.font = `600 26px ${body}`;
    const bw = Math.min(w, Math.max(46, g.measureText(label).width + 24));
    g.fillStyle = "rgba(14, 18, 15, 0.86)";
    g.beginPath();
    g.roundRect(dx + w - bw - 6, dy + h - 44, bw, 38, 10);
    g.fill();
    g.fillStyle = "#ffffff";
    g.textAlign = "center";
    g.fillText(label, dx + w - bw / 2 - 6, dy + h - 16, bw - 12);
    g.textAlign = "left";
  });
  return canvas.toDataURL("image/png");
}
