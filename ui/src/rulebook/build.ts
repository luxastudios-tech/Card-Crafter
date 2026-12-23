// Gathers what the rulebook's page needs: the style's fonts and color, the
// cover, icons and the sample card, all inside the page.
import { api } from "../api/client";
import type { Card, Component, Rulebook, SetupSnapshot, TemplateData } from "../api/types";
import { embeddedFontCss } from "../render/fonts";
import { plainColor } from "../render/gameStyle";
import { cardSvgMarkup, svgToPng } from "../render/exportPng";
import { markupFonts, markupIcons } from "../render/markup";
import { selfArrange } from "../render/componentLayout";
import { inlineIcon, isVisible, templateForCard } from "../render/resolve";
import type { BookSection } from "./book";
import { bookHtml, FAMILIES, type SampleCard } from "./page";

const DEFAULT_ACCENT = "#7a2e1d";

/** The parts of a card a player reads, in reading order, with where their number stands. */
export function cardParts(t: TemplateData, card: Card, snap: SetupSnapshot): SampleCard["parts"] {
  const reads = (c: Component) =>
    ["cost", "elementIcons", "keywords", "symbols", "setSymbol"].includes(c.kind) || (c.kind === "text" && (!!c.field || c.text.includes("{"))) || (c.kind === "image" && !!c.imageField) || (c.kind === "shape" && c.fill?.type === "rarity");
  const seen = new Set<string>();
  return selfArrange(t, card, snap)
    .components.filter((c) => !c.hidden && c.w > 0 && c.h > 0 && reads(c) && isVisible(c, card, snap))
    .filter((c) => !seen.has(c.name) && !!seen.add(c.name))
    .sort((a, b) => Math.round(a.y / 60) - Math.round(b.y / 60) || a.x - b.x)
    .map((c) => {
      // On the edge of the part, so that it covers little of it.
      const wide = c.w > c.h * 2;
      const x = wide ? c.x - 25 : c.x + Math.min(c.w * 0.1, 40);
      const y = wide ? c.y + c.h / 2 : c.y + Math.min(c.h * 0.1, 40);
      return { x: Math.min(0.96, Math.max(0.04, x / t.width)), y: Math.min(0.97, Math.max(0.03, y / t.height)), label: c.name };
    });
}

async function sampleCard(card: Card, snap: SetupSnapshot): Promise<SampleCard | undefined> {
  const t = templateForCard(card, snap)?.data;
  if (!t) return undefined;
  const image = await svgToPng(await cardSvgMarkup(t, card, snap), t.width, t.height, Math.min(1, 900 / Math.max(t.width, t.height)));
  return { image, name: card.name, ratio: Math.round((t.width / t.height) * 10000) / 10000, parts: cardParts(t, card, snap) };
}

/** Pictures and fonts by id, read once. */
const read = new Map<string, Promise<string | null>>();
const dataUrl = (id: string) => {
  let p = read.get(id);
  if (!p) read.set(id, (p = api.assetDataUrl(id).catch(() => (read.delete(id), null))));
  return p;
};

export async function buildBook(book: Rulebook, sections: BookSection[], snap: SetupSnapshot, cards: Card[], gameName: string): Promise<string> {
  const look = book.look ?? {};
  const style = snap.rules.style;
  const named = (id: string | undefined) => style?.fonts?.find((f) => f.id === id);
  const font = named(look.namedFont);
  const heading = named(look.namedHeadingFont) ?? font;
  const texts = [book.intro ?? "", ...sections.filter((s) => !s.hidden).map((s) => s.text)];
  const family = (f: typeof font) => (f ? (f.assetId ? `'cf-${f.assetId}', ${FAMILIES[f.family]}` : FAMILIES[f.family]) : FAMILIES.serif);

  const fontIds = [...new Set([font?.assetId, heading?.assetId, ...texts.flatMap((t) => markupFonts(t))].filter((x): x is string => !!x && !(x in FAMILIES)))];
  const iconIds = [...new Set(texts.flatMap((t) => markupIcons(t)).flatMap((v) => inlineIcon(v, snap)?.assetId ?? []))];
  const load = async (ids: string[]) => Object.fromEntries((await Promise.all(ids.map(async (id) => [id, await dataUrl(id)] as const))).filter((e): e is readonly [string, string] => !!e[1]));
  const chosen = look.sampleCardId ? cards.find((c) => c.id === look.sampleCardId && !c.deletedAt) : undefined;
  const [fonts, icons, cover, sample] = await Promise.all([load(fontIds), load(iconIds), look.coverAssetId ? dataUrl(look.coverAssetId) : null, chosen ? sampleCard(chosen, snap) : undefined]);

  return bookHtml({
    title: book.title?.trim() || gameName,
    intro: book.intro ?? "",
    sections,
    look,
    accent: plainColor(look.accent ?? DEFAULT_ACCENT, style),
    font: family(font),
    headingFont: family(heading),
    fontCss: embeddedFontCss(fonts),
    cover: cover ?? undefined,
    sample,
    icon: (v) => {
      const i = inlineIcon(v, snap);
      return i && { src: i.assetId ? icons[i.assetId] : undefined, color: i.color, label: i.label };
    },
  });
}
export { DEFAULT_ACCENT };
