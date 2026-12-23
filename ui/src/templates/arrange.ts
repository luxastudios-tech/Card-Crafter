// Arranging several components at once: align, distribute, match size,
// group, and copy and paste between templates.
import type { Asset, Component, TemplateData } from "../api/types";
import { freshId, normalizeTemplate } from "./model";

export type AlignHow = "left" | "hcenter" | "right" | "top" | "vcenter" | "bottom";

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The box around components. */
export function bounds(list: Component[]): Box {
  const x = Math.min(...list.map((c) => c.x));
  const y = Math.min(...list.map((c) => c.y));
  const r = Math.max(...list.map((c) => c.x + c.w));
  const b = Math.max(...list.map((c) => c.y + c.h));
  return { x, y, w: r - x, h: b - y };
}

/** Align components to a box: the card for one component, the selection's box for several. Locked ones stay. */
export function align(list: Component[], how: AlignHow, to: Box): Component[] {
  return list.map((c) => {
    if (c.locked) return c;
    switch (how) {
      case "left":
        return { ...c, x: to.x };
      case "hcenter":
        return { ...c, x: Math.round(to.x + (to.w - c.w) / 2) };
      case "right":
        return { ...c, x: to.x + to.w - c.w };
      case "top":
        return { ...c, y: to.y };
      case "vcenter":
        return { ...c, y: Math.round(to.y + (to.h - c.h) / 2) };
      case "bottom":
        return { ...c, y: to.y + to.h - c.h };
    }
  });
}

/** Even gaps between components along an axis; the first and last stay put. */
export function distribute(list: Component[], axis: "x" | "y"): Component[] {
  if (list.length < 3) return list;
  const size = axis === "x" ? "w" : "h";
  const sorted = [...list].sort((a, b) => a[axis] - b[axis]);
  const first = sorted[0];
  const last = sorted[sorted.length - 1];
  const span = last[axis] + last[size] - first[axis];
  const used = sorted.reduce((n, c) => n + c[size], 0);
  const gap = (span - used) / (sorted.length - 1);
  const moved = new Map<string, number>();
  let pos = first[axis];
  for (const c of sorted) {
    moved.set(c.id, Math.round(pos));
    pos += c[size] + gap;
  }
  return list.map((c) => (c.locked ? c : { ...c, [axis]: moved.get(c.id)! }));
}

/** Give every component the width or height of the first one. */
export function matchSize(list: Component[], dim: "w" | "h", from: Component): Component[] {
  return list.map((c) => (c.locked ? c : { ...c, [dim]: from[dim] }));
}

/** A group key not used in the template yet. */
export function freshGroup(doc: TemplateData): string {
  const taken = new Set(doc.components.map((c) => c.group).filter(Boolean));
  for (let n = 1; ; n++) if (!taken.has(`group_${n}`)) return `group_${n}`;
}

/** The ids to select for a click: the whole group when the component is in one. */
export function withGroup(doc: TemplateData, id: string): string[] {
  const c = doc.components.find((x) => x.id === id);
  if (!c?.group) return [id];
  return doc.components.filter((x) => x.group === c.group).map((x) => x.id);
}

/**
 * Copies of components with keys (and group keys) that are free in `doc`,
 * keeping their order. Used by duplicate and paste.
 */
export function cloneInto(doc: TemplateData, list: Component[], offset: number): Component[] {
  const work: TemplateData = { ...doc, components: [...doc.components] };
  const groups = new Map<string, string>();
  const ids = new Map<string, string>();
  const copies = list.map((c) => {
    let group: string | null = null;
    if (c.group) {
      if (!groups.has(c.group)) {
        const g = freshGroup(work);
        groups.set(c.group, g);
        // Reserve the key so the next new group gets another one.
        work.components.push({ ...c, id: `__reserve_${g}`, group: g });
      }
      group = groups.get(c.group)!;
    }
    const copy: Component = { ...c, id: freshId(work, c.id), x: c.x + offset, y: c.y + offset, locked: false, group };
    work.components.push(copy);
    ids.set(c.id, copy.id);
    return copy;
  });
  // A copied growing box makes room among the copies, not among the originals.
  return copies.map((c) => (c.grow ? { ...c, grow: { ...c.grow, others: (c.grow.others ?? []).flatMap((o) => (ids.has(o.id) ? [{ ...o, id: ids.get(o.id)! }] : [])) } } : c));
}

const CLIPBOARD_KEY = "cardforge.components-clipboard";

/** Remember components for pasting into any template of any project. */
export function copyToClipboard(list: Component[]): void {
  localStorage.setItem(CLIPBOARD_KEY, JSON.stringify({ format: "cardforge.components", version: 1, components: list }));
}

export function clipboardCount(): number {
  return readClipboard()?.length ?? 0;
}

export function readClipboard(): Component[] | null {
  try {
    const raw = JSON.parse(localStorage.getItem(CLIPBOARD_KEY) ?? "null");
    if (raw?.format !== "cardforge.components" || !Array.isArray(raw.components)) return null;
    // Fill any missing settings (copied from an older Homebrew).
    return normalizeTemplate({ components: raw.components }).components;
  } catch {
    return null;
  }
}

/**
 * Prepare clipboard components for a template: fresh keys, and images,
 * icons or fonts that are not in this project removed. Returns how many
 * references were removed.
 */
export function pasteInto(doc: TemplateData, list: Component[], assets: Asset[], sameTemplate: boolean): { components: Component[]; dropped: number } {
  const have = new Set(assets.map((a) => a.id));
  let dropped = 0;
  const cleaned = list.map((c) => {
    const out = { ...c, font: { ...c.font } };
    if (out.imageAssetId && !have.has(out.imageAssetId)) {
      out.imageAssetId = null;
      dropped++;
    }
    if (out.shapeAssetId && !have.has(out.shapeAssetId)) {
      out.shapeAssetId = null;
      dropped++;
    }
    if (out.font.assetId && !have.has(out.font.assetId)) {
      out.font.assetId = null;
      dropped++;
    }
    return out;
  });
  const clash = list.some((c) => doc.components.some((x) => x.id === c.id));
  return { components: cloneInto(doc, cleaned, sameTemplate || clash ? 20 : 0), dropped };
}
