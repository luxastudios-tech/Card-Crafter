// Saves a card gallery: a folder with index.html and a picture of every card.
import { looksApi } from "../api/looks";
import type { Card, SetupSnapshot, TemplateData } from "../api/types";
import { backSideCard } from "../render/back";
import { cardSvgMarkup } from "../render/exportPng";
import { inFolder, safeName, writeNew } from "../render/files";
import { keywordSegments, cardArtist, cardSetOf, cardType, elementIds, rarityOf, templateForCard } from "../render/resolve";
import { loadSvg } from "../render/printSheet";
import { formatFieldValue } from "../setup/format";
import { galleryHtml, type GalleryCard } from "./page";

export interface GalleryOptions {
  title: string;
  intro: string;
  /** Also write what the cards say, so it can be searched and read aloud. */
  text: boolean;
}

/** Settings of a card that mean nothing outside the studio. */
const HIDDEN = new Set(["image", "abilities", "xValue", "element", "rarity", "cardSet"]);

/** What a card says, field by field. */
export function cardFacts(card: Card, snap: SetupSnapshot): [string, string][] {
  return (cardType(snap, card.cardTypeId)?.data.fields ?? []).flatMap((f): [string, string][] => {
    if (HIDDEN.has(f.kind)) return [];
    const raw = formatFieldValue(f, card.values[f.id], snap);
    const text =
      f.kind === "text" || f.kind === "longText"
        ? keywordSegments(raw, snap)
            .map((s) => (s.icon ? `(${s.icon.replace(/\.[a-z]+$/i, "")})` : s.text))
            .join("")
        : raw;
    return text.trim() ? [[f.label, text.trim()]] : [];
  });
}

export interface GalleryItem {
  entry: GalleryCard;
  pictures: { file: string; card: Card; template: TemplateData }[];
}

/** One entry per card that has a template, with the pictures it needs. */
export function galleryItems(cards: Card[], snap: SetupSnapshot, text: boolean): { items: GalleryItem[]; skipped: string[] } {
  const items: GalleryItem[] = [];
  const skipped: string[] = [];
  const taken = new Set<string>();
  const file = (name: string) => {
    // Plain letters only: some web hosts and zip programs change others.
    const base = name.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 60) || "card";
    let f = base;
    for (let n = 2; taken.has(f); n++) f = `${base}-${n}`;
    taken.add(f);
    return `cards/${f}.jpg`;
  };
  for (const card of cards) {
    const t = templateForCard(card, snap)?.data;
    if (!t) {
      skipped.push(card.name);
      continue;
    }
    const side = backSideCard(card, snap);
    const st = side && templateForCard(side, snap)?.data;
    const front = { file: file(card.name), card, template: t };
    const back = side && st ? { file: file(`${side.name} back`), card: side, template: st } : null;
    const facts = text ? [...cardFacts(card, snap), ...(side ? cardFacts(side, snap).filter(([l, v]) => !cardFacts(card, snap).some(([a, b]) => a === l && b === v)).map(([l, v]): [string, string] => [`${l} (back)`, v]) : [])] : [];
    const elements = elementIds(card, snap).flatMap((id) => snap.elements.find((e) => e.id === id)?.name ?? []);
    items.push({
      entry: {
        name: card.name,
        image: front.file,
        ...(back ? { back: { name: back.card.name, image: back.file } } : {}),
        type: cardType(snap, card.cardTypeId)?.name ?? "",
        ...(elements.length ? { elements } : {}),
        ...entry("rarity", rarityOf(card, snap)?.name),
        ...entry("set", cardSetOf(card, snap)?.name),
        ...entry("artist", cardArtist(card, snap)),
        ...(facts.length ? { facts } : {}),
        ratio: Math.round((t.width / t.height) * 10000) / 10000,
        corner: Math.round((t.cornerRadius / t.width) * 10000) / 10000,
      },
      pictures: back ? [front, back] : [front],
    });
  }
  return { items, skipped };
}
const entry = <K extends string>(key: K, v: string | undefined) => (v ? { [key]: v } : {}) as { [k in K]?: string };

/** Write the gallery into a new folder inside `folder`. Returns the path of its page. */
export async function writeGallery(items: GalleryItem[], snap: SetupSnapshot, folder: string, o: GalleryOptions, onProgress?: (done: number, total: number) => void): Promise<string> {
  const page = galleryHtml({ title: o.title, intro: o.intro, cards: items.map((i) => i.entry) });
  const bytes = new TextEncoder().encode(page);
  let raw = "";
  for (let i = 0; i < bytes.length; i += 0x8000) raw += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  const data = btoa(raw);
  // The page goes first: it claims a folder no earlier gallery is in.
  let home = "";
  await writeNew(folder, `${safeName(o.title, "Cards")} gallery`, "x", async (path) => {
    home = path.replace(/\.x$/, "");
    return looksApi.writeExport(inFolder(home, "index.html"), data, false);
  });
  const pictures = items.flatMap((i) => i.pictures);
  for (const [n, p] of pictures.entries()) {
    onProgress?.(n, pictures.length);
    const { width, height } = p.template;
    const img = await loadSvg(await cardSvgMarkup({ ...p.template, cornerRadius: 0 }, p.card, snap));
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const g = canvas.getContext("2d");
    if (!g) throw new Error("this system cannot draw images (no canvas)");
    g.fillStyle = "#ffffff";
    g.fillRect(0, 0, width, height);
    g.drawImage(img, 0, 0, width, height);
    const [dir, name] = p.file.split("/");
    await looksApi.writeExport(inFolder(inFolder(home, dir), name), canvas.toDataURL("image/jpeg", 0.9), false);
  }
  return inFolder(home, "index.html");
}
