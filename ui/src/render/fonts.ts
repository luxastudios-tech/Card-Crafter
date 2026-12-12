// Custom fonts from the project's asset library, registered as @font-face
// rules named `cf-<asset id>` so templates can use them.
import { useEffect, useState } from "react";
import { assetUrl } from "../api/client";
import type { TemplateData } from "../api/types";
import { markupFonts } from "./markup";
import type { CardLike } from "./resolve";

const registered = new Set<string>();

/** Imported fonts a card drawing uses: the template's, and any named in the card's text with [font=…]. */
export function fontAssets(t: TemplateData, card?: CardLike): string[] {
  const ids = new Set(t.components.map((c) => c.font.assetId).filter((a): a is string => !!a));
  if (card) {
    const texts = [...Object.values(card.values), ...Object.values(card.layout ?? {}).map((o) => o?.text)];
    for (const v of texts) if (typeof v === "string" && v.includes("[font=")) for (const id of markupFonts(v)) ids.add(id);
  }
  return [...ids];
}

/** Make sure the fonts a template uses are registered with the document. */
export function ensureFonts(ids: string[]) {
  if (typeof document === "undefined") return;
  const fresh = ids.filter((id) => !registered.has(id));
  if (!fresh.length) return;
  let style = document.getElementById("cf-fonts") as HTMLStyleElement | null;
  if (!style) {
    style = document.createElement("style");
    style.id = "cf-fonts";
    document.head.appendChild(style);
  }
  for (const id of fresh) {
    registered.add(id);
    style.appendChild(document.createTextNode(`@font-face { font-family: 'cf-${id}'; src: url('${assetUrl(id)}'); font-display: block; }\n`));
    // Start loading now so text can be measured with the real font.
    void document.fonts?.load(`16px 'cf-${id}'`).catch(() => undefined);
  }
}

/** Re-render when web fonts finish loading (text is measured again). */
export function useFontsLoaded(): number {
  const [n, setN] = useState(0);
  useEffect(() => {
    const fonts = typeof document !== "undefined" ? document.fonts : undefined;
    if (!fonts?.addEventListener) return;
    const bump = () => setN((x) => x + 1);
    fonts.addEventListener("loadingdone", bump);
    return () => fonts.removeEventListener("loadingdone", bump);
  }, []);
  return n;
}

/** @font-face rules with the fonts embedded, for exported images. */
export function embeddedFontCss(fonts: Record<string, string>): string {
  return Object.entries(fonts)
    .map(([id, dataUrl]) => `@font-face { font-family: 'cf-${id}'; src: url('${dataUrl}'); }`)
    .join("\n");
}
