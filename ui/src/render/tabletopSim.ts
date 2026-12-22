// Tabletop Simulator export: a deck as the card sheets that program uses (a
// grid of faces in one image, one back), and a saved object that builds the
// deck from them with every copy, name and text in place.
import { looksApi } from "../api/looks";
import type { Card, DeckEntry, SetupSnapshot, TemplateData } from "../api/types";
import { backSideCard } from "./back";
import { cardBackSvg } from "./cardBack";
import { cardSvgMarkup } from "./exportPng";
import { safeName, writeNew } from "./files";
import { loadSvg } from "./printSheet";
import { cardType, fieldText, keywordSegments, templateForCard } from "./resolve";

/** Largest image side Tabletop Simulator loads on every computer. */
export const MAX_SIDE = 4096;
/** The largest grid is 10 × 7, and its last place is the hidden card. */
const MAX_COLS = 10;
const MAX_ROWS = 7;

export type SheetChoice = "sharp" | "few";
/** Places on one sheet, counting the hidden card. */
const PLACES: Record<SheetChoice, number> = { sharp: 30, few: MAX_COLS * MAX_ROWS };

export interface TtsCard {
  card: Card;
  template: TemplateData;
  back: { card: Card; template: TemplateData } | null;
  count: number;
}

export interface TtsSheet {
  cards: TtsCard[];
  /** Size of one card, upright. */
  width: number;
  height: number;
  /** Landscape cards are turned on their side to fit an upright place. */
  sideways: boolean;
  /** Double-sided cards: the back image is a grid too. */
  doubleSided: boolean;
  cols: number;
  rows: number;
  /** Drawn size of one place. */
  cellW: number;
  cellH: number;
}

/** The grid that draws `places` cards largest within the image limit; the fewest empty places on a tie. */
export function bestGrid(places: number, width: number, height: number): { cols: number; rows: number; scale: number } {
  let best = { cols: MAX_COLS, rows: MAX_ROWS, scale: 0 };
  for (let rows = 2; rows <= MAX_ROWS; rows++)
    for (let cols = 2; cols <= MAX_COLS; cols++) {
      if (cols * rows < places) continue;
      const scale = Math.min(1, MAX_SIDE / cols / width, MAX_SIDE / rows / height);
      if (scale > best.scale + 1e-9 || (Math.abs(scale - best.scale) < 1e-9 && cols * rows < best.cols * best.rows)) best = { cols, rows, scale };
    }
  return best;
}

/** Each different card of a deck once, with its copies; the leader is kept apart. */
export function ttsCards(entries: DeckEntry[], cards: Map<string, Card>, snap: SetupSnapshot): { list: TtsCard[]; skipped: string[] } {
  const list: TtsCard[] = [];
  const skipped: string[] = [];
  for (const e of entries) {
    const card = cards.get(e.cardId);
    const t = card && templateForCard(card, snap);
    if (!card || !t) {
      skipped.push(card?.name ?? "A card that is no longer in the game");
      continue;
    }
    const b = backSideCard(card, snap);
    const bt = b && templateForCard(b, snap);
    list.push({ card, template: t.data, back: b && bt ? { card: b, template: bt.data } : null, count: e.count });
  }
  return { list, skipped };
}

/** Cards of one size and kind share sheets, in the order given. */
export function planSheets(list: TtsCard[], choice: SheetChoice): TtsSheet[] {
  const groups = new Map<string, TtsCard[]>();
  for (const c of list) {
    const key = `${c.template.width}x${c.template.height}${c.back ? "+back" : ""}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push(c);
  }
  const out: TtsSheet[] = [];
  for (const g of groups.values()) {
    const t = g[0].template;
    const sideways = t.width > t.height;
    const width = sideways ? t.height : t.width;
    const height = sideways ? t.width : t.height;
    const per = PLACES[choice] - 1;
    for (let i = 0; i < g.length; i += per) {
      const cards = g.slice(i, i + per);
      const { cols, rows, scale } = bestGrid(cards.length + 1, width, height);
      out.push({ cards, width, height, sideways, doubleSided: !!g[0].back, cols, rows, cellW: Math.floor(width * scale), cellH: Math.floor(height * scale) });
    }
  }
  return out;
}

/** The address Tabletop Simulator uses for a file on this computer. */
export const fileUrl = (path: string) => (path.startsWith("/") ? `file://${path}` : `file:///${path}`);

const plainText = (card: Card, snap: SetupSnapshot) =>
  (cardType(snap, card.cardTypeId)?.data.fields ?? [])
    .filter((f) => f.kind === "longText")
    .map((f) =>
      keywordSegments(fieldText(card, f.id, snap), snap)
        .map((s) => (s.icon ? `(${s.icon.replace(/\.[a-z]+$/i, "")})` : s.text))
        .join(""),
    )
    .filter(Boolean)
    .join("\n");

interface CustomDeck {
  FaceURL: string;
  BackURL: string;
  NumWidth: number;
  NumHeight: number;
  BackIsHidden: boolean;
  UniqueBack: boolean;
  Type: number;
}

/** The saved object: the deck face down on the table, the leader face up beside it. */
export function savedObject(deckName: string, sheets: TtsSheet[], urls: { face: string; back: string }[], leaderId: string | null, snap: SetupSnapshot): unknown {
  const transform = (x: number, faceDown: boolean) => ({ posX: x, posY: 1, posZ: 0, rotX: 0, rotY: 180, rotZ: faceDown ? 180 : 0, scaleX: 1, scaleY: 1, scaleZ: 1 });
  const decks: Record<string, CustomDeck> = {};
  sheets.forEach((s, i) => {
    decks[String(i + 1)] = { FaceURL: urls[i].face, BackURL: urls[i].back, NumWidth: s.cols, NumHeight: s.rows, BackIsHidden: true, UniqueBack: s.doubleSided, Type: 0 };
  });
  const objects: { deck: number; id: number; json: Record<string, unknown>; leader: boolean }[] = [];
  sheets.forEach((s, i) =>
    s.cards.forEach((c, n) => {
      for (let k = 0; k < c.count; k++) {
        const id = (i + 1) * 100 + n;
        objects.push({
          deck: i + 1,
          id,
          leader: c.card.id === leaderId && k === 0,
          json: {
            Name: "Card",
            Transform: transform(0, true),
            Nickname: c.card.name,
            Description: plainText(c.card, snap),
            CardID: id,
            SidewaysCard: s.sideways,
            CustomDeck: { [String(i + 1)]: decks[String(i + 1)] },
          },
        });
      }
    }),
  );
  const leader = objects.find((o) => o.leader);
  const rest = objects.filter((o) => o !== leader);
  const states: unknown[] = [];
  if (rest.length === 1) states.push(rest[0].json);
  else if (rest.length > 1) {
    const used = [...new Set(rest.map((o) => String(o.deck)))];
    states.push({
      Name: "DeckCustom",
      Transform: transform(0, true),
      Nickname: deckName,
      Description: "",
      SidewaysCard: false,
      DeckIDs: rest.map((o) => o.id),
      CustomDeck: Object.fromEntries(used.map((d) => [d, decks[d]])),
      ContainedObjects: rest.map((o) => o.json),
    });
  }
  if (leader) states.push({ ...leader.json, Transform: transform(3, false) });
  return { SaveName: "", GameMode: "", Date: "", Table: "", Sky: "", Note: "", Rules: "", PlayerTurn: "", ObjectStates: states };
}

async function sheetImage(s: TtsSheet, side: "face" | "back", snap: SetupSnapshot): Promise<string> {
  const canvas = document.createElement("canvas");
  canvas.width = s.cellW * s.cols;
  canvas.height = s.cellH * s.rows;
  const g = canvas.getContext("2d");
  if (!g) throw new Error("this system cannot draw images (no canvas)");
  g.fillStyle = "#000000";
  g.fillRect(0, 0, canvas.width, canvas.height);
  for (let i = 0; i < s.cards.length; i++) {
    const c = s.cards[i];
    const { card, template } = side === "back" ? c.back! : c;
    // The program rounds the corners itself, so the picture fills them.
    const img = await loadSvg(await cardSvgMarkup({ ...template, cornerRadius: 0 }, card, snap));
    const x = (i % s.cols) * s.cellW;
    const y = Math.floor(i / s.cols) * s.cellH;
    // A back made with a template of the other direction is turned on its own.
    const turn = template.width > template.height;
    if (turn) {
      g.save();
      g.translate(x + s.cellW, y);
      g.rotate(Math.PI / 2);
      g.drawImage(img, 0, 0, s.cellH, s.cellW);
      g.restore();
    } else g.drawImage(img, x, y, s.cellW, s.cellH);
  }
  const hidden = await loadSvg(await cardBackSvg(snap, s.width, s.height));
  g.drawImage(hidden, (s.cols - 1) * s.cellW, (s.rows - 1) * s.cellH, s.cellW, s.cellH);
  return canvas.toDataURL("image/jpeg", 0.92);
}

const toBase64 = (text: string) => {
  const bytes = new TextEncoder().encode(text);
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
};

/** Draw the sheets, the backs and the saved object into `folder`. Returns the saved object's path. */
export async function writeTabletopSim(deckName: string, sheets: TtsSheet[], leaderId: string | null, snap: SetupSnapshot, folder: string, onProgress?: (done: number, total: number) => void): Promise<{ object: string; images: string[] }> {
  const base = safeName(deckName);
  const images: string[] = [];
  const write = async (name: string, data: string) => {
    const path = await writeNew(folder, name, "jpg", (p) => looksApi.writeExport(p, data, false));
    images.push(path);
    return fileUrl(path);
  };
  const total = sheets.reduce((n, s) => n + (s.doubleSided ? 2 : 1), 0);
  let done = 0;
  const urls: { face: string; back: string }[] = [];
  const sharedBack = new Map<string, string>();
  for (let i = 0; i < sheets.length; i++) {
    const s = sheets[i];
    onProgress?.(done++, total);
    const face = await write(`${base} - faces ${i + 1}`, await sheetImage(s, "face", snap));
    let back: string;
    if (s.doubleSided) {
      onProgress?.(done++, total);
      back = await write(`${base} - backs ${i + 1}`, await sheetImage(s, "back", snap));
    } else {
      const key = `${s.width}x${s.height}`;
      if (!sharedBack.has(key)) {
        const canvas = document.createElement("canvas");
        canvas.width = s.width;
        canvas.height = s.height;
        const g = canvas.getContext("2d");
        if (!g) throw new Error("this system cannot draw images (no canvas)");
        g.fillStyle = "#000000";
        g.fillRect(0, 0, s.width, s.height);
        g.drawImage(await loadSvg(await cardBackSvg(snap, s.width, s.height)), 0, 0, s.width, s.height);
        sharedBack.set(key, await write(`${base} - card back${sharedBack.size ? ` ${sharedBack.size + 1}` : ""}`, canvas.toDataURL("image/jpeg", 0.92)));
      }
      back = sharedBack.get(key)!;
    }
    urls.push({ face, back });
  }
  onProgress?.(total, total);
  const json = JSON.stringify(savedObject(deckName, sheets, urls, leaderId, snap), null, 2);
  const object = await writeNew(folder, base, "json", (p) => looksApi.writeExport(p, toBase64(json), false));
  return { object, images };
}
