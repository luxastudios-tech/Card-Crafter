// Template families: a variation follows a base template and keeps only what
// it changed itself. The core does the merging (`setup/families.rs`); this
// file finds what a variation changed and puts families together for lists.
import type { FamilyClash, FamilyLink } from "../api/looks";
import type { Component, SetupItem, TemplateData } from "../api/types";

/** Keys in one order and nothing empty, so two equal looks read the same. */
function tidy(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(tidy);
  if (v && typeof v === "object")
    return Object.fromEntries(
      Object.entries(v)
        .filter(([, x]) => x !== null && x !== undefined)
        .sort(([a], [b]) => (a < b ? -1 : 1))
        .map(([k, x]) => [k, tidy(x)]),
    );
  return v;
}
export const sameLook = (a: unknown, b: unknown) => JSON.stringify(tidy(a)) === JSON.stringify(tidy(b));

export interface OwnParts {
  /** Layers of the base that look different here. */
  changed: Component[];
  /** Layers only this template has. */
  added: Component[];
  /** Layers of the base it does not have. */
  removed: Component[];
  /** Its size, corners or background are its own. */
  card: boolean;
}

/** What a variation changed compared with its base. */
export function ownParts(own: TemplateData, base: TemplateData): OwnParts {
  const there = new Map(base.components.map((c) => [c.id, c]));
  const here = new Set(own.components.map((c) => c.id));
  const rest = ({ components: _c, description: _d, ...x }: TemplateData & { description?: string }) => x;
  return {
    changed: own.components.filter((c) => there.has(c.id) && !sameLook(c, there.get(c.id))),
    added: own.components.filter((c) => !there.has(c.id)),
    removed: base.components.filter((c) => !here.has(c.id)),
    card: !sameLook(rest(own), rest(base)),
  };
}

/** Every template once: each base with its variations right after it. */
export function byFamily<T extends SetupItem<TemplateData>>(templates: T[], links: FamilyLink[]): { item: T; base?: T }[] {
  const byId = new Map(templates.map((t) => [t.id, t]));
  const baseOf = new Map(links.filter((l) => byId.has(l.baseId)).map((l) => [l.templateId, l.baseId]));
  return templates
    .filter((t) => !baseOf.has(t.id))
    .flatMap((t) => [{ item: t }, ...templates.filter((v) => baseOf.get(v.id) === t.id).map((v) => ({ item: v, base: t }))]);
}

const WORDS: Record<string, string> = {
  x: "position",
  y: "position",
  w: "size",
  h: "size",
  width: "card size",
  height: "card size",
  cornerRadius: "corners",
  background: "background",
  rotation: "rotation",
  text: "text",
  field: "field shown",
  imageField: "picture shown",
  imageAssetId: "picture shown",
  fill: "fill",
  gradient: "fill",
  stroke: "border",
  strokeWidth: "border",
  radius: "corners",
  opacity: "opacity",
  hidden: "whether it shows",
  showWhen: "when it shows",
  shadow: "shadow",
  shape: "shape",
  shapeAssetId: "shape",
  crop: "crop",
  fit: "crop",
  padding: "padding",
  grow: "growing",
  "font.size": "text size",
  "font.minSize": "text size",
  "font.color": "text color",
  "font.family": "font",
  "font.assetId": "font",
  "font.weight": "bold",
  "font.italic": "italic",
  "font.align": "alignment",
  "font.valign": "alignment",
};

/** The settings in a clash, in words, each once. */
export const clashSettings = (settings: string[]) => [...new Set(settings.map((s) => WORDS[s] ?? (s.startsWith("font.") ? "text style" : "other settings")))].join(", ");

/** A clash as a sentence. */
export function clashText(c: FamilyClash): string {
  const name = c.componentId ? c.name || c.componentId : "The card itself";
  switch (c.kind) {
    case "changed":
      return `${name}: both changed the ${clashSettings(c.settings)}. This variation keeps its own.`;
    case "removedInBase":
      return `${name}: the base removed it, but this variation had changed it, so it stays here.`;
    case "removedHere":
      return `${name}: the base changed it, but this variation removed it, so it stays away.`;
    case "addedTwice":
      return `${name}: both added a layer with this key. This variation keeps its own.`;
  }
}
