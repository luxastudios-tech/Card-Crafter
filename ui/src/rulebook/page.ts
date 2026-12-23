// The rulebook as one HTML page. The editor's preview, printing and the saved
// web page are all this page, so what is seen is what is printed.
import type { RulebookLook } from "../api/types";
import { parseMarkup } from "../render/markup";
import type { BookSection } from "./book";
import { textBlocks } from "./book";

export interface BookPage {
  title: string;
  intro: string;
  sections: BookSection[];
  look: RulebookLook;
  /** The style's color and fonts filled in: CSS values. */
  accent: string;
  font: string;
  headingFont: string;
  /** @font-face rules for them. */
  fontCss: string;
  cover?: string;
  sample?: SampleCard;
  /** The picture of an inline icon ([icon=Fire]), or its color. */
  icon: (value: string) => { src?: string; color?: string; label: string } | null;
}

/** A card with numbers on its parts. */
export interface SampleCard {
  image: string;
  name: string;
  ratio: number;
  /** Where the number stands, in shares of the card, and what the part is. */
  parts: { x: number; y: number; label: string }[];
}

export const PAPERS: Record<NonNullable<RulebookLook["paper"]>, { label: string; size: string; width: string; margin: string; base: number }> = {
  letter: { label: "US Letter", size: "8.5in 11in", width: "8.5in", margin: "0.7in", base: 10.5 },
  a4: { label: "A4", size: "210mm 297mm", width: "210mm", margin: "18mm", base: 10.5 },
  halfLetter: { label: "Booklet page (half Letter)", size: "5.5in 8.5in", width: "5.5in", margin: "0.5in", base: 9.5 },
  a5: { label: "Booklet page (A5)", size: "148mm 210mm", width: "148mm", margin: "13mm", base: 9.5 },
};
const small = (paper: keyof typeof PAPERS) => paper === "halfLetter" || paper === "a5";
/** Two columns do not fit a booklet page unless asked for. */
export const columnsOf = (look: RulebookLook) => look.columns ?? (small(look.paper ?? "letter") ? 1 : 2);

export const FAMILIES: Record<string, string> = { sans: '"Segoe UI", system-ui, sans-serif', serif: 'Georgia, "Times New Roman", serif', mono: 'Consolas, monospace' };

const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** Card text formatting (bold, colors, icons) as HTML. */
function inline(text: string, icon: BookPage["icon"]): string {
  return parseMarkup(text)
    .map((r) => {
      if (r.icon !== undefined) {
        const i = icon(r.icon);
        if (!i) return esc(r.icon);
        return i.src ? `<img class="icon" src="${esc(i.src)}" alt="${esc(i.label)}">` : `<span class="icon dot" style="background:${esc(i.color ?? "#888")}" role="img" aria-label="${esc(i.label)}"></span>`;
      }
      const style = [r.font && `font-family:${FAMILIES[r.font] ?? `'cf-${r.font}'`}`, r.color && `color:${r.color}`, (r.underline || r.strike) && `text-decoration:${[r.underline && "underline", r.strike && "line-through"].filter(Boolean).join(" ")}`].filter(Boolean).join(";");
      let h = esc(r.text).replace(/\n/g, "<br>");
      if (style) h = `<span style="${esc(style)}">${h}</span>`;
      if (r.italic) h = `<em>${h}</em>`;
      if (r.bold) h = `<strong>${h}</strong>`;
      return h;
    })
    .join("");
}

function blocks(text: string, icon: BookPage["icon"]): string {
  return textBlocks(text)
    .map((b) => ("items" in b ? `<${b.kind}>${b.items.map((i) => `<li>${inline(i, icon)}</li>`).join("")}</${b.kind}>` : `<${b.kind === "h2" ? "h3" : b.kind === "h3" ? "h3" : "p"}>${inline(b.text, icon)}</${b.kind === "p" ? "p" : "h3"}>`))
    .join("\n");
}

function sampleHtml(s: SampleCard): string {
  return `<figure class="sample">
<div class="sample-card" style="aspect-ratio:${s.ratio}"><img src="${esc(s.image)}" alt="${esc(s.name)}">${s.parts.map((p, i) => `<b style="left:${(p.x * 100).toFixed(1)}%;top:${(p.y * 100).toFixed(1)}%">${i + 1}</b>`).join("")}</div>
<figcaption><ol>${s.parts.map((p) => `<li>${esc(p.label)}</li>`).join("")}</ol></figcaption>
</figure>`;
}

export function bookHtml(p: BookPage): string {
  const paper = PAPERS[p.look.paper ?? "letter"];
  const shown = p.sections.filter((s) => !s.hidden && s.text.trim());
  // The card's parts belong with the kinds of cards; without that section, at the start.
  const at = p.sample ? Math.max(0, shown.findIndex((s) => s.part === "types")) : -1;
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data: cfasset: http://cfasset.localhost https://cfasset.localhost; font-src data: cfasset: http://cfasset.localhost https://cfasset.localhost; style-src 'unsafe-inline'">
<title>${esc(p.title)}</title>
<style>
${p.fontCss.replace(/<\//g, "<\\/")}
:root{--accent:${p.accent}}
*{box-sizing:border-box}
html{background:#d9d6cf;-webkit-print-color-adjust:exact;print-color-adjust:exact}
body{margin:0 auto;background:#fff;color:#1b1a18;font:${paper.base}pt/1.42 ${p.font};width:${paper.width};max-width:100%;padding:${paper.margin};overflow-wrap:break-word}
header{text-align:center;margin-bottom:1.6em}
header img{display:block;margin:0 auto 1em;max-width:100%;max-height:3.4in}
h1,h2,h3{font-family:${p.headingFont};line-height:1.2;break-after:avoid;page-break-after:avoid}
h1{font-size:2.5em;margin:0 0 .3em;color:var(--accent)}
.intro{max-width:34em;margin:0 auto;font-size:1.08em}
main{column-count:${columnsOf(p.look)};column-gap:2.2em}
h2{font-size:1.45em;margin:0 0 .5em;padding-bottom:.2em;border-bottom:2px solid var(--accent);color:var(--accent)}
h3{font-size:1.1em;margin:1em 0 .3em}
section{margin-bottom:1.7em}
section:last-child{margin-bottom:0}
p{margin:0 0 .65em;orphans:2;widows:2}
ul,ol{margin:0 0 .75em;padding-left:1.35em}
li{margin-bottom:.32em;break-inside:avoid;page-break-inside:avoid}
li::marker{color:var(--accent);font-weight:700}
.icon{height:1em;width:1em;vertical-align:-.14em;object-fit:contain}
.dot{display:inline-block;border-radius:50%}
.sample{margin:0 0 1.2em;display:flex;gap:1.2em;align-items:center;break-inside:avoid;page-break-inside:avoid}
.sample-card{position:relative;flex:0 0 58%;max-width:2.6in}
.sample-card img{display:block;width:100%;height:100%}
.sample-card b{position:absolute;transform:translate(-50%,-50%);width:1.7em;height:1.7em;border-radius:50%;background:#1b1a18;color:#fff;border:2px solid #fff;font:700 .78em/1.5em sans-serif;text-align:center}
.sample figcaption{flex:1;min-width:0}
.sample ol{margin:0}
@page{size:${paper.size};margin:${paper.margin};@bottom-center{content:counter(page);font:9pt sans-serif;color:#666}}
@media screen{body{min-height:100vh;box-shadow:0 0 24px rgb(0 0 0/.25)}}
@media screen and (max-width:560px){body{padding:20px}main{column-count:1}}
@media print{html{background:none}body{width:auto;max-width:none;padding:0}}
</style>
</head>
<body>
<header>${p.cover ? `<img src="${esc(p.cover)}" alt="">` : ""}<h1>${esc(p.title)}</h1>${p.intro.trim() ? `<div class="intro">${blocks(p.intro, p.icon)}</div>` : ""}</header>
<main>
${shown.map((s, i) => `<section id="${esc(s.id)}"><h2>${esc(s.title)}</h2>\n${i === at ? sampleHtml(p.sample!) : ""}${blocks(s.text, p.icon)}</section>`).join("\n")}
</main>
</body>
</html>
`;
}
