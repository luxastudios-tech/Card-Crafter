import type { CSSProperties } from "react";
import type { SetupSnapshot } from "../api/types";
import { applyStyle } from "../render/gameStyle";

/** Packs and decks open over everything else, outside the front end, so they take its colors along. */
export function openingScene(snap: SetupSnapshot): CSSProperties | undefined {
  const t = applyStyle(snap.rules.frontEnd?.theme, snap.rules.style);
  if (!t?.backgroundColor) return undefined;
  return { "--pack-bg": t.backgroundColor, "--pack-bg2": t.panelColor ?? t.backgroundColor, "--pack-text": t.textColor ?? "#ffffff", "--pack-accent": t.accentColor ?? "#ffffff" } as CSSProperties;
}
