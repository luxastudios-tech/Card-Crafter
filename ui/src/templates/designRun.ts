// Runs the design checker over many cards without holding up the window:
// loads small copies of the pictures behind texts, and rests between cards.
import { api } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { ensureFonts, fontAssets } from "../render/fonts";
import { applyStyle } from "../render/gameStyle";
import { checkSide, group, picturesNeeded, sidesOf, type DesignFinding, type DesignProblem, type DrawnSide, type Swatch, type Swatches } from "./designCheck";

/** Long side of the small copies colors are read from. */
const SWATCH = 96;

/** A small copy of a picture; null when there is no canvas or the file is gone. */
async function swatch(id: string): Promise<Swatch | null> {
  try {
    const g = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    if (!g) return null;
    const img = new Image();
    img.src = await api.assetDataUrl(id);
    await img.decode();
    // An SVG may not say how large it is.
    const [width, height] = [img.naturalWidth || 300, img.naturalHeight || 300];
    const k = Math.min(1, SWATCH / Math.max(width, height));
    const w = Math.max(1, Math.round(width * k));
    const h = Math.max(1, Math.round(height * k));
    g.canvas.width = w;
    g.canvas.height = h;
    g.drawImage(img, 0, 0, w, h);
    return { width, height, w, h, data: g.getImageData(0, 0, w, h).data };
  } catch {
    return null;
  }
}

export interface Progress {
  step: "pictures" | "cards";
  done: number;
  total: number;
}
export interface DesignReport {
  findings: DesignFinding[];
  /** Drawn sides that were checked. */
  sides: number;
  /** Cards without a template: nothing is drawn, so nothing is checked. */
  without: Card[];
  /** Pictures whose colors could not be read. */
  unread: number;
}

const rest = () => new Promise((r) => setTimeout(r, 0));

/** Null when `stopped` said so along the way. */
export async function runDesignCheck(cards: Card[], snap: SetupSnapshot, minPoints: number, onProgress: (p: Progress) => void, stopped: () => boolean): Promise<DesignReport | null> {
  const { sides, without } = sidesOf(cards, snap);
  // Text is measured with the templates' own fonts, so they must be there first.
  const fonts = [...new Set(sides.flatMap((s) => fontAssets(applyStyle(s.data, snap.rules?.style), s.card)))];
  ensureFonts(fonts);
  if (typeof document !== "undefined" && document.fonts) await Promise.allSettled(fonts.map((id) => document.fonts.load(`20px 'cf-${id}'`)));

  let last = performance.now();
  /** Lets the window redraw now and then. False when it should stop. */
  const go = async (p: Progress) => {
    if (performance.now() - last > 40) {
      onProgress(p);
      await rest();
      last = performance.now();
    }
    return !stopped();
  };

  const needed = new Set<string>();
  for (const s of sides) {
    for (const id of picturesNeeded(s.data, s.card, snap)) needed.add(id);
    if (!(await go({ step: "pictures", done: 0, total: 0 }))) return null;
  }
  const pictures: Swatches = new Map();
  const queue = [...needed];
  await Promise.all(
    Array.from({ length: 4 }, async () => {
      for (let id = queue.pop(); id && !stopped(); id = queue.pop()) {
        pictures.set(id, await swatch(id));
        onProgress({ step: "pictures", done: pictures.size, total: needed.size });
      }
    }),
  );
  if (stopped()) return null;

  const found: { side: DrawnSide; problems: DesignProblem[] }[] = [];
  for (const [i, side] of sides.entries()) {
    const problems = checkSide(side.data, side.card, snap, { minPoints, pictures });
    if (problems.length) found.push({ side, problems });
    if (!(await go({ step: "cards", done: i + 1, total: sides.length }))) return null;
  }
  return { findings: group(found), sides: sides.length, without, unread: [...pictures.values()].filter((p) => !p).length };
}
