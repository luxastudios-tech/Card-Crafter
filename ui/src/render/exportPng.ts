// Card image export: draw the card with every image and font embedded,
// rasterize it in a canvas and let the core write the PNG.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { api } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { SetupSnapshot, TemplateData } from "../api/types";
import { CardSvg } from "./CardSvg";
import { applyStyle } from "./gameStyle";
import { embeddedFontCss, fontAssets } from "./fonts";
import { livingAssets } from "./living";
import { markupIcons } from "./markup";
import { imageAsset, inlineIcon, rarityIconAsset, type CardLike } from "./resolve";

/** Asset ids a card drawing may load: images, element and resource icons, and icons in its text. */
function assetsFor(t: TemplateData, card: CardLike, snap: SetupSnapshot): string[] {
  const ids = new Set<string>();
  for (const c of t.components) {
    const a = imageAsset(c, card);
    if (a) ids.add(a);
    if (c.shape === "custom" && c.shapeAssetId) ids.add(c.shapeAssetId);
    const r = rarityIconAsset(c, card, snap);
    if (r) ids.add(r);
  }
  for (const a of livingAssets(card)) ids.add(a);
  for (const e of snap.elements) if (e.data.iconAssetId) ids.add(e.data.iconAssetId);
  for (const r of snap.resources) if (r.data.iconAssetId) ids.add(r.data.iconAssetId);
  const texts = [...t.components.map((c) => c.text), ...Object.values(card.values), ...Object.values(card.layout ?? {}).map((o) => o?.text)];
  for (const v of texts) {
    if (typeof v !== "string" || !(v.includes("~") || v.includes("[icon="))) continue;
    for (const name of markupIcons(v)) {
      const a = inlineIcon(name, snap)?.assetId;
      if (a) ids.add(a);
    }
  }
  return [...ids];
}

async function embed(ids: string[]): Promise<Record<string, string>> {
  const out: Record<string, string> = {};
  await Promise.all(
    ids.map(async (id) => {
      try {
        out[id] = await api.assetDataUrl(id);
      } catch {
        // A missing file draws as empty; the asset screen reports it.
      }
    }),
  );
  return out;
}

/** The card as a standalone SVG document with embedded images and fonts. */
export async function cardSvgMarkup(designed: TemplateData, card: CardLike, snap: SetupSnapshot): Promise<string> {
  const t = applyStyle(designed, snap.rules?.style);
  const [images, fonts] = await Promise.all([embed(assetsFor(t, card, snap)), embed(fontAssets(t, card))]);
  if (typeof document !== "undefined" && document.fonts?.ready) await document.fonts.ready;
  const markup = renderToStaticMarkup(
    createElement(CardSvg, {
      template: t,
      card,
      ctx: { snap, assetHref: (id: string) => images[id] ?? "" },
      width: t.width,
      styleText: embeddedFontCss(fonts),
    }),
  );
  return markup.replace("<svg", `<svg height="${t.height}"`);
}

/** Rasterize an SVG document to a PNG data URL. */
export async function svgToPng(svg: string, width: number, height: number, scale = 1): Promise<string> {
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  try {
    const img = new Image();
    img.decoding = "async";
    img.src = url;
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const g = canvas.getContext("2d");
    if (!g) throw new Error("this system cannot draw images (no canvas)");
    g.drawImage(img, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL("image/png");
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Ask where to save, then write the card as a PNG. Returns the path, or null if cancelled. */
export async function exportCardPng(t: TemplateData, card: CardLike, snap: SetupSnapshot, defaultName: string): Promise<string | null> {
  const dest = await dialogs.savePng(defaultName.replace(/[\\/:*?"<>|]+/g, "_"));
  if (!dest) return null;
  const png = await svgToPng(await cardSvgMarkup(t, card, snap), t.width, t.height);
  return api.writePng(dest, png, true);
}

/**
 * Write several cards into a folder as `<name>.png`, never overwriting.
 * `onProgress` is told how many are done before each one, and stops the
 * rest by returning false.
 */
export async function exportCardsToFolder(
  items: { template: TemplateData; card: CardLike }[],
  snap: SetupSnapshot,
  folder: string,
  opts: { scale?: number; onProgress?: (done: number, total: number) => boolean | void } = {},
): Promise<{ written: string[]; failed: string[] }> {
  const written: string[] = [];
  const failed: string[] = [];
  const used = new Set<string>();
  const sep = folder.includes("\\") ? "\\" : "/";
  for (const [done, { template, card }] of items.entries()) {
    if (opts.onProgress?.(done, items.length) === false) break;
    const base = (card.name || "card").replace(/[\\/:*?"<>|]+/g, "_").slice(0, 80);
    let name = base;
    for (let n = 2; used.has(name.toLowerCase()); n++) name = `${base} (${n})`;
    used.add(name.toLowerCase());
    try {
      const png = await svgToPng(await cardSvgMarkup(template, card, snap), template.width, template.height, opts.scale);
      let path = `${folder}${sep}${name}.png`;
      for (let n = 2; ; n++) {
        try {
          written.push(await api.writePng(path, png, false));
          break;
        } catch (e) {
          if ((e as { code?: string }).code !== "already_exists" || n > 99) throw e;
          path = `${folder}${sep}${name} (${n}).png`;
        }
      }
    } catch {
      failed.push(card.name);
    }
  }
  return { written, failed };
}
