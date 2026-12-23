// The game's style: colors and fonts named once (`rules.style`) and followed
// by templates, the table and the front end. A setting that follows a color
// reads `#rrggbb@id`; the part before the @ is what shows where the style has
// no such color. Everything that draws calls `applyStyle` first, so the rest
// of the drawing only ever sees plain colors and fonts.
import { createContext, useContext } from "react";
import type { NamedFont, StylePalette } from "../api/types";

const LINK = /^(#[0-9a-f]{6})@([a-z][a-z0-9_]*)$/i;
export const PLAIN = /^#[0-9a-f]{6}$/i;

export const colorLink = (id: string, color: string) => `${color}@${id}`;
/** The style color a value follows, or null for a plain color. */
export const linkedColor = (v: string | null | undefined): string | null => LINK.exec(v ?? "")?.[2] ?? null;
/** A plain color, or one of the game's style. */
export const isColor = (v: string) => PLAIN.test(v) || LINK.test(v);

export function plainColor(v: string, style: StylePalette | undefined): string {
  const m = LINK.exec(v);
  return m ? (style?.colors?.find((c) => c.id === m[2])?.color ?? m[1]) : v;
}

/** Fonts the table and front end can name when a style font is built in. */
const INSTALLED: Record<NamedFont["family"], string> = { sans: "Segoe UI", serif: "Georgia", mono: "Consolas" };

const done = new WeakMap<object, { style: StylePalette | undefined; out: unknown }>();

/** `v` with every followed color and font filled in. The same object when it follows none. */
export function applyStyle<T>(v: T, style: StylePalette | undefined): T {
  if (typeof v === "string") return plainColor(v, style) as T;
  if (!v || typeof v !== "object") return v;
  const known = done.get(v);
  if (known && known.style === style) return known.out as T;
  let out: unknown;
  if (Array.isArray(v)) {
    const list = v.map((x) => applyStyle(x, style));
    out = list.some((x, i) => x !== v[i]) ? list : v;
  } else {
    const o = v as Record<string, unknown>;
    let next: Record<string, unknown> | null = null;
    for (const k of Object.keys(o)) {
      const x = applyStyle(o[k], style);
      if (x !== o[k]) (next ??= { ...o })[k] = x;
    }
    const font = (key: string) => (typeof o[key] === "string" ? style?.fonts?.find((f) => f.id === o[key]) : undefined);
    const main = font("namedFont");
    if (main) {
      // Template text has `family`; the table and front end have `fontFamily`.
      Object.assign((next ??= { ...o }), "family" in o ? { assetId: main.assetId ?? null, family: main.family } : { fontAssetId: main.assetId, fontFamily: main.assetId ? undefined : INSTALLED[main.family] });
    }
    const heading = font("namedHeadingFont");
    if (heading) Object.assign((next ??= { ...o }), { headingFontAssetId: heading.assetId });
    out = next ?? v;
  }
  done.set(v, { style, out });
  return out as T;
}

/** How often each style color and font is followed in `docs`. */
export function styleUses(docs: unknown[]): Map<string, number> {
  const out = new Map<string, number>();
  const add = (k: string) => out.set(k, (out.get(k) ?? 0) + 1);
  const walk = (v: unknown, key?: string) => {
    if (typeof v === "string") {
      const c = linkedColor(v);
      if (c) add(`color ${c}`);
      else if (key === "namedFont" || key === "namedHeadingFont") add(`font ${v}`);
    } else if (Array.isArray(v)) v.forEach((x) => walk(x));
    else if (v && typeof v === "object") for (const [k, x] of Object.entries(v)) walk(x, k);
  };
  docs.forEach((d) => walk(d));
  return out;
}

/** Plain colors in `docs`, the most used first. */
export function plainColors(docs: unknown[]): { color: string; uses: number }[] {
  const out = new Map<string, number>();
  const walk = (v: unknown) => {
    if (typeof v === "string") {
      if (PLAIN.test(v)) out.set(v.toLowerCase(), (out.get(v.toLowerCase()) ?? 0) + 1);
    } else if (v && typeof v === "object") Object.values(v).forEach(walk);
  };
  docs.forEach(walk);
  return [...out].map(([color, uses]) => ({ color, uses })).sort((a, b) => b.uses - a.uses || a.color.localeCompare(b.color));
}

/** `v` with its plain colors that equal a style color following that color, and how many that were. */
export function linkMatching<T>(v: T, style: StylePalette | undefined): { out: T; count: number } {
  let count = 0;
  const byColor = new Map((style?.colors ?? []).map((c) => [c.color.toLowerCase(), c]).reverse() as [string, { id: string; color: string }][]);
  const walk = (x: unknown): unknown => {
    if (typeof x === "string") {
      const c = PLAIN.test(x) ? byColor.get(x.toLowerCase()) : undefined;
      if (!c) return x;
      count++;
      return colorLink(c.id, c.color);
    }
    if (Array.isArray(x)) return x.map(walk);
    // Words a person typed are never a color setting.
    if (x && typeof x === "object") return Object.fromEntries(Object.entries(x).map(([k, y]) => [k, k === "text" || k === "name" || k === "label" ? y : walk(y)]));
    return x;
  };
  const out = walk(v) as T;
  return { out: count ? out : v, count };
}

/** Bring the color kept in each link up to date, so it stays right if the style loses the color. */
export function refreshLinks<T>(v: T, style: StylePalette | undefined): T {
  const walk = (x: unknown): unknown => {
    if (typeof x === "string") {
      const id = linkedColor(x);
      return id ? colorLink(id, plainColor(x, style)) : x;
    }
    if (Array.isArray(x)) return x.map(walk);
    if (x && typeof x === "object") return Object.fromEntries(Object.entries(x).map(([k, y]) => [k, walk(y)]));
    return x;
  };
  return walk(v) as T;
}

/** A key for a new entry, from its name. */
export function styleKey(name: string, taken: string[]): string {
  const base =
    name
      .normalize("NFKD")
      .replace(/\p{M}/gu, "")
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^[^a-z]+|_+$/g, "")
      .slice(0, 30) || "style";
  let id = base;
  for (let n = 2; taken.includes(id); n++) id = `${base}_${n}`;
  return id;
}

/** Color and font inputs inside this offer the game's style. */
export const StyleContext = createContext<StylePalette | undefined>(undefined);
export const useGameStyle = () => useContext(StyleContext);
